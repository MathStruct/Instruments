#![deny(unsafe_code)]

mod setup;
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
use instruments_params::Theme;
use instruments_params::midi_map::{InvertedPedals, Pedal, PedalPolarity};
use instruments_piano::editor::{EditorState, PianoEditor};
use instruments_piano::model_file::KEYS;

// std's Instant::now panics in the browser (T-027); web-time is std's Instant on native.
use web_time::Instant;

/// The canvas `index.html` gives the editor (see [`web`]).
pub const CANVAS_ID: &str = "instruments_canvas";

struct RemoteHost {
    outgoing: mirror::Queue,
    /// As the server last reported it: a click takes effect when the server confirms it.
    pedals: PedalPolarity,
}

impl EditorHost for RemoteHost {
    fn request_flush(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
    fn mark_dirty(&self) {}
    fn inverted_pedals(&self) -> Option<InvertedPedals> {
        Some(self.pedals.load())
    }
    fn set_pedal_inverted(&self, pedal: Pedal, inverted: bool) {
        self.outgoing.lock().unwrap().push(C::SetPedalInverted {
            pedal: pedal.into(),
            inverted,
        });
    }
}

mod mirror;
use instruments_gui::i18n::{self, Language};
use instruments_remote_protocol::{ClientMessage as C, PROTOCOL_VERSION, ServerMessage as S};
pub use mirror::{RemoteParamStore, RemotePianoBackend};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Disconnected { retry_in_secs: u32 },
}
#[derive(Debug)]
enum FontState {
    Idle,
    Loading,
    Loaded,
    Failed(String),
}
use instruments_gui::models::{self, TelemetryView, ToolboxStateView};
pub struct RemoteApp {
    models: ToolboxStateView,
    telemetry: TelemetryView,
    models_open: bool,
    host: Arc<RemoteHost>,
    params: RemoteParamStore,
    backend: Arc<RemotePianoBackend>,
    state: Arc<EditorState>,
    notes: Arc<EditorNotes>,
    cursor: EditorCursor,
    editor: PianoEditor,
    meters: [Meter; 2],
    latest_peaks: [f32; 2],
    transpose: i8,
    theme: Theme,
    tab: Tab,
    details_open: bool,
    wordmark: Option<Wordmark>,
    status: ConnectionStatus,
    paired: bool,
    pairing_input: String,
    pairing_error: Option<String>,
    forget: bool,
    cjk_font_url: Option<String>,
    font: FontState,
    keys_open_on_phone: bool,
    dock_visible: bool,
    focused: bool,
    /// In the standalone's own window (T-112 B): trusted, so no pairing status or controls.
    local: bool,
    /// The *Setup* page (T-112 C): audio and MIDI.
    setup: setup::SetupPage,
    setup_open: bool,
}
impl Default for RemoteApp {
    fn default() -> Self {
        Self::new()
    }
}
impl RemoteApp {
    pub fn new() -> Self {
        let queue = mirror::Queue::default();
        let params = RemoteParamStore::new(queue.clone());
        let backend = Arc::new(RemotePianoBackend::new(queue.clone()));
        let state = Arc::new(EditorState::new_local([false; KEYS]));
        let notes = Arc::new(EditorNotes::default());
        let host = Arc::new(RemoteHost {
            outgoing: queue,
            pedals: PedalPolarity::default(),
        });
        let editor = PianoEditor::with_backend(
            backend.clone(),
            state.clone(),
            notes.clone(),
            host.clone(),
            "Piano".into(),
            String::new(),
            None,
            0,
            0,
        );
        Self {
            host,
            params,
            backend,
            state,
            notes,
            cursor: EditorCursor::default(),
            editor,
            meters: Default::default(),
            latest_peaks: [0.; 2],
            transpose: 0,
            theme: Theme::Light,
            tab: Tab::Play,
            details_open: false,
            models_open: false,
            models: Default::default(),
            telemetry: Default::default(),
            wordmark: None,
            status: ConnectionStatus::Connecting,
            paired: false,
            pairing_input: String::new(),
            pairing_error: None,
            forget: false,
            cjk_font_url: None,
            font: FontState::Idle,
            keys_open_on_phone: false,
            dock_visible: false,
            focused: true,
            local: false,
            setup: Default::default(),
            setup_open: false,
        }
    }
    /// Shows the editor as the standalone's own window: no pairing status, code or *Forget*.
    pub fn set_local(&mut self, local: bool) {
        self.local = local;
    }
    fn pair(&mut self, ok: bool) {
        self.paired = ok;
        self.params.set_paired(ok);
        self.backend.state.lock().unwrap().paired = ok;
    }
    fn push(&self, msg: C) {
        self.params.outgoing.lock().unwrap().push(msg)
    }
    pub fn take_outgoing(&mut self) -> Vec<C> {
        std::mem::take(&mut *self.params.outgoing.lock().unwrap())
    }
    pub fn set_connection_status(&mut self, status: ConnectionStatus) {
        self.status = status;
        if status != ConnectionStatus::Connected {
            self.pair(false);
            self.editor.release_notes();
            self.notes.release_all();
            self.cursor = self.notes.cursor();
            self.take_outgoing();
            self.backend.state.lock().unwrap().reset_physical();
            self.state.publish_remote([0; 2], [0; 2], 0, false, 0);
            self.latest_peaks = [0.; 2];
        }
    }
    pub fn submit_pairing_code(&self, code: &str) {
        if self.status == ConnectionStatus::Connected && !self.paired {
            self.push(C::Pair { code: code.into() });
        }
    }
    pub fn handle_server_message(&mut self, msg: S) {
        match msg {
            S::PhysicalValues { note, values } => {
                let mut state = self.backend.state.lock().unwrap();
                state.physical_received += 1;
                if state.physical_received >= state.physical_valid_from
                    && state
                        .physical_request
                        .is_some_and(|(requested, _)| requested == note)
                {
                    state.physical = serde_json::from_value(values).ok();
                }
            }
            S::DisabledReasonsChanged { disabled_reasons } => {
                self.params.disabled_reasons = disabled_reasons
            }
            S::ModelsChanged {
                models,
                attribution,
                piano_init,
                disabled_reasons,
            } => {
                let init = piano_init.unwrap_or_default();
                self.state.set_undamped(init.undamped);
                let title = models.active().map_or_else(
                    || self.editor.title().to_owned(),
                    |m| format!("Piano · {}", m.display_name),
                );
                self.editor.update_model(
                    title,
                    attribution,
                    init.string_counts
                        .as_deref()
                        .and_then(|v| v.try_into().ok()),
                );
                {
                    let mut state = self.backend.state.lock().unwrap();
                    state.init = init;
                    state.invalidate_physical(true);
                }
                self.models = models;
                self.params.disabled_reasons = disabled_reasons;
            }
            S::Hello {
                models,
                disabled_reasons,
                protocol_version,
                title,
                attribution,
                paired,
                values,
                piano,
                transpose,
                inverted_pedals,
                cjk_font_url,
                ..
            } => {
                if protocol_version != PROTOCOL_VERSION {
                    self.pair(false);
                    self.pairing_error = Some("Incompatible remote protocol".into());
                    return;
                }
                self.models = models;
                self.params.disabled_reasons = disabled_reasons;
                self.status = ConnectionStatus::Connected;
                self.pair(paired);
                self.transpose = transpose;
                self.host.pedals.store(inverted_pedals);
                self.cjk_font_url = cjk_font_url;
                for v in values {
                    self.params.apply_server_value(v.id, v.value);
                }
                let init = piano.unwrap_or_default();
                self.state.set_undamped(init.undamped);
                let counts = init
                    .string_counts
                    .as_deref()
                    .and_then(|v| v.try_into().ok());
                {
                    let mut state = self.backend.state.lock().unwrap();
                    state.init = init;
                    state.connected = true;
                    state.invalidate_physical(true);
                }
                self.editor = PianoEditor::with_backend(
                    self.backend.clone(),
                    self.state.clone(),
                    self.notes.clone(),
                    self.host.clone(),
                    title,
                    attribution,
                    counts,
                    0,
                    0,
                );
            }
            S::Paired { ok, error, .. } => {
                self.pair(ok);
                self.pairing_error = error;
                self.pairing_input.clear();
            }
            S::SetupChanged { setup } => self.setup.update(setup),
            S::ParamChanged { id, value } => {
                self.params.apply_server_value(id, value);
                if mirror::affects_physical_readouts(id) {
                    self.backend
                        .state
                        .lock()
                        .unwrap()
                        .invalidate_physical(false);
                }
            }
            S::ParamsChanged { values } => {
                let mut affects = false;
                for v in values {
                    self.params.apply_server_value(v.id, v.value);
                    affects |= mirror::affects_physical_readouts(v.id);
                }
                if affects {
                    self.backend
                        .state
                        .lock()
                        .unwrap()
                        .invalidate_physical(false);
                }
            }
            S::TransposeChanged { transpose } => self.transpose = transpose,
            S::InvertedPedalsChanged { inverted_pedals } => self.host.pedals.store(inverted_pedals),
            S::Telemetry {
                active_voices,
                active_partials,
                latency_samples,
                sample_rate_hz,
                cpu_load_percent,
                held,
                sounding,
                sustain,
                sostenuto,
                soft,
                peaks,
            } => {
                self.telemetry = TelemetryView {
                    active_voices,
                    active_partials,
                    latency_samples,
                    sample_rate_hz,
                    cpu_load_percent,
                };
                self.state
                    .publish_remote(held, sounding, sustain, sostenuto, soft);
                for (peak, v) in self.latest_peaks.iter_mut().zip(peaks) {
                    *peak = peak.max(v);
                }
            }
            S::Error { code, message } => {
                if code == "unauthorized" {
                    self.pair(false)
                }
                self.pairing_error = Some(message);
            }
            S::PianoEditsChanged {
                note_edits,
                string_edits,
                mts_has_master,
                mts_scale_name,
                scala_name,
                scala_description,
                scala_has_mapping,
            } => {
                let mut state = self.backend.state.lock().unwrap();
                let init = &mut state.init;
                if let Some(v) = note_edits {
                    init.note_edits = v;
                }
                if let Some(v) = string_edits {
                    init.string_edits = v;
                }
                if let Some(v) = mts_has_master {
                    init.mts_has_master = v;
                }
                if let Some(v) = mts_scale_name {
                    init.mts_scale_name = v;
                }
                if let Some(v) = scala_name {
                    init.scala_name = v;
                }
                if let Some(v) = scala_description {
                    init.scala_description = v;
                }
                if let Some(v) = scala_has_mapping {
                    init.scala_has_mapping = v;
                }
                state.invalidate_physical(false);
            }
        }
    }
    pub fn take_cjk_font_request(&mut self) -> Option<String> {
        if i18n::current_language() == Language::SimplifiedChinese
            && matches!(self.font, FontState::Idle)
        {
            let url = self.cjk_font_url.clone()?;
            self.font = FontState::Loading;
            Some(url)
        } else {
            None
        }
    }
    pub fn install_cjk_font_bytes(&mut self, ctx: &egui::Context, result: Result<Vec<u8>, String>) {
        self.font = match result {
            Ok(bytes) => {
                i18n::install_cjk_font(ctx, bytes);
                FontState::Loaded
            }
            Err(e) => FontState::Failed(e),
        };
        ctx.request_repaint();
    }
    fn release_notes(&mut self) {
        self.editor.release_notes();
        self.notes.release_all();
        self.cursor = self.notes.cursor();
        if self.paired {
            self.push(C::ReleaseAllNotes);
        }
    }
    fn drain_notes(&mut self) {
        let mut out = self.params.outgoing.lock().unwrap();
        self.notes.drain(&mut self.cursor, |change| {
            if self.paired {
                let key = change.key;
                if let Some(velocity) = change.strike {
                    out.push(C::NoteOn { key, velocity });
                }
                if !change.held {
                    out.push(C::NoteOff { key });
                }
            }
        });
    }
    pub fn draw(&mut self, ui: &mut Ui) {
        let now = Instant::now();
        // eframe prevents browser pinch-zoom on the canvas, so apply egui's two-finger pinch
        // gesture to its zoom factor.
        if let Some(pinch) = ui.input(|input| input.multi_touch())
            && pinch.zoom_delta.is_finite()
            && (pinch.zoom_delta - 1.0).abs() > 1e-4
        {
            let next = (ui.ctx().zoom_factor() * pinch.zoom_delta).clamp(0.5, 2.5);
            ui.ctx().set_zoom_factor(next);
        }
        let peaks = std::mem::take(&mut self.latest_peaks);
        for (meter, peak) in self.meters.iter_mut().zip(peaks) {
            meter.update(peak, now);
        }
        let instrument_active = self.editor.update();
        let focused = ui.input(|i| i.focused);
        if self.focused && !focused {
            self.release_notes();
        }
        self.focused = focused;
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
        let show_dock = WidthClass::of(ui.ctx().content_rect().width()) != WidthClass::Phone
            || self.keys_open_on_phone;
        if self.dock_visible && !show_dock {
            self.release_notes();
        }
        self.dock_visible = show_dock;
        if show_dock {
            egui::Panel::bottom("editor_dock")
                .resizable(false)
                // Use the dock's drawn height on the first frame, before egui knows its size.
                .min_size(dock_height)
                .frame(frame())
                .show(ui, |ui| {
                    ui.add_enabled_ui(self.paired, |ui| self.dock(ui, palette, tab));
                });
        }
        egui::CentralPanel::default().frame(frame()).show(ui, |ui| {
            if self.setup_open {
                let send = ui
                    .add_enabled_ui(self.paired, |ui| self.setup.ui(ui, palette))
                    .inner;
                if let Some(msg) = send {
                    self.push(msg);
                }
            } else if self.models_open {
                ui.add_enabled_ui(self.paired, |ui| {
                    if let Some(action) = models::models_overlay(ui, &self.models, &self.telemetry)
                    {
                        self.push(action.into());
                    }
                });
            } else if self.details_open {
                self.details(ui, palette);
            } else {
                ui.add_enabled_ui(self.paired, |ui| self.panel(ui, palette, tab));
            }
        });
        self.drain_notes();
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
            params: &self.params,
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
            params: &self.params,
        };
        match tab {
            Tab::Play => self.editor.play(ui, frame),
            Tab::Edit => self.editor.edit(ui, frame),
        }
    }

    fn status_label(&self) -> String {
        match self.status {
            ConnectionStatus::Connecting => "Connecting".into(),
            ConnectionStatus::Connected => if self.paired { "Paired" } else { "Locked" }.into(),
            ConnectionStatus::Disconnected { retry_in_secs } => {
                format!("Offline · {retry_in_secs}s")
            }
        }
    }
    fn header(&mut self, ui: &mut Ui, palette: Palette) {
        let phone = WidthClass::of(ui.ctx().content_rect().width()) == WidthClass::Phone;
        let split = ui.available_width() < 780.;
        let previous = self.view();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            if !split {
                Wordmark::show(&mut self.wordmark, ui, 26., palette.ink);
            }
            if ui.available_width() > 850. {
                ui.label(eyebrow(self.editor.title(), palette));
            }
            for (tab, label) in [(Tab::Play, &texts::PLAY), (Tab::Edit, &texts::EDIT)] {
                if describe(
                    pill(
                        ui,
                        label.short(),
                        self.tab == tab
                            && !self.models_open
                            && !self.details_open
                            && !self.setup_open,
                        palette,
                    ),
                    label,
                )
                .clicked()
                {
                    self.select_tab(tab);
                }
            }
            if describe(
                pill(ui, texts::SETUP.short(), self.setup_open, palette),
                &texts::SETUP,
            )
            .clicked()
            {
                self.open_setup();
            }
            if phone && pill(ui, "Keys", self.keys_open_on_phone, palette).clicked() {
                self.keys_open_on_phone = !self.keys_open_on_phone;
            }
            if !self.local {
                ui.colored_label(
                    if self.paired {
                        egui::Color32::from_rgb(35, 161, 109)
                    } else {
                        palette.ink
                    },
                    "●",
                )
                .on_hover_text(self.status_label());
                if !phone || ui.available_width() > 100. {
                    ui.label(self.status_label());
                }
            }
            if !split {
                self.controls(ui, palette);
            }
        });
        if split && ui.available_width() < 400. {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(self.paired, |ui| self.transpose_controls(ui));
                self.trailing_controls(ui, palette);
            });
        } else if split {
            ui.horizontal_wrapped(|ui| self.controls(ui, palette));
        }
        self.finish_view_change(previous);
        if !self.paired && self.status == ConnectionStatus::Connected {
            ui.horizontal(|ui| {
                ui.label("Pairing code");
                let r =
                    ui.add(egui::TextEdit::singleline(&mut self.pairing_input).desired_width(104.));
                if ui.button("Pair").clicked()
                    || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    self.submit_pairing_code(&self.pairing_input);
                }
            });
        }
        if let Some(error) = &self.pairing_error {
            ui.label(error);
        }
    }
    fn controls(&mut self, ui: &mut Ui, palette: Palette) {
        ui.add_enabled_ui(self.paired, |ui| self.transpose_controls(ui));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            self.trailing_controls(ui, palette)
        });
    }
    /// Details and Theme, at the end of the header's row.
    fn trailing_controls(&mut self, ui: &mut Ui, palette: Palette) {
        if models::models_button(ui, self.models_open, palette).clicked() {
            self.models_open = !self.models_open;
            self.details_open = false;
            self.setup_open = false;
        }
        ui.add_enabled_ui(self.paired, |ui| {
            if let Some(action) = models::ab_header_toggle(ui, &self.models) {
                self.push(action.into())
            }
        });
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
        if old != shift && self.paired {
            self.transpose = shift;
            self.push(C::SetTranspose { transpose: shift });
        }
    }

    fn details(&mut self, ui: &mut Ui, palette: Palette) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(eyebrow("MODEL", palette));
            models::telemetry_section(ui, self.models.active(), &self.telemetry);
            ui.label(self.editor.details());
            ui.separator();
            if !self.local {
                ui.label(self.status_label());
                if ui.button("Forget pairing").clicked() {
                    self.release_notes();
                    self.pair(false);
                    self.forget = true;
                    self.pairing_input.clear();
                    self.pairing_error = None;
                }
                ui.separator();
            }
            ui.label("Language");
            for lang in Language::ALL {
                let label = if lang == Language::SimplifiedChinese
                    && !matches!(self.font, FontState::Loaded)
                {
                    "Chinese"
                } else {
                    lang.native_name()
                };
                if ui
                    .selectable_label(i18n::current_language() == lang, label)
                    .clicked()
                {
                    i18n::set_language(lang);
                }
            }
            match &self.font {
                FontState::Idle => {}
                FontState::Loading => {
                    ui.small("Loading Chinese font…");
                }
                FontState::Loaded => {
                    ui.small("Chinese font loaded");
                }
                FontState::Failed(e) => {
                    ui.label(e);
                    if ui.button("Retry").clicked() {
                        self.font = FontState::Idle;
                    }
                }
            }
            if (ui.ctx().zoom_factor() - 1.).abs() > 0.01 && ui.button("Reset zoom").clicked() {
                ui.ctx().set_zoom_factor(1.);
            }
        });
    }
    fn view(&self) -> (Tab, bool, bool, bool) {
        (
            self.tab,
            self.details_open,
            self.models_open,
            self.setup_open,
        )
    }

    fn select_tab(&mut self, tab: Tab) {
        self.models_open = false;
        self.tab = tab;
        self.details_open = false;
        self.setup_open = false;
    }

    fn toggle_details(&mut self) {
        self.models_open = false;
        self.setup_open = false;
        self.details_open = !self.details_open;
    }

    /// Opens *Setup* and asks the app for its current audio and MIDI setup.
    fn open_setup(&mut self) {
        self.models_open = false;
        self.details_open = false;
        self.setup_open = true;
        if self.paired {
            let msg = self.setup.refresh();
            self.push(msg);
        }
    }

    fn toggle_theme(&mut self) {
        self.theme = if self.theme == Theme::Dark {
            Theme::Light
        } else {
            Theme::Dark
        };
    }

    /// A view change lets go of the editor's notes and closes its popups.
    fn finish_view_change(&mut self, previous: (Tab, bool, bool, bool)) {
        if previous != self.view() {
            finish_gestures(&self.params, self.host.as_ref());
            self.release_notes();
            self.editor.view_changed();
        }
    }
}
