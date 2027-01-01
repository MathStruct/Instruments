//! The plugin GUI: egui through egui-baseview, embedded in the window the host provides
//! (ADR-0006). Parameters and engine telemetry cross threads through atomics.

mod language;
mod presets;
mod system_theme;

use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use clack_extensions::gui::{
    AspectRatioStrategy, GuiApiType, GuiConfiguration, GuiResizeHints, GuiSize, HostGui,
    PluginGuiImpl, Window,
};
use clack_plugin::prelude::*;
use egui_baseview::baseview::dpi::LogicalSize;
use egui_baseview::{EguiWindow, EguiWindowSettings, RepaintNotifier};

use crate::texts;
use egui::{RichText, Ui};
use instruments_gui::describe;
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{
    EditorHost, FRAME_INTERVAL, Frame, InstrumentEditor, Tab, configure, eyebrow, finish_gestures,
    meter::{Meter, OutputPeaks},
    palette::Palette,
    pill, repaint_interval,
    size::{self, WidthClass},
    theme_toggle,
    wordmark::{CREDITS, Wordmark},
};
use instruments_instrument::{Instrument, editor_notes::EditorNotes};
use instruments_params::Theme;
use instruments_params::midi_map::{InvertedPedals, Pedal};

pub(crate) use instruments_gui::size::EditorSize;

use crate::{
    ImportFeedback, InstrumentMainThread, InstrumentShared, PendingImport, plugin_name,
    request_parameter_flush,
};

/// The size of the baseview window for a size in the host's units. CLAP's units are physical
/// pixels on Windows and X11 and logical points on macOS. baseview 0.4.2 takes a physical size
/// unchanged; on X11 a logical one would be scaled by `Xft.dpi` (or 1.0 when unset), not by the
/// host's scale, so a host scale of 2 gave a 720 × 400 window drawn at 1440 × 800.
fn window_size([width, height]: [u32; 2]) -> egui_baseview::baseview::dpi::Size {
    if cfg!(target_os = "macos") {
        LogicalSize::new(f64::from(width), f64::from(height)).into()
    } else {
        egui_baseview::baseview::dpi::PhysicalSize::new(width, height).into()
    }
}

/// An open editor window.
pub(crate) struct PluginWindow<'host, I: Instrument> {
    window: egui_baseview::baseview::Window,
    repaint: RepaintNotifier,
    instrument: Arc<I>,
    host: EditorHostLifetime<'host>,
    name: String,
    theme_detection: Option<JoinHandle<()>>,
    editor_notes: Arc<EditorNotes>,
}

impl<'host, I: Editor> PluginWindow<'host, I> {
    fn open(
        parent: Window<'_, '_>,
        shared: &InstrumentShared<I>,
        host_size: [u32; 2],
        scale: f64,
        host: HostSharedHandle<'host>,
    ) -> Result<Self, PluginError> {
        let name = plugin_name::<I>();
        let repaint = RepaintNotifier::new();
        let settings = EguiWindowSettings::new()
            .with_title(&name)
            .with_size(window_size(host_size))
            .with_resizable(true)
            .with_parent(&parent)
            .with_fallback_scale_factor(scale)
            .with_repaint_notifier(repaint.clone())
            .with_repaint_poll_interval(FRAME_INTERVAL);
        let host = EditorHostLifetime::new(
            host,
            Arc::clone(&shared.state_dirty),
            Arc::clone(&shared.midi),
        );
        let (start_on_edit, _) = crate::testing::editor_start();
        let system_theme = Arc::new(AtomicU8::new(Theme::Light as u8));
        let editor_host: Arc<dyn EditorHost> = host.callbacks.clone();
        let app = EditorApp::new(
            shared,
            editor_host,
            Arc::clone(&system_theme),
            if start_on_edit { Tab::Edit } else { Tab::Play },
            crate::testing::editor_presets_open(),
        );
        // The host only sees a generic error; print the cause for its log (main thread, not
        // the audio thread, so writing to stderr is fine here).
        let window = EguiWindow::create(settings, app).map_err(|e| {
            eprintln!("{}: could not open the editor window: {e:?}", name);
            PluginError::Message("Could not open the editor window")
        })?;
        let theme_repaint = repaint.clone();
        let theme_detection = thread::Builder::new()
            .name(format!("{}-system-theme", I::INFO.id))
            .spawn(move || {
                let theme = system_theme::detect().unwrap_or(Theme::Light);
                system_theme.store(theme as u8, Ordering::Relaxed);
                theme_repaint.request_repaint();
            })
            .ok();
        Ok(Self {
            window,
            theme_detection,
            repaint,
            host,
            instrument: Arc::clone(&shared.instrument),
            name,
            editor_notes: Arc::clone(&shared.editor_notes),
        })
    }
}

impl<I: Instrument> PluginWindow<'_, I> {
    pub(crate) fn request_repaint(&self) {
        self.repaint.request_repaint();
    }

    fn show(&self) -> Result<(), PluginError> {
        self.window
            .show()
            .map_err(|_| PluginError::Message("Could not show the editor window"))
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.host.callbacks.midi.close_menu();
        self.window
            .hide()
            .map_err(|_| PluginError::Message("Could not hide the editor window"))
    }

    fn resize(&self, host_size: [u32; 2]) -> Result<(), PluginError> {
        self.window.resize(window_size(host_size)).map_err(|error| {
            eprintln!("{}: could not resize the editor: {error}", self.name);
            PluginError::Message("Could not resize the editor window")
        })
    }
}

impl<I: Instrument> Drop for PluginWindow<'_, I> {
    fn drop(&mut self) {
        self.host.callbacks.midi.close_menu();
        finish_gestures(self.instrument.store(), self.host.callbacks.as_ref());
        // Closing the editor lets go of its notes (T-046 D3).
        if self.editor_notes.release_all() {
            self.host.callbacks.request_process();
        }
        // Keep plugin code loaded until the one-shot query returns (bounded by its deadline).
        if let Some(worker) = self.theme_detection.take() {
            let _ = worker.join();
        }
    }
}

/// Keeps the CLAP callback available only for the lifetime of the owning editor.
struct EditorHostLifetime<'host> {
    callbacks: Arc<ClapEditorHost>,
    lifetime: PhantomData<HostSharedHandle<'host>>,
}

impl<'host> EditorHostLifetime<'host> {
    fn new(
        host: HostSharedHandle<'host>,
        state_dirty: Arc<AtomicBool>,
        midi: Arc<crate::midi::MidiState>,
    ) -> Self {
        // SAFETY: this private handle is accessed only while holding its mutex. Drop clears it
        // before the plugin can be destroyed, including if window creation fails.
        #[allow(unsafe_code)]
        let host = unsafe { host.with_arbitrary_lifetime() };
        Self {
            callbacks: Arc::new(ClapEditorHost {
                handle: Mutex::new(Some(host)),
                state_dirty,
                midi,
            }),
            lifetime: PhantomData,
        }
    }
}

impl Drop for EditorHostLifetime<'_> {
    fn drop(&mut self) {
        self.callbacks.handle.lock().unwrap().take();
    }
}

struct ClapEditorHost {
    midi: Arc<crate::midi::MidiState>,
    handle: Mutex<Option<HostSharedHandle<'static>>>,
    state_dirty: Arc<AtomicBool>,
}

impl instruments_gui::MidiMapping for ClapEditorHost {
    fn mapping(&self, id: u32) -> Option<instruments_params::midi_map::Mapping> {
        self.midi.mapping(id)
    }

    fn set(&self, id: u32, mapping: Option<instruments_params::midi_map::Mapping>) {
        match self.midi.set(id, mapping) {
            Some(true) => self.mark_dirty(),
            Some(false) => self.request_callback(),
            None => {}
        }
    }

    fn learn(&self, id: u32) {
        self.midi.learn(id);
        self.request_process();
    }

    fn learning(&self) -> Option<u32> {
        self.midi.learning()
    }

    fn cancel_learn(&self) {
        self.midi.cancel_learn();
    }

    fn poll_learn(&self) -> Option<(instruments_params::midi_map::Source, u8)> {
        self.midi.poll_learn()
    }

    fn project_override(&self) -> bool {
        self.midi.project_override()
    }

    fn set_project_override(&self, enabled: bool) {
        if self.midi.set_project_override(enabled) {
            self.mark_dirty();
        }
    }
}

impl EditorHost for ClapEditorHost {
    fn midi(&self) -> Option<&dyn instruments_gui::MidiMapping> {
        Some(self)
    }

    fn inverted_pedals(&self) -> Option<InvertedPedals> {
        Some(self.midi.pedals.load())
    }

    fn set_pedal_inverted(&self, pedal: Pedal, inverted: bool) {
        self.midi.set_pedal_inverted(pedal, inverted);
        self.request_process();
        self.request_callback();
    }

    fn request_flush(&self) {
        if let Some(host) = self.handle.lock().unwrap().as_ref() {
            request_parameter_flush(host);
        }
    }

    fn request_process(&self) {
        if let Some(host) = self.handle.lock().unwrap().as_ref() {
            host.request_process();
        }
    }

    fn request_callback(&self) {
        if let Some(host) = self.handle.lock().unwrap().as_ref() {
            host.request_callback();
        }
    }

    fn mark_dirty(&self) {
        self.state_dirty.store(true, Ordering::Release);
        self.request_callback();
    }
}

/// The egui application: draws the shell and the instrument panels each frame.
struct NativeParams<I>(Arc<I>);
impl<I: Instrument> instruments_gui::ParamAccess for NativeParams<I> {
    fn table(&self) -> instruments_params::ParamTable {
        I::PARAMETERS
    }
    fn value(&self, i: usize) -> f32 {
        self.0.store().value(i)
    }
    fn set(&self, i: usize, v: f32) {
        self.0.store().set(i, v)
    }
    fn set_gesture(&self, i: usize, v: bool) -> bool {
        self.0.store().set_gesture(i, v)
    }
    fn param_disabled_reason(&self, i: usize) -> Option<String> {
        self.0.param_disabled_reason(i).map(String::from)
    }
}
use instruments_gui::models::{self, ModelAction, TelemetryView, ToolboxStateView};
struct EditorApp<I: Instrument> {
    params: NativeParams<I>,
    manager: Arc<instruments_instrument::ModelManager<I>>,
    telemetry: Arc<instruments_instrument::swap::TelemetryMeters>,
    models: ToolboxStateView,
    generation: u64,
    models_open: bool,
    midi: Arc<crate::midi::MidiState>,
    host: Arc<dyn EditorHost>,
    instrument: Arc<I>,
    editor: Box<dyn InstrumentEditor>,
    peaks: Arc<OutputPeaks>,
    meters: [Meter; 2],
    transpose: Arc<AtomicI8>,
    theme: Arc<AtomicU8>,
    system_theme: Arc<AtomicU8>,
    tab: Tab,
    details_open: bool,
    language: Option<Arc<Mutex<language::Settings>>>,
    language_error: Option<language::SaveError>,
    /// The Presets overlay (T-030 D3), opened from the header beside *Details*.
    presets_open: bool,
    wordmark: Option<Wordmark>,
    /// The Presets overlay's state (T-030).
    presets_panel: presets::PresetsPanel<I>,
    pending_import: Arc<Mutex<Option<PendingImport>>>,
    import_feedback: Arc<Mutex<Option<ImportFeedback>>>,
    grip: Grip,
}

/// The corner grip (T-045 D1): a drag asks the main thread, through `request`, to have the
/// host resize the window.
struct Grip {
    request: Arc<EditorSize>,
    /// The window's corner minus the pointer when the drag began.
    offset: Option<[f32; 2]>,
    last: Option<[u32; 2]>,
}

impl Grip {
    const SIZE: f32 = 14.0;

    fn new(request: Arc<EditorSize>) -> Self {
        Self {
            request,
            offset: None,
            last: None,
        }
    }

    fn show(&mut self, ui: &mut Ui, host: &dyn EditorHost, palette: Palette) {
        let window = ui.ctx().content_rect();
        let rect =
            egui::Rect::from_min_max(window.max - egui::vec2(Self::SIZE, Self::SIZE), window.max);
        let response = ui
            .interact(rect, ui.scope_id().with("resize_grip"), egui::Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeNwSe);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, texts::RESIZE.short())
        });
        let response = describe(response, &texts::RESIZE);
        let pointer = ui.input(|input| input.pointer.interact_pos());
        if response.drag_started()
            && let Some(pointer) = pointer
        {
            self.offset = Some([window.max.x - pointer.x, window.max.y - pointer.y]);
        }
        if response.dragged()
            && let (Some(offset), Some(pointer)) = (self.offset, pointer)
        {
            let size = size::grip_size([pointer.x, pointer.y], offset);
            if self.last != Some(size) {
                self.last = Some(size);
                self.request.set(size);
                host.request_callback();
            }
        }
        if response.drag_stopped() {
            self.offset = None;
            self.last = None;
        }
        let colour = if response.hovered() || response.dragged() {
            palette.ink
        } else {
            palette.strong
        };
        let painter = ui.painter_at(rect);
        for step in [4.0, 8.0, 12.0] {
            painter.line_segment(
                [
                    rect.max - egui::vec2(step, 2.0),
                    rect.max - egui::vec2(2.0, step),
                ],
                egui::Stroke::new(1.0, colour),
            );
        }
    }
}

impl<I: Editor> egui_baseview::App for EditorApp<I> {
    fn build(
        &mut self,
        ctx: egui::Context,
        _frame: &mut egui_baseview::Frame,
    ) -> Result<(), egui_baseview::baseview::HandlerError> {
        // egui-baseview resizes its window when egui's zoom factor changes.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        self.language = Some(language::process_settings());
        configure(&ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut egui_baseview::Frame) {
        self.draw(ui);
    }
}

impl<I: Editor> EditorApp<I> {
    fn new(
        shared: &InstrumentShared<I>,
        host: Arc<dyn EditorHost>,
        system_theme: Arc<AtomicU8>,
        tab: Tab,
        presets_open: bool,
    ) -> Self {
        Self {
            midi: Arc::clone(&shared.midi),
            params: NativeParams(shared.instrument.clone()),
            manager: shared.model_manager.clone(),
            telemetry: shared.meters.clone(),
            generation: shared.model_manager.generation(),
            models: ToolboxStateView::read(&shared.model_manager),
            models_open: false,
            editor: I::create_editor(shared, Arc::clone(&host)),
            host,
            instrument: Arc::clone(&shared.instrument),
            peaks: Arc::clone(&shared.peaks),
            meters: Default::default(),
            transpose: Arc::clone(&shared.transpose),
            theme: Arc::clone(&shared.theme),
            system_theme,
            tab,
            details_open: false,
            language: None,
            language_error: None,
            presets_open,
            wordmark: None,
            presets_panel: presets::PresetsPanel::scan(&shared.import_feedback),
            pending_import: Arc::clone(&shared.pending_import),
            import_feedback: Arc::clone(&shared.import_feedback),
            grip: Grip::new(Arc::clone(&shared.grip_request)),
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        if self.midi.take_menu_close() {
            instruments_gui::cancel_midi_menu(ui.ctx(), self.host.as_ref());
        }
        let now = Instant::now();
        for (meter, peak) in self.meters.iter_mut().zip(self.peaks.take_peaks()) {
            meter.update(peak, now);
        }
        let generation = self.manager.generation();
        if self.generation != generation {
            self.generation = generation;
            self.models = ToolboxStateView::read(&self.manager);
            // A committed switch marks the project changed on the main thread.
            if self.manager.switch_committed() {
                self.host.request_callback();
            }
        }
        if matches!(
            self.models.status,
            models::ModelSwitchStatusView::Loading(_)
        ) {
            self.host.request_process();
        }
        let instrument_active = self.editor.update();
        // Losing the window's focus lets go of the editor's notes (T-046 D3).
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

        let theme = match Theme::from(self.theme.load(Ordering::Relaxed)) {
            Theme::System => self.system_theme.load(Ordering::Relaxed).into(),
            chosen => chosen,
        };
        let (palette, egui_theme) = if theme == Theme::Dark {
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

        egui::Panel::top("editor_header")
            .resizable(false)
            .frame(frame())
            .show(ui, |ui| self.header(ui, palette, theme));
        egui::Panel::bottom("editor_dock")
            .resizable(false)
            // Use the dock's drawn height on the first frame, before egui knows its size.
            .min_size(self.editor.dock_height())
            .frame(frame())
            .show(ui, |ui| {
                let frame = Self::panel_frame(
                    ui,
                    self.host.as_ref(),
                    &self.params,
                    &mut self.meters,
                    palette,
                    self.tab,
                );
                self.editor.dock(ui, frame);
            });
        let corner = ui.ctx().content_rect().max - egui::vec2(Grip::SIZE, Grip::SIZE);
        let grip = &mut self.grip;
        let host = self.host.as_ref();
        egui::Area::new(egui::Id::unique("resize_grip"))
            .fixed_pos(corner)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| grip.show(ui, host, palette));
        egui::CentralPanel::default().frame(frame()).show(ui, |ui| {
            if self.models_open {
                if let Some(a) = models::models_overlay(ui, &self.models, &self.read_telemetry()) {
                    self.model_action(a)
                }
            } else if self.details_open {
                self.details(ui, palette);
            } else if self.presets_open {
                self.presets(ui, palette);
            } else {
                let frame = Self::panel_frame(
                    ui,
                    self.host.as_ref(),
                    &self.params,
                    &mut self.meters,
                    palette,
                    self.tab,
                );
                match self.tab {
                    Tab::Play => self.editor.play(ui, frame),
                    Tab::Edit => self.editor.edit(ui, frame),
                }
            }
        });
        if let Some(tab) = self.editor.take_tab_request() {
            let previous = self.view();
            self.select_tab(tab);
            self.finish_view_change(previous);
            ui.ctx().request_repaint();
        }
        instruments_gui::finish_midi_frame(ui.ctx(), self.host.as_ref());
    }

    fn panel_frame<'a>(
        ui: &Ui,
        host: &'a dyn EditorHost,
        params: &'a NativeParams<I>,
        meters: &'a mut [Meter; 2],
        palette: Palette,
        tab: Tab,
    ) -> Frame<'a> {
        Frame {
            host,
            palette,
            class: WidthClass::of(ui.ctx().content_rect().width()),
            tab,
            meters,
            params,
        }
    }

    fn read_telemetry(&self) -> TelemetryView {
        let t = self.telemetry.read();
        TelemetryView {
            active_voices: t.active_voices,
            active_partials: t.active_partials,
            latency_samples: t.latency_samples,
            sample_rate_hz: t.sample_rate_hz,
            cpu_load_percent: t.cpu_load_percent,
        }
    }
    fn model_action(&self, a: ModelAction) {
        if a == ModelAction::Rescan {
            // Discovery reads directories: never inside a frame.
            self.manager
                .rescan_in_background(|| instruments_instrument::ModelCatalog::scan::<I>(&[], &[]));
        } else if a
            .apply(&self.manager, || {
                instruments_instrument::ModelCatalog::scan::<I>(&[], &[])
            })
            .is_ok()
        {
            self.host.mark_dirty();
            self.host.request_process();
            self.host.request_callback();
        }
    }
    fn model_controls(&mut self, ui: &mut Ui, palette: Palette) {
        if models::models_button(ui, self.models_open, palette).clicked() {
            self.models_open = !self.models_open;
            self.details_open = false;
            self.presets_open = false;
        }
        if let Some(a) = models::ab_header_toggle(ui, &self.models) {
            self.model_action(a)
        }
    }
    fn header(&mut self, ui: &mut Ui, palette: Palette, effective: Theme) {
        let previous = self.view();
        let compact = ui.available_width() < 560.;
        let split = compact && self.models.models.len() >= 2;
        ui.horizontal(|ui| {
            if compact {
                ui.spacing_mut().button_padding.x = 2.;
                ui.spacing_mut().item_spacing.x = 2.;
            } else {
                ui.spacing_mut().item_spacing.x = 6.;
            }
            // Reserve room for all performance controls at the minimum editor width.
            if ui.available_width() >= 760.0 {
                Wordmark::show(&mut self.wordmark, ui, 26.0, palette.ink);
                ui.add_space(12.0);
            }
            // Only wide windows have room for the model's name beside the transpose controls;
            // the others leave it to Details.
            if WidthClass::of(ui.ctx().content_rect().width()) == WidthClass::Wide {
                ui.label(eyebrow(self.editor.title(), palette));
                ui.add_space(12.0);
            }
            for (tab, label) in [(Tab::Play, &texts::PLAY), (Tab::Edit, &texts::EDIT)] {
                let selected = self.tab == tab
                    && !self.models_open
                    && !self.details_open
                    && !self.presets_open;
                if describe(pill(ui, label.short(), selected, palette), label).clicked() {
                    self.select_tab(tab);
                }
            }
            self.transpose_controls(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme_toggle(ui, effective, palette).clicked() {
                    // Like the website: the first click leaves "System" for the opposite of
                    // what is shown.
                    let next = if effective == Theme::Dark {
                        Theme::Light
                    } else {
                        Theme::Dark
                    };
                    self.theme.store(next as u8, Ordering::Relaxed);
                    self.host.mark_dirty();
                    ui.ctx().request_repaint();
                }
                if describe(
                    pill(ui, texts::DETAILS.short(), self.details_open, palette),
                    &texts::DETAILS,
                )
                .clicked()
                {
                    self.models_open = false;
                    self.details_open = !self.details_open;
                    self.presets_open = false;
                }
                if describe(
                    pill(ui, texts::PRESETS.short(), self.presets_open, palette),
                    &texts::PRESETS,
                )
                .clicked()
                {
                    self.models_open = false;
                    self.presets_open = !self.presets_open;
                    self.details_open = false;
                }
                if !split {
                    self.model_controls(ui, palette);
                }
            });
        });
        if split {
            ui.horizontal(|ui| self.model_controls(ui, palette));
        }
        self.finish_view_change(previous);
    }

    fn view(&self) -> (Tab, bool, bool, bool) {
        (
            self.tab,
            self.details_open,
            self.presets_open,
            self.models_open,
        )
    }

    fn select_tab(&mut self, tab: Tab) {
        self.models_open = false;
        self.tab = tab;
        self.details_open = false;
        self.presets_open = false;
    }

    fn finish_view_change(&mut self, previous: (Tab, bool, bool, bool)) {
        let (_, _, presets_were_open, _) = previous;
        if presets_were_open && !self.presets_open {
            // Closing the overlay voids its pending overwrite confirmation.
            self.presets_panel.close();
        }
        if previous != self.view() {
            finish_gestures(self.instrument.store(), self.host.as_ref());
            self.editor.release_notes();
            self.editor.view_changed();
        }
    }

    fn transpose_controls(&self, ui: &mut Ui) {
        use instruments_params::MAX_TRANSPOSE;
        let old = self.transpose.load(Ordering::Relaxed);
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
        if shift != old {
            self.transpose.store(shift, Ordering::Relaxed);
            self.host.mark_dirty();
        }
    }

    fn details(&mut self, ui: &mut Ui, palette: Palette) {
        let area = egui::ScrollArea::vertical()
            .id_salt("details")
            .show(ui, |ui| {
                language::chooser(ui, self.language.as_deref(), &mut self.language_error);
                ui.separator();
                ui.label(eyebrow(texts::MODEL.text(), palette));
                models::telemetry_section(ui, self.models.active(), &self.read_telemetry());
                ui.label(self.editor.details());
                ui.separator();
                for (credit, licence) in CREDITS {
                    ui.label(credit);
                    let header = egui::CollapsingHeader::new(
                        RichText::new(texts::FONT_LICENCE.short()).color(palette.secondary),
                    )
                    .id_salt(credit)
                    .show(ui, |ui| {
                        ui.label(licence);
                    });
                    describe(header.header_response, &texts::FONT_LICENCE);
                    ui.add_space(6.0);
                }
            });
        describe_scrollbars(ui, &area);
    }

    /// The Presets overlay (T-030 D3): factory and user presets, file import and export, with
    /// the applied import's inline feedback. The bottom dock stays visible.
    fn presets(&mut self, ui: &mut Ui, palette: Palette) {
        let class = WidthClass::of(ui.ctx().content_rect().width());
        self.presets_panel.show(
            ui,
            &presets::Frame {
                instrument: &self.instrument,
                manager: &self.manager,
                host: self.host.as_ref(),
                pending: &self.pending_import,
                feedback: &self.import_feedback,
                palette,
                class,
            },
        );
    }
}

#[cfg(test)]
mod tests;

impl<I: Editor> PluginGuiImpl for InstrumentMainThread<'_, I> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        GuiApiType::default_for_current_platform() == Some(configuration.api_type)
            && !configuration.is_floating
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration {
            api_type: GuiApiType::default_for_current_platform()?,
            is_floating: false,
        })
    }

    fn create(&self, configuration: GuiConfiguration) -> Result<(), PluginError> {
        if self.is_api_supported(configuration) {
            Ok(())
        } else {
            Err(PluginError::Message(
                "Only embedded windows of the platform's API are supported",
            ))
        }
    }

    fn destroy(&self) {
        drop(self.gui.take());
        self.gui_host_size.set(None);
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        let old_scale = self.gui_scale.replace(scale);
        if self.gui.borrow().is_none()
            && size::host_units_per_point(scale) != size::host_units_per_point(old_scale)
        {
            self.gui_host_size.set(None);
        }
        Ok(())
    }

    fn get_size(&self) -> Option<GuiSize> {
        let [width, height] = self.editor_host_size();
        Some(GuiSize { width, height })
    }

    fn can_resize(&self) -> bool {
        true
    }

    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        Some(GuiResizeHints {
            can_resize_horizontally: true,
            can_resize_vertically: true,
            strategy: AspectRatioStrategy::Disregard,
        })
    }

    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        let [width, height] = size::adjust([size.width, size.height], self.gui_scale.get());
        Some(GuiSize { width, height })
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        self.resize_editor([size.width, size.height])
    }

    fn set_parent(&self, window: Window) -> Result<(), PluginError> {
        let host_size = self.editor_host_size();
        let gui = PluginWindow::open(
            window,
            self.shared,
            host_size,
            self.gui_scale.get(),
            self.host.shared(),
        )?;
        self.gui_host_size.set(Some(host_size));
        self.gui.replace(Some(gui));
        Ok(())
    }

    fn set_transient(&self, _window: Window) -> Result<(), PluginError> {
        Ok(())
    }

    fn show(&self) -> Result<(), PluginError> {
        let gui = self.gui.borrow();
        let gui = gui
            .as_ref()
            .ok_or(PluginError::Message("Editor has no parent"))?;
        gui.show()?;
        gui.request_repaint();
        Ok(())
    }

    fn hide(&self) -> Result<(), PluginError> {
        // A hidden editor lets go of its notes (T-046 D3).
        if self.shared.editor_notes.release_all() {
            self.host.shared().request_process();
        }
        let gui = self.gui.borrow();
        let gui = gui
            .as_ref()
            .ok_or(PluginError::Message("Editor has no parent"))?;
        gui.hide()
    }
}

impl<I: Editor> InstrumentMainThread<'_, I> {
    fn editor_host_size(&self) -> [u32; 2] {
        self.gui_host_size
            .get()
            .unwrap_or_else(|| size::to_host(self.shared.editor_size.get(), self.gui_scale.get()))
    }

    /// Resizes the editor to a size in the host's units (within the limits), keeps it for the
    /// project, and marks the state dirty if it changed.
    fn resize_editor(&self, host_size: [u32; 2]) -> Result<(), PluginError> {
        let scale = self.gui_scale.get();
        let host_size = size::adjust(host_size, scale);
        if let Some(gui) = self.gui.borrow().as_ref() {
            gui.resize(host_size)?;
        }
        let logical = size::from_host(host_size, scale);
        let changed = self.shared.editor_size.get() != size::clamp(logical);
        self.shared.editor_size.set(logical);
        self.gui_host_size.set(Some(host_size));
        if changed
            && let Some(state) = self
                .host
                .get_extension::<clack_extensions::state::HostState>()
        {
            state.mark_dirty(&self.host);
        }
        Ok(())
    }

    /// Asks the host for the size the corner grip was dragged to; the window follows when the
    /// host accepts (CLAP does not promise a `set_size` afterwards).
    pub(crate) fn handle_grip_request(&self) {
        let Some(logical) = self.shared.grip_request.take() else {
            return;
        };
        let Some(gui) = self.host.get_extension::<HostGui>() else {
            return;
        };
        let [width, height] = size::to_host(logical, self.gui_scale.get());
        if gui
            .request_resize(self.host.as_shared(), width, height)
            .is_ok()
        {
            let _ = self.resize_editor([width, height]);
        }
    }
}

pub(crate) mod testing;

/// Connects an instrument to the embedded editor and publishes its telemetry.
pub(crate) trait Editor: Instrument {
    const HAS_EDITOR: bool;

    type EditorState: Send + Sync;

    fn new_for_plugin() -> Result<Self, PluginError> {
        Self::new()
            .map_err(std::io::Error::other)
            .map_err(Into::into)
    }

    fn connected(_shared: &InstrumentShared<Self>) {}

    fn editor_state(&self) -> Self::EditorState;

    fn publish_editor_state(_state: &Self::EditorState, _engine: &Self::Engine) {}

    fn create_editor(
        shared: &InstrumentShared<Self>,
        host: Arc<dyn EditorHost>,
    ) -> Box<dyn InstrumentEditor>;
}
