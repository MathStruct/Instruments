//! The *Setup* page (T-112 C): audio and MIDI of the standalone, in its window and on a
//! paired phone. Choices are edited as a draft and sent with *Apply*.

use egui::Ui;
use instruments_gui::{eyebrow, palette::Palette};
use instruments_remote_protocol::{
    ClientMessage as C,
    setup::{BUFFERS, RATES, SetupChoice, SetupWire},
};

#[derive(Default)]
pub(crate) struct SetupPage {
    wire: Option<SetupWire>,
    draft: SetupChoice,
    /// Waiting for the server's answer to *Apply* or *Refresh*.
    waiting: bool,
}

fn auto(value: Option<bool>) -> &'static str {
    match value {
        None => "Automatic",
        Some(true) => "On",
        Some(false) => "Off",
    }
}

impl SetupPage {
    /// The server's state: the draft starts over from what is chosen there.
    pub(crate) fn update(&mut self, wire: SetupWire) {
        self.draft = wire.choice.clone();
        self.wire = Some(wire);
        self.waiting = false;
    }
    /// Asks for the current state (when the page opens).
    pub(crate) fn refresh(&mut self) -> C {
        self.waiting = true;
        C::GetSetup
    }
    #[cfg(test)]
    pub(crate) fn draft_mut(&mut self) -> &mut SetupChoice {
        &mut self.draft
    }
    /// *Apply*: the draft, when it differs from what the app plays.
    pub(crate) fn apply(&mut self) -> Option<C> {
        let base = &self.wire.as_ref()?.choice;
        if base == &self.draft || self.waiting {
            return None;
        }
        self.waiting = true;
        Some(C::SetSetup {
            base: base.clone(),
            choice: self.draft.clone(),
        })
    }
    fn changed(&self) -> bool {
        self.wire.as_ref().is_some_and(|w| w.choice != self.draft)
    }

    /// Draws the page; returns a message to send.
    pub(crate) fn ui(&mut self, ui: &mut Ui, palette: Palette) -> Option<C> {
        let mut send = None;
        let Some(wire) = self.wire.clone() else {
            ui.label(if self.waiting {
                "Reading the audio and MIDI setup…"
            } else {
                "The setup is shown once the remote is paired."
            });
            return None;
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(eyebrow("AUDIO", palette));
            if let Some((system, device, rate, buffer)) = &wire.playing {
                let buffer =
                    buffer.map_or_else(|| "device buffer".into(), |b| format!("{b} frames"));
                ui.label(format!(
                    "Playing: {system} · {device} · {rate} Hz · {buffer}"
                ));
            } else {
                ui.label("No audio output is playing.");
            }
            let grid = egui::Grid::new("setup_audio")
                .num_columns(2)
                .spacing([12., 6.]);
            grid.show(ui, |ui| {
                ui.label("Audio system");
                let selected = self.draft.system.clone();
                let label = selected
                    .as_deref()
                    .and_then(|key| wire.systems.iter().find(|s| s.key == key))
                    .map_or("Automatic".to_owned(), |s| s.label.clone());
                egui::ComboBox::from_id_salt("setup_system")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(selected.is_none(), "Automatic")
                            .clicked()
                        {
                            self.draft.system = None;
                            self.draft.device = None;
                        }
                        for system in &wire.systems {
                            let text = if system.running {
                                system.label.clone()
                            } else {
                                format!("{} (not running)", system.label)
                            };
                            let chosen = selected.as_deref() == Some(system.key.as_str());
                            if ui.selectable_label(chosen, text).clicked() && !chosen {
                                self.draft.system = Some(system.key.clone());
                                self.draft.device = None;
                            }
                        }
                    });
                ui.end_row();

                ui.label("Output device");
                // Automatic: the devices of the system playing now.
                let playing = wire.playing.as_ref().map(|p| p.0.as_str());
                let devices = self
                    .draft
                    .system
                    .as_deref()
                    .and_then(|key| wire.systems.iter().find(|s| s.key == key))
                    .or_else(|| {
                        wire.systems
                            .iter()
                            .find(|s| Some(s.label.as_str()) == playing)
                    })
                    .map(|s| s.devices.clone())
                    .unwrap_or_default();
                let current = self.draft.device.clone();
                let label = current.as_deref().map_or("Default".to_owned(), |id| {
                    devices
                        .iter()
                        .find(|(key, _)| key == id)
                        .map_or(id.to_owned(), |(_, name)| name.clone())
                });
                egui::ComboBox::from_id_salt("setup_device")
                    .selected_text(label)
                    .width(280.)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(current.is_none(), "Default").clicked() {
                            self.draft.device = None;
                        }
                        for (key, name) in &devices {
                            let chosen = current.as_deref() == Some(key.as_str());
                            if ui
                                .selectable_label(chosen, name)
                                .on_hover_text(key)
                                .clicked()
                            {
                                self.draft.device = Some(key.clone());
                            }
                        }
                    });
                ui.end_row();

                ui.label("Sample rate");
                let rate = self.draft.rate;
                egui::ComboBox::from_id_salt("setup_rate")
                    .selected_text(rate.map_or("Automatic".into(), |r| format!("{r} Hz")))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.draft.rate, None, "Automatic");
                        for r in RATES {
                            ui.selectable_value(&mut self.draft.rate, Some(r), format!("{r} Hz"));
                        }
                    });
                ui.end_row();

                ui.label("Buffer");
                let ms = |frames: u32| {
                    let rate = wire.playing.as_ref().map_or(48_000, |p| p.2).max(1);
                    format!(
                        "{frames} frames · {:.1} ms",
                        f64::from(frames) * 1e3 / f64::from(rate)
                    )
                };
                egui::ComboBox::from_id_salt("setup_buffer")
                    .selected_text(ms(self.draft.buffer))
                    .show_ui(ui, |ui| {
                        for b in BUFFERS {
                            ui.selectable_value(&mut self.draft.buffer, b, ms(b));
                        }
                    });
                ui.end_row();

                ui.label("Real-time priority");
                ui.add(egui::DragValue::new(&mut self.draft.rt_priority).range(0..=99))
                    .on_hover_text("SCHED_FIFO priority of the audio threads; 0 = normal");
                ui.end_row();
            });

            ui.add_space(8.);
            ui.label(eyebrow("MIDI", palette));
            let grid = egui::Grid::new("setup_midi")
                .num_columns(2)
                .spacing([12., 6.]);
            grid.show(ui, |ui| {
                ui.label("MIDI input");
                let current = self.draft.midi_input.clone();
                egui::ComboBox::from_id_salt("setup_midi_input")
                    .selected_text(current.clone().unwrap_or_else(|| "Every input".into()))
                    .width(280.)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(current.is_none(), "Every input")
                            .clicked()
                        {
                            self.draft.midi_input = None;
                        }
                        for port in &wire.midi_ports {
                            let chosen = current.as_deref() == Some(port.as_str());
                            if ui.selectable_label(chosen, port).clicked() {
                                self.draft.midi_input = Some(port.clone());
                            }
                        }
                    });
                ui.end_row();
                ui.label("Connected");
                ui.label(if wire.midi_connected.is_empty() {
                    "none".into()
                } else {
                    wire.midi_connected.join(", ")
                });
                ui.end_row();
                if wire.ble_available {
                    ui.label("Bluetooth MIDI");
                    ui.checkbox(&mut self.draft.ble, "Advertise to phones");
                    ui.end_row();
                    ui.label("Bluetooth name");
                    ui.add_enabled(
                        self.draft.ble,
                        egui::TextEdit::singleline(&mut self.draft.ble_name)
                            .char_limit(29)
                            .desired_width(200.),
                    );
                    ui.end_row();
                }
            });

            ui.add_space(8.);
            ui.label(eyebrow("AT THE NEXT START", palette));
            let grid = egui::Grid::new("setup_start")
                .num_columns(2)
                .spacing([12., 6.]);
            grid.show(ui, |ui| {
                for (label, value, id) in [
                    ("Window", &mut self.draft.gui, "setup_gui"),
                    ("Web remote", &mut self.draft.web, "setup_web"),
                ] {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(id)
                        .selected_text(auto(*value))
                        .show_ui(ui, |ui| {
                            for v in [None, Some(true), Some(false)] {
                                ui.selectable_value(value, v, auto(v));
                            }
                        });
                    ui.end_row();
                }
            });

            ui.add_space(10.);
            ui.horizontal(|ui| {
                let changed = self.changed();
                if ui
                    .add_enabled(changed && !self.waiting, egui::Button::new("Apply"))
                    .clicked()
                {
                    send = self.apply();
                }
                if ui
                    .add_enabled(changed && !self.waiting, egui::Button::new("Undo"))
                    .clicked()
                {
                    self.draft = wire.choice.clone();
                }
                if ui
                    .add_enabled(!self.waiting, egui::Button::new("Refresh"))
                    .on_hover_text("Read the devices and MIDI inputs again")
                    .clicked()
                {
                    send = Some(self.refresh());
                }
                if self.waiting {
                    ui.spinner();
                }
            });
            if let Some(error) = &wire.error {
                ui.colored_label(palette.clip, error);
            }
            if !wire.overridden.is_empty() {
                ui.small(format!(
                    "Given on the command line, so they win again at the next start: {}",
                    wire.overridden.join(", ")
                ));
            }
            ui.small(if wire.saved {
                "Applied choices are saved in standalone.toml."
            } else {
                "Applied choices last until the app ends (no settings file)."
            });
        });
        send
    }
}
