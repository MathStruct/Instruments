//! Spike T-027 step 1: the piano editor as a browser page, played from a real phone.
//!
//! The editor shell mirrors the plugin's (`crates/plugin/src/gui.rs`) minus the host: CLAP
//! callbacks, presets, the language chooser and the resize grip. Parameters are held locally
//! (a `SharedParams` nobody else reads) and no model is loaded, so the `.wasm` build embeds
//! neither the engine nor the 3.3 MB `model.safetensors`. Held keys come straight back from
//! [`EditorNotes`] and light up the keyboard a frame later, with a brief meter pulse, so touch
//! feels alive without any audio.
//!
//! The app is target-independent and unit-tested on native targets; only [`web`] (the
//! `eframe` entry point) exists on `wasm32`.

#![deny(unsafe_code)]

mod texts;

#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use egui::Ui;
use instruments_gui::meter::Meter;
use instruments_gui::{
    EditorHost, Frame, InstrumentEditor, Tab, describe, eyebrow, finish_gestures, palette::Palette,
    pill, repaint_interval, size::WidthClass, theme_toggle, wordmark::Wordmark,
};
use instruments_instrument::editor_notes::{EditorCursor, EditorNotes};
use instruments_params::{Theme, note_name};
use instruments_piano::editor::{EditorState, PianoEditor};
use instruments_piano::model_file::{FIRST_MIDI, KEYS};
use instruments_piano::params::SharedParams;
// std's Instant::now panics in the browser (T-027); web-time is std's Instant on native.
use web_time::Instant;

/// The canvas `index.html` gives the spike (see [`web`]).
pub const CANVAS_ID: &str = "instruments_canvas";

/// How long a strike keeps the meters pulsing, half-life of the pulse.
const PULSE_HALF_LIFE: f32 = 0.06;
/// A strike's pulse below this peak is silence (−60 dB).
const PULSE_FLOOR: f32 = 0.001;

/// The host of a page with no host: the editor talks, nobody listens.
struct LocalHost;

impl EditorHost for LocalHost {
    fn request_flush(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
    fn mark_dirty(&self) {}
}

/// The spike: the piano editor with local parameters, no engine and no audio.
pub struct WebSpikeApp {
    host: Arc<dyn EditorHost>,
    params: Arc<SharedParams>,
    state: Arc<EditorState>,
    notes: Arc<EditorNotes>,
    /// The editor's notes drained so far, index 0 = A0.
    held: [bool; KEYS],
    cursor: EditorCursor,
    editor: PianoEditor,
    meters: [Meter; 2],
    /// The last strike's egui frame time (s) and velocity (0…1), for the meters' pulse.
    strike: Option<(f64, f32)>,
    transpose: i8,
    theme: Theme,
    tab: Tab,
    details_open: bool,
    /// The standalone text field for the on-screen keyboard test.
    quick_text: String,
    wordmark: Option<Wordmark>,
}

impl Default for WebSpikeApp {
    fn default() -> Self {
        Self::new()
    }
}

impl WebSpikeApp {
    /// The editor on realistic stand-ins for the model's facts (undamped treble, string
    /// counts), ready to draw.
    pub fn new() -> Self {
        // Keyboard indices 68..88: the treble keys a grand leaves undamped.
        let undamped = std::array::from_fn(|key| key >= 68);
        // 1, 2 then 3 strings per key, like a grand's bass, tenor and the rest.
        let string_counts: [u8; KEYS] = std::array::from_fn(|key| {
            if key < 10 {
                1
            } else if key < 26 {
                2
            } else {
                3
            }
        });
        let params = Arc::new(SharedParams::default());
        let state = Arc::new(EditorState::new_local(undamped));
        let notes = Arc::new(EditorNotes::default());
        let host: Arc<dyn EditorHost> = Arc::new(LocalHost);
        // The attribution the built-in model's licence asks for, without loading the model.
        const ATTRIBUTION: &str = "Model salamander-c5 (CC-BY-4.0), fitted from \
             Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)";
        let editor = PianoEditor::new_local(
            Arc::clone(&params),
            Arc::clone(&state),
            Arc::clone(&notes),
            Arc::clone(&host),
            "Piano · salamander-c5".into(),
            ATTRIBUTION.into(),
            Some(string_counts),
            0,
            0,
        );
        Self {
            host,
            params,
            state,
            notes,
            held: [false; KEYS],
            cursor: EditorCursor::default(),
            editor,
            meters: Default::default(),
            strike: None,
            transpose: 0,
            theme: Theme::Light,
            tab: Tab::Play,
            details_open: false,
            quick_text: String::new(),
            wordmark: None,
        }
    }

    /// The editor shell: header, dock, and the tab's panel — the plugin's `EditorApp::draw`
    /// without the CLAP host, presets, language and resize grip.
    pub fn draw(&mut self, ui: &mut Ui) {
        let now = Instant::now();
        // eframe prevents browser pinch-zoom on the canvas, so apply egui's two-finger pinch
        // gesture to its zoom factor (T-027 spike).
        if let Some(pinch) = ui.input(|input| input.multi_touch())
            && pinch.zoom_delta.is_finite()
            && (pinch.zoom_delta - 1.0).abs() > 1e-4
        {
            let next = (ui.ctx().zoom_factor() * pinch.zoom_delta).clamp(0.5, 2.5);
            ui.ctx().set_zoom_factor(next);
        }
        // The page's frame clock: drives the meters' pulse (deterministic in tests).
        let time = ui.input(|input| input.time);
        self.drain_notes(time);
        let peaks = self.meter_peaks(time);
        for (meter, peak) in self.meters.iter_mut().zip(peaks) {
            meter.update(peak, now);
        }
        let instrument_active = self.editor.update();
        // Without the window's focus the pointer plays nothing (T-046 D3).
        if !ui.input(|input| input.focused) {
            self.editor.release_notes();
        }
        let pointer_over = ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|pos| input.viewport_rect().contains(pos))
        });
        ui.ctx().request_repaint_after(repaint_interval(
            self.meters.each_ref().map(Meter::is_active),
            instrument_active,
            pointer_over,
        ));

        let (palette, egui_theme) = if self.theme == Theme::Dark {
            (Palette::DARK, egui::Theme::Dark)
        } else {
            (Palette::LIGHT, egui::Theme::Light)
        };
        ui.ctx().set_theme(egui_theme);
        ui.set_style(ui.ctx().global_style());
        let frame = || {
            egui::Frame::new()
                .fill(palette.surface)
                .inner_margin(egui::Margin::symmetric(16, 8))
        };

        let tab = self.tab;
        let dock_height = self.editor.dock_height();
        egui::Panel::top("editor_header")
            .resizable(false)
            .frame(frame())
            .show(ui, |ui| self.header(ui, palette));
        egui::Panel::bottom("editor_dock")
            .resizable(false)
            // Use the dock's drawn height on the first frame, before egui knows its size.
            .min_size(dock_height)
            .frame(frame())
            .show(ui, |ui| self.dock(ui, palette, tab));
        egui::CentralPanel::default().frame(frame()).show(ui, |ui| {
            if self.details_open {
                self.details(ui, palette);
            } else {
                self.panel(ui, palette, tab);
            }
        });
        if let Some(tab) = self.editor.take_tab_request() {
            let previous = self.view();
            self.select_tab(tab);
            self.finish_view_change(previous);
            ui.ctx().request_repaint();
        }
    }

    /// The keyboard dock with the meters of the current view.
    fn dock(&mut self, ui: &mut Ui, palette: Palette, tab: Tab) {
        let frame = Frame {
            host: self.host.as_ref(),
            palette,
            class: WidthClass::of(ui.ctx().content_rect().width()),
            tab,
            meters: &mut self.meters,
            cells: self.params.store.cells(),
        };
        self.editor.dock(ui, frame);
    }

    /// The current tab's panel with its meters.
    fn panel(&mut self, ui: &mut Ui, palette: Palette, tab: Tab) {
        let frame = Frame {
            host: self.host.as_ref(),
            palette,
            class: WidthClass::of(ui.ctx().content_rect().width()),
            tab,
            meters: &mut self.meters,
            cells: self.params.store.cells(),
        };
        match tab {
            Tab::Play => self.editor.play(ui, frame),
            Tab::Edit => self.editor.edit(ui, frame),
        }
    }

    /// Play / Edit, Transpose, Details and Theme. On a phone's width the trailing controls
    /// move to a second row, so nothing is clipped (the plugin's single row needs ~560 pt).
    fn header(&mut self, ui: &mut Ui, palette: Palette) {
        let two_rows = ui.available_width() < 560.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if !two_rows {
                if ui.available_width() >= 620.0 {
                    Wordmark::show(&mut self.wordmark, ui, 26.0, palette.ink);
                    ui.add_space(12.0);
                }
                if WidthClass::of(ui.ctx().content_rect().width()) == WidthClass::Wide {
                    ui.label(eyebrow(self.editor.title(), palette));
                    ui.add_space(12.0);
                }
            }
            let previous = self.view();
            for (tab, label) in [(Tab::Play, &texts::PLAY), (Tab::Edit, &texts::EDIT)] {
                let selected = self.tab == tab && !self.details_open;
                if describe(pill(ui, label.short(), selected, palette), label).clicked() {
                    self.select_tab(tab);
                }
            }
            self.transpose_controls(ui);
            if !two_rows {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.trailing_controls(ui, palette);
                });
            }
            self.finish_view_change(previous);
        });
        if two_rows {
            let previous = self.view();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.trailing_controls(ui, palette);
                });
            });
            self.finish_view_change(previous);
        }
    }

    /// Details and Theme, at the end of the header's row.
    fn trailing_controls(&mut self, ui: &mut Ui, palette: Palette) {
        if theme_toggle(ui, self.theme, palette).clicked() {
            self.toggle_theme();
            ui.ctx().request_repaint();
        }
        if describe(
            pill(ui, texts::DETAILS.short(), self.details_open, palette),
            &texts::DETAILS,
        )
        .clicked()
        {
            self.toggle_details();
        }
    }

    /// The transpose controls of the plugin's header, on a local value.
    fn transpose_controls(&mut self, ui: &mut Ui) {
        use instruments_params::MAX_TRANSPOSE;
        let old = self.transpose;
        let mut shift = old;
        let octave = |ui: &mut Ui, enabled, text: &instruments_gui::UiText| {
            describe(
                ui.add_enabled(enabled, egui::Button::new(text.short())),
                text,
            )
            .clicked()
        };
        if octave(ui, old > -MAX_TRANSPOSE, &texts::OCTAVE_DOWN) {
            shift = (shift - 12).max(-MAX_TRANSPOSE);
        }
        let value = egui::DragValue::new(&mut shift)
            .range(-MAX_TRANSPOSE..=MAX_TRANSPOSE)
            .speed(1.0)
            .min_size(egui::vec2(32.0, 20.0))
            .custom_formatter(|v, _| match v as i8 {
                0 => "0".into(),
                n if n < 0 => format!("−{}", -n),
                n => format!("+{n}"),
            })
            .custom_parser(|s| s.trim().replace('−', "-").parse().ok());
        let response = describe(ui.add(value), &texts::TRANSPOSE);
        if response.double_clicked() {
            shift = 0;
            response.surrender_focus();
        }
        if octave(ui, old < MAX_TRANSPOSE, &texts::OCTAVE_UP) {
            shift = (shift + 12).min(MAX_TRANSPOSE);
        }
        self.transpose = shift;
    }

    /// Details: the model's attribution, live viewport diagnostics for the phone spike, and
    /// a standalone text field, so the on-screen keyboard is reachable from every view.
    fn details(&mut self, ui: &mut Ui, palette: Palette) {
        let area = egui::ScrollArea::vertical()
            .id_salt("details")
            .show(ui, |ui| {
                ui.label(eyebrow("MODEL", palette));
                ui.label(self.editor.details());
                ui.separator();
                ui.label(eyebrow("VIEWPORT DIAGNOSTICS", palette));
                let size = ui.ctx().content_rect().size();
                ui.label(format!(
                    "{}: {:.0} × {:.0} pt",
                    texts::VIEWPORT.short(),
                    size.x,
                    size.y
                ));
                ui.label(format!(
                    "{}: {:.2}",
                    texts::PIXELS_PER_POINT.short(),
                    ui.ctx().pixels_per_point()
                ));
                let zoom = ui.ctx().zoom_factor();
                ui.horizontal(|ui| {
                    ui.label(format!("{}: {:.2}", texts::ZOOM_FACTOR.short(), zoom));
                    if (zoom - 1.0).abs() > 0.01 && ui.button("Reset").clicked() {
                        ui.ctx().set_zoom_factor(1.0);
                    }
                });
                ui.label(format!(
                    "{}: {:?}",
                    texts::WIDTH_CLASS.short(),
                    WidthClass::of(size.x)
                ));
                let held: Vec<String> = self
                    .held
                    .iter()
                    .enumerate()
                    .filter(|(_, held)| **held)
                    .map(|(index, _)| note_name(FIRST_MIDI + index as u8))
                    .collect();
                ui.label(format!(
                    "{}: {}",
                    texts::HELD_KEYS.short(),
                    if held.is_empty() {
                        "—".to_owned()
                    } else {
                        held.join(", ")
                    }
                ));
                ui.separator();
                let field = egui::TextEdit::singleline(&mut self.quick_text)
                    .hint_text(texts::QUICK_TEXT.short())
                    .desired_width(ui.available_width());
                describe(ui.add(field), &texts::QUICK_TEXT);
            });
        instruments_gui::texts::describe_scrollbars(ui, &area);
    }

    /// The editor's notes drained into `held`, published to the keyboard; a strike pulses the
    /// meters. The plugin's audio thread would do this; the spike has none.
    fn drain_notes(&mut self, time: f64) {
        let mut strike = None;
        let held = &mut self.held;
        self.notes.drain(&mut self.cursor, |change| {
            if let Some(index) = usize::from(change.key).checked_sub(usize::from(FIRST_MIDI))
                && index < KEYS
            {
                held[index] = change.held;
                if change.strike.is_some() {
                    strike = change.strike;
                }
            }
        });
        self.state.publish_local_keys(&self.held);
        if let Some(velocity) = strike {
            self.strike = Some((time, f32::from(velocity) / 127.0));
        }
    }

    /// Both meters' peak: the last strike decaying, silence without one.
    fn meter_peaks(&mut self, time: f64) -> [f32; 2] {
        let mut peak = 0.0;
        if let Some((at, velocity)) = self.strike {
            let elapsed = (time - at).max(0.0) as f32;
            peak = velocity * (-(elapsed / PULSE_HALF_LIFE)).exp2();
            if peak < PULSE_FLOOR {
                self.strike = None;
                peak = 0.0;
            }
        }
        [peak, peak]
    }

    fn view(&self) -> (Tab, bool) {
        (self.tab, self.details_open)
    }

    fn select_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.details_open = false;
    }

    fn toggle_details(&mut self) {
        self.details_open = !self.details_open;
    }

    fn toggle_theme(&mut self) {
        self.theme = if self.theme == Theme::Dark {
            Theme::Light
        } else {
            Theme::Dark
        };
    }

    /// A view change lets go of the editor's notes and closes its popups.
    fn finish_view_change(&mut self, previous: (Tab, bool)) {
        if previous != self.view() {
            finish_gestures(self.params.store.cells(), self.host.as_ref());
            self.editor.release_notes();
            self.editor.view_changed();
        }
    }
}
