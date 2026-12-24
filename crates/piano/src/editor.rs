//! Piano Play and Edit panels, keyboard dock, and audio-to-editor telemetry.

mod inspector;
mod keyboard;
mod texts;
mod view;

use std::sync::{Arc, atomic::AtomicU8};

use crate::dsp::{NoteEdits, Settings, StringEdits};
use egui::{RichText, Ui};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{
    EditorHost, Frame, InstrumentEditor, Tab, control_section, control_sections,
    control_with_detail, eyebrow,
    meter::{Channel, Meter},
    palette::Palette,
    size::WidthClass,
    tunings::{MtsStatus, TuningBackend, TuningsPanel},
};
use instruments_instrument::{Instrument, editor_notes::EditorNotes, tunings::ScalaView};
use instruments_params::{ParamDesc, ParamTable, TuningFiles};

use crate::{
    Piano, PianoEngine,
    model_file::PianoModelV8,
    params::{MTS, SharedParams, TUNING, is_inactive_with},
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
    table: ParamTable,
) -> impl Iterator<
    Item = (
        &'static str,
        impl Iterator<Item = (usize, &'static ParamDesc)>,
    ),
> {
    control_sections(table, &GROUPS).filter(|(group, _)| !EDIT_GROUPS.contains(group))
}

/// Piano telemetry and selections kept for the life of a plugin instance.
pub struct EditorState {
    view: EngineView,
    selected_note: Arc<AtomicU8>,
    selected_string: AtomicU8,
}

impl EditorState {
    pub fn set_undamped(&self, undamped: [u64; 2]) {
        self.view.set_undamped(undamped);
    }
    pub fn publish_remote(
        &self,
        held: [u64; 2],
        sounding: [u64; 2],
        sustain: u8,
        sostenuto: bool,
        soft: u8,
    ) {
        self.view
            .publish_remote(held, sounding, sustain, sostenuto, soft);
    }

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

/// Piano-specific state supplied by the local engine or a remote mirror.
pub trait PianoBackend: TuningBackend {
    fn physical_values(&self, _note: u8) -> Option<crate::dsp::readouts::PhysicalValues> {
        None
    }
    fn note_edits(&self) -> NoteEdits;
    fn set_note_edits(&self, edits: &NoteEdits);
    fn string_edits(&self) -> StringEdits;
    fn set_string_edits(&self, edits: &StringEdits);
}

impl PianoBackend for SharedParams {
    fn note_edits(&self) -> NoteEdits {
        self.recompute.note_edits()
    }
    fn set_note_edits(&self, edits: &NoteEdits) {
        self.recompute.set_note_edits(edits);
    }
    fn string_edits(&self) -> StringEdits {
        self.recompute.string_edits()
    }
    fn set_string_edits(&self, edits: &StringEdits) {
        self.recompute.set_string_edits(edits);
    }
}

impl TuningBackend for SharedParams {
    fn mts_status(&self) -> MtsStatus {
        self.recompute
            .external()
            .filter(|s| s.has_master())
            .map_or_else(MtsStatus::default, |s| MtsStatus {
                has_master: true,
                scale_name: s.scale_name(),
            })
    }
    fn scala_view(&self) -> ScalaView {
        self.scala.view()
    }
    fn has_scala_mapping(&self) -> bool {
        self.scala.has_mapping()
    }
    fn install_scala(&self, files: Option<TuningFiles>) -> Result<(), String> {
        self.scala.install(&self.recompute, files)
    }
}

pub struct PianoEditor {
    local_model: Option<(Arc<Piano>, Arc<PianoModelV8>)>,
    backend: Arc<dyn PianoBackend>,
    state: Arc<EditorState>,
    keys: KeySnapshot,
    title: String,
    attribution: String,
    tunings: TuningsPanel,
    /// Keyboard, note picker, Audition and the editor's notes (T-046).
    dock: keyboard::Dock,
    /// The Edit tab's inspector (T-047).
    string_counts: Option<[u8; crate::model_file::KEYS]>,
    inspector: inspector::Inspector,
    tab_request: Option<Tab>,
}

impl PianoEditor {
    fn pulse_disabled_reason(&self, params: &dyn instruments_gui::ParamAccess) -> Option<String> {
        params
            .param_disabled_reason(crate::params::CONTACT)
            .or_else(|| {
                self.local_model.as_ref().and_then(|(piano, _)| {
                    piano
                        .param_disabled_reason(crate::params::CONTACT)
                        .map(String::from)
                })
            })
            .filter(|key| key == "reason.precomputed_pulse")
    }

    fn refresh_undamped(state: &EditorState, m: &PianoModelV8) {
        let mut bits = [0; 2];
        for i in 0..crate::model_file::KEYS {
            if m.has_damper().at(&[i]) == 0 {
                bits[i / 64] |= 1 << (i % 64);
            }
        }
        state.set_undamped(bits);
    }

    pub fn update_model(
        &mut self,
        title: String,
        attribution: String,
        counts: Option<[u8; crate::model_file::KEYS]>,
    ) {
        self.title = title;
        self.attribution = attribution;
        self.string_counts = counts;
    }
    pub fn new(
        piano: &Arc<Piano>,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
        zoom: u8,
        scope: u8,
    ) -> Self {
        let model = piano.model();
        let mut editor = Self::with_params(
            &model,
            Arc::clone(piano.params()),
            state,
            notes,
            host,
            zoom,
            scope,
        );
        Self::refresh_undamped(&editor.state, &model);
        // The display name tells variants of one model apart.
        editor.title = format!("Piano · {}", piano.active_model().display_name);
        editor.local_model = Some((piano.clone(), model));
        editor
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
            TuningsPanel::scan(instruments_instrument::tunings::directory()),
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
        Self::with_backend(
            params,
            state,
            notes,
            host,
            title,
            attribution,
            string_counts,
            zoom,
            scope,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn with_backend(
        backend: Arc<dyn PianoBackend>,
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
            backend,
            state,
            notes,
            host,
            title,
            attribution,
            string_counts,
            TuningsPanel::scan(None),
            zoom,
            scope,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn built(
        backend: Arc<dyn PianoBackend>,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
        title: String,
        attribution: String,
        string_counts: Option<[u8; crate::model_file::KEYS]>,
        tunings: TuningsPanel,
        zoom: u8,
        scope: u8,
    ) -> Self {
        let mut dock = keyboard::Dock::new(
            keyboard::Player::new(notes, host),
            Arc::clone(&state.selected_note),
        );
        dock.set_zoom(keyboard::Zoom::ALL[usize::from(zoom).min(2)]);
        Self {
            local_model: None,
            backend,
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
        if let Some((piano, old)) = &mut self.local_model {
            let m = piano.model();
            if !Arc::ptr_eq(old, &m) {
                self.title = format!("Piano · {}", piano.active_model().display_name);
                self.attribution = crate::model::attribution(&m);
                self.string_counts = crate::params::string_counts(&m);
                Self::refresh_undamped(&self.state, &m);
                *old = m;
            }
        }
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
            frame.class.is_narrow(),
            frame.host,
        );
        if let Some((note, key)) = self.dock.popup {
            let frame = inspector::Frame {
                physical: None,
                pulse_disabled_reason: self.pulse_disabled_reason(frame.params),
                string_counts: self.string_counts.as_ref(),
                selected_string: &self.state.selected_string,
                params: frame.params,
                backend: self.backend.as_ref(),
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
            params,
            meters,
            ..
        } = frame;
        let area = egui::ScrollArea::vertical().id_salt("play").show(ui, |ui| {
            let standard = class == WidthClass::Standard;
            if standard {
                ui.spacing_mut().item_spacing.y = 1.0;
            }
            let backend = self.backend.as_ref();
            let tunings = &mut self.tunings;
            let mts_following = params.value(MTS) >= 0.5 && backend.mts_status().has_master;
            let has_mapping = backend.has_scala_mapping();
            let enabled = |index| {
                params.param_disabled_reason(index).is_none()
                    && !is_inactive_with(index, |i| params.value(i), mts_following, has_mapping)
            };
            let play_group = |ui: &mut Ui, group, controls| {
                ui.push_id(group, |ui| {
                    ui.add_space(2.0);
                    ui.label(eyebrow(group_heading(group), palette));
                    for (index, desc) in controls {
                        let desc: &ParamDesc = desc;
                        ui.push_id(desc.id, |ui| {
                            control_with_detail(
                                ui,
                                params,
                                index,
                                &enabled,
                                host,
                                palette,
                                inspector::physical::hover(self.string_counts.is_some(), index),
                            );
                        });
                    }
                });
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
                if class.is_narrow() {
                    ui.vertical(|ui| {
                        ui.set_width(controls_width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (group, controls) in play_sections(params.table()) {
                            play_group(ui, group, controls);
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
                            play_sections(params.table()).filter(|(group, _)| on_left(*group))
                        {
                            play_group(ui, group, controls);
                        }
                        if class == WidthClass::Wide {
                            for (group, controls) in control_sections(params.table(), &EDIT_GROUPS)
                            {
                                control_section(
                                    params,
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
                                    show_tunings(tunings, ui, backend, params, host, palette);
                                }
                            }
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(column_width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (group, controls) in
                            play_sections(params.table()).filter(|(group, _)| !on_left(*group))
                        {
                            play_group(ui, group, controls);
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
                if class.is_narrow() {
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
            params,
            ..
        } = frame;
        // The note list scrolls on its own: about as tall as the rows beside it, less in a low
        // window.
        let list_height = (ui.available_height() - 64.0).clamp(120.0, 300.0);
        let note = self.dock.selected();
        let physical = match &self.local_model {
            Some((piano, _)) => piano.physical_values(note),
            None => self.backend.physical_values(note),
        };
        let pulse_disabled_reason = self.pulse_disabled_reason(params);
        let area = egui::ScrollArea::vertical().id_salt("edit").show(ui, |ui| {
            let frame = inspector::Frame {
                physical: physical.as_ref(),
                pulse_disabled_reason,
                string_counts: self.string_counts.as_ref(),
                selected_string: &self.state.selected_string,
                params,
                backend: self.backend.as_ref(),
                host,
                palette,
                class,
                list_height,
            };
            if let Some(note) = self.inspector.show(ui, &frame, self.dock.selected()) {
                self.dock.choose(note);
            }
            ui.separator();
            for (group, controls) in control_sections(params.table(), &EDIT_GROUPS) {
                control_section(
                    params,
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
                    show_tunings(
                        &mut self.tunings,
                        ui,
                        self.backend.as_ref(),
                        params,
                        host,
                        palette,
                    );
                }
            }
        });
        describe_scrollbars(ui, &area);
    }
}

/// The Scala choosers; choosing a scale plays it.
fn show_tunings(
    panel: &mut TuningsPanel,
    ui: &mut Ui,
    backend: &dyn PianoBackend,
    params: &dyn instruments_gui::ParamAccess,
    host: &dyn EditorHost,
    palette: Palette,
) {
    if panel.show(ui, backend, params.value(MTS) >= 0.5, host, palette) {
        params.set(TUNING, Settings::TUNING_SCALA as f32);
        host.request_flush();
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
