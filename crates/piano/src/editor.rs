//! Piano Play and Edit panels, keyboard dock, and audio-to-editor telemetry.

mod inspector;
mod keyboard;
mod texts;
mod tunings;
mod view;

use std::sync::{Arc, atomic::AtomicU8};

use egui::{RichText, Ui};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{
    EditorHost, Frame, InstrumentEditor, Tab, control_section, control_sections, eyebrow,
    meter::{Channel, Meter},
    palette::Palette,
    size::WidthClass,
};
use instruments_instrument::editor_notes::EditorNotes;
use instruments_params::ParamCell;

use crate::{
    Piano, PianoEngine,
    model_file::PianoModelV8,
    params::{MTS, SharedParams, is_inactive},
};
use view::{EngineView, KeySnapshot};

/// The note selected until the user picks one: C4 (T-046 D6).
const DEFAULT_SELECTED_NOTE: u8 = 60;

const GROUPS: [&str; 7] = [
    "Tuning",
    "Hammer",
    "Strings",
    "Soundboard & mics",
    "Resonance & noises",
    "Output",
    "Room",
];

/// Groups on the Edit tab; Play shows them too when the window is wide (T-045 D5). The pedal
/// settings (T-010) are set up once, not played, and the default Play view has no room left.
const EDIT_GROUPS: [&str; 3] = ["Microtuning", "Resonance & noises", "Quality"];

mod group_text {

    instruments_gui::ui_strings! { "piano";
        TUNING, "group.tuning", "Tuning";
        HAMMER, "group.hammer", "Hammer";
        STRINGS_HEADING, "group.strings", "Strings";
        SOUNDBOARD, "group.soundboard", "Soundboard & mics";
        RESONANCE, "group.resonance", "Resonance & noises";
        OUTPUT, "group.output", "Output";
        ROOM, "group.room", "Room";
        MICROTUNING, "group.microtuning", "Microtuning";
        QUALITY, "group.quality", "Quality";
        VOICING, "group.voicing", "Voicing";
        NOTE, "group.note", "Note";
        TUNING_UNISON, "group.tuning_unison", "Tuning & unison";
        LOSSES_DECAY, "group.losses_decay", "Losses & decay";
        DISPERSION, "group.dispersion", "Dispersion";
        COUPLING, "group.coupling", "Coupling";
    }
}

fn group_heading(group: &str) -> &str {
    group_text::STRINGS
        .iter()
        .find(|text| text.english == group)
        .map_or(group, |text| text.text())
}

/// The Play tab's controls: [`GROUPS`] without the ones on the Edit tab.
fn play_sections(
    cells: &[ParamCell],
) -> impl Iterator<Item = (&'static str, impl Iterator<Item = &ParamCell>)> {
    control_sections(cells, &GROUPS).filter(|(group, _)| !EDIT_GROUPS.contains(group))
}

/// Piano telemetry and selections kept for the life of a plugin instance.
pub struct EditorState {
    view: EngineView,
    selected_note: Arc<AtomicU8>,
    selected_string: AtomicU8,
}

impl EditorState {
    pub fn new(model: &PianoModelV8) -> Self {
        Self {
            view: EngineView::new(model),
            selected_note: Arc::new(AtomicU8::new(DEFAULT_SELECTED_NOTE)),
            selected_string: AtomicU8::new(0),
        }
    }

    /// A state without a model (T-027's browser spike, which must not embed the 3.3 MB
    /// `model.safetensors`): the real piano's undamped keys given by `undamped` (index 0 = A0),
    /// held keys published by the editor itself through [`Self::publish_local_keys`].
    pub fn new_local(undamped: [bool; crate::model_file::KEYS]) -> Self {
        Self {
            view: EngineView::local(undamped),
            selected_note: Arc::new(AtomicU8::new(DEFAULT_SELECTED_NOTE)),
            selected_string: AtomicU8::new(0),
        }
    }

    /// Publishes the latest key and pedal states on the audio thread.
    pub fn publish(&self, engine: &PianoEngine) {
        self.view.publish_keys(engine);
    }

    /// Publishes the editor's own held keys (the browser spike has no audio thread to do it):
    /// the keys light up on the keyboard a frame after [`EditorNotes`] saw them.
    pub fn publish_local_keys(&self, held: &[bool; crate::model_file::KEYS]) {
        self.view.publish_local(held);
    }
}

pub struct PianoEditor {
    params: Arc<SharedParams>,
    state: Arc<EditorState>,
    keys: KeySnapshot,
    title: String,
    attribution: String,
    tunings: tunings::TuningsPanel,
    /// Keyboard, note picker, Audition and the editor's notes (T-046).
    dock: keyboard::Dock,
    /// The Edit tab's inspector (T-047).
    string_counts: Option<[u8; crate::model_file::KEYS]>,
    inspector: inspector::Inspector,
    tab_request: Option<Tab>,
}

impl PianoEditor {
    pub fn new(
        piano: &Piano,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
        zoom: u8,
        scope: u8,
    ) -> Self {
        Self::with_params(
            piano.model(),
            Arc::clone(piano.params()),
            state,
            notes,
            host,
            zoom,
            scope,
        )
    }

    fn with_params(
        model: &PianoModelV8,
        params: Arc<SharedParams>,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
        zoom: u8,
        scope: u8,
    ) -> Self {
        Self::built(
            params,
            state,
            notes,
            host,
            format!("Piano · {}", model.manifest().name),
            crate::model::attribution(model),
            crate::params::string_counts(model),
            tunings::TuningsPanel::scan(crate::tuning::tunings_directory()),
            zoom,
            scope,
        )
    }

    /// The editor without a model (T-027's browser spike): built exactly like
    /// [`Self::with_params`], but the title, attribution and string counts come from the
    /// caller and there is no tunings directory to scan (a browser has no file system), so
    /// nothing pulls `crate::model::model()` — and its 3.3 MB `model.safetensors` — into the
    /// build.
    #[allow(clippy::too_many_arguments)]
    pub fn new_local(
        params: Arc<SharedParams>,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
        title: String,
        attribution: String,
        string_counts: Option<[u8; crate::model_file::KEYS]>,
        zoom: u8,
        scope: u8,
    ) -> Self {
        Self::built(
            params,
            state,
            notes,
            host,
            title,
            attribution,
            string_counts,
            tunings::TuningsPanel::scan(None),
            zoom,
            scope,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn built(
        params: Arc<SharedParams>,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
        title: String,
        attribution: String,
        string_counts: Option<[u8; crate::model_file::KEYS]>,
        tunings: tunings::TuningsPanel,
        zoom: u8,
        scope: u8,
    ) -> Self {
        let mut dock = keyboard::Dock::new(
            keyboard::Player::new(notes, host),
            Arc::clone(&state.selected_note),
        );
        dock.set_zoom(keyboard::Zoom::ALL[usize::from(zoom).min(2)]);
        Self {
            params,
            keys: state.view.keys(),
            state,
            title,
            attribution,
            tunings,
            dock,
            string_counts,
            inspector: inspector::Inspector::new(scope),
            tab_request: None,
        }
    }
}

impl InstrumentEditor for PianoEditor {
    fn title(&self) -> &str {
        &self.title
    }

    fn details(&self) -> &str {
        &self.attribution
    }

    fn update(&mut self) -> bool {
        self.keys = self.state.view.keys();
        self.keys.is_active()
    }

    fn dock_height(&self) -> f32 {
        keyboard::DOCK_HEIGHT
    }

    fn dock(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        self.dock.show(
            ui,
            &self.keys,
            frame.palette,
            frame.tab,
            frame.class == WidthClass::Narrow,
        );
        if let Some((note, key)) = self.dock.popup {
            let frame = inspector::Frame {
                string_counts: self.string_counts.as_ref(),
                selected_string: &self.state.selected_string,
                params: &self.params,
                host: frame.host,
                palette: frame.palette,
                class: frame.class,
                list_height: 0.0,
            };
            if let Some(action) = self.inspector.note_popup(ui, &frame, note, key) {
                self.dock.popup = None;
                if matches!(action, inspector::PopupAction::OpenInspector) {
                    self.dock.choose(note);
                    if self.inspector.scope == inspector::Scope::Instrument {
                        self.inspector.scope = inspector::Scope::Note;
                    }
                    self.tab_request = Some(Tab::Edit);
                }
                ui.ctx().request_repaint();
            }
        }
    }

    fn take_tab_request(&mut self) -> Option<Tab> {
        self.tab_request.take()
    }

    fn view_changed(&mut self) {
        self.dock.popup = None;
    }

    fn release_notes(&mut self) {
        self.dock.player.release_all();
    }

    fn play(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let Frame {
            class,
            palette,
            host,
            cells,
            meters,
            ..
        } = frame;
        let area = egui::ScrollArea::vertical().id_salt("play").show(ui, |ui| {
            let standard = class == WidthClass::Standard;
            if standard {
                ui.spacing_mut().item_spacing.y = 1.0;
            }
            let params = &self.params;
            let tunings = &mut self.tunings;
            let mts_following = cells[MTS].value() >= 0.5
                && params.recompute.external().is_some_and(|s| s.has_master());
            let has_mapping = params.scala.has_mapping();
            let enabled = |param: &ParamCell| {
                let index = cells
                    .iter()
                    .position(|cell| std::ptr::eq(cell, param))
                    .expect("a cell of this store");
                !is_inactive(index, cells, mts_following, has_mapping)
            };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                let meters_beside = class == WidthClass::Wide;
                let controls_width = ui.available_width()
                    - if meters_beside {
                        METER_COLUMN + 24.0
                    } else {
                        0.0
                    };
                if class == WidthClass::Narrow {
                    ui.vertical(|ui| {
                        ui.set_width(controls_width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (group, controls) in play_sections(cells) {
                            control_section(
                                ui,
                                group,
                                group_heading(group),
                                controls,
                                host,
                                palette,
                                &enabled,
                            );
                        }
                    });
                } else {
                    let column_width = (controls_width - 24.0) / 2.0;
                    // Balance the controls above the meters at the default size.
                    let on_left = |group| group == GROUPS[0] || (standard && group == "Output");
                    ui.vertical(|ui| {
                        ui.set_width(column_width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (group, controls) in
                            play_sections(cells).filter(|(group, _)| on_left(*group))
                        {
                            control_section(
                                ui,
                                group,
                                group_heading(group),
                                controls,
                                host,
                                palette,
                                &enabled,
                            );
                        }
                        if class == WidthClass::Wide {
                            for (group, controls) in control_sections(cells, &EDIT_GROUPS) {
                                control_section(
                                    ui,
                                    group,
                                    group_heading(group),
                                    controls,
                                    host,
                                    palette,
                                    &|_| true,
                                );
                                // the Scala choosers belong to Microtuning
                                if group == EDIT_GROUPS[0] {
                                    tunings.show(ui, params, host, palette);
                                }
                            }
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(column_width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (group, controls) in
                            play_sections(cells).filter(|(group, _)| !on_left(*group))
                        {
                            control_section(
                                ui,
                                group,
                                group_heading(group),
                                controls,
                                host,
                                palette,
                                &enabled,
                            );
                        }
                    });
                }
                if meters_beside {
                    ui.vertical(|ui| {
                        ui.set_width(METER_COLUMN);
                        ui.add_space(2.0);
                        meter_caption(ui, palette);
                        for (meter, channel) in
                            meters.iter_mut().zip([Channel::Left, Channel::Right])
                        {
                            ui.allocate_ui_with_layout(
                                egui::vec2(METER_COLUMN, 28.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| meter.show(ui, channel, palette),
                            );
                        }
                    });
                }
            });
            if class != WidthClass::Wide {
                ui.separator();
                ui.horizontal(|ui| {
                    meter_caption(ui, palette);
                    if class == WidthClass::Standard {
                        ui.add_space(8.0);
                        show_meter_pair(ui, meters, palette);
                    }
                });
                if class == WidthClass::Narrow {
                    ui.horizontal(|ui| show_meter_pair(ui, meters, palette));
                }
            }
        });
        describe_scrollbars(ui, &area);
    }

    /// The Edit tab: the inspector (T-047), then microtuning (T-049), which a wide window also
    /// shows on Play.
    fn edit(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let Frame {
            class,
            palette,
            host,
            cells,
            ..
        } = frame;
        // The note list scrolls on its own: about as tall as the rows beside it, less in a low
        // window.
        let list_height = (ui.available_height() - 64.0).clamp(120.0, 300.0);
        let area = egui::ScrollArea::vertical().id_salt("edit").show(ui, |ui| {
            let frame = inspector::Frame {
                string_counts: self.string_counts.as_ref(),
                selected_string: &self.state.selected_string,
                params: &self.params,
                host,
                palette,
                class,
                list_height,
            };
            if let Some(note) = self.inspector.show(ui, &frame, self.dock.selected()) {
                self.dock.choose(note);
            }
            ui.separator();
            for (group, controls) in control_sections(cells, &EDIT_GROUPS) {
                control_section(
                    ui,
                    group,
                    group_heading(group),
                    controls,
                    host,
                    palette,
                    &|_| true,
                );
                // the Scala choosers belong to Microtuning
                if group == EDIT_GROUPS[0] {
                    self.tunings.show(ui, &self.params, host, palette);
                }
            }
        });
        describe_scrollbars(ui, &area);
    }
}

/// Width of the meter column in the wide layout.
const METER_COLUMN: f32 = 240.0;

/// The meters' caption: what they measure and their unit.
fn meter_caption(ui: &mut Ui, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(eyebrow(texts::OUTPUT_GAIN.text(), palette));
        ui.label(
            RichText::new(texts::DBFS.text())
                .monospace()
                .size(10.5)
                .color(palette.secondary),
        );
    });
}

/// The two meters side by side in the rest of the row.
fn show_meter_pair(ui: &mut Ui, meters: &mut [Meter; 2], palette: Palette) {
    let meter_width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
    for (meter, channel) in meters.iter_mut().zip([Channel::Left, Channel::Right]) {
        ui.allocate_ui_with_layout(
            egui::vec2(meter_width, 28.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| meter.show(ui, channel, palette),
        );
    }
}

#[cfg(test)]
mod tests;

/// English catalogue for the piano parameters and editor controls.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    crate::params::text_pairs()
        .chain(texts::text_pairs())
        .chain(group_text::text_pairs())
}
