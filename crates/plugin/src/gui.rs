//! The plugin GUI: egui through egui-baseview, embedded in the window the host provides
//! (ADR-0006). Parameters and engine telemetry cross threads through atomics.

mod inspector;
mod keyboard;
mod meter;
pub mod model;
mod outline;
mod palette;
mod presets;
mod size;
mod slider;
mod system_theme;
mod tunings;
pub(crate) mod view;
mod wordmark;

use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use clack_extensions::gui::{
    AspectRatioStrategy, GuiApiType, GuiConfiguration, GuiResizeHints, GuiSize, HostGui,
    PluginGuiImpl, Window,
};
use clack_plugin::prelude::*;
use egui_baseview::baseview::dpi::LogicalSize;
use egui_baseview::{EguiWindow, EguiWindowSettings, RepaintNotifier};

use egui::{Color32, RichText, Ui};
use instruments_params::{ParamCell, Scale, Theme};

use self::palette::{PILL, Palette};
pub(crate) use self::size::EditorSize;
use self::size::WidthClass;
use self::wordmark::Wordmark;

use crate::view::{EngineView, KeySnapshot};
use crate::{
    ImportFeedback, InstrumentMainThread, InstrumentShared, PendingImport, request_parameter_flush,
};
use instruments_instrument::Instrument;
use instruments_piano::{
    Piano,
    params::{MTS, SharedParams, is_inactive},
};

/// The note selected until the user picks one: C4 (T-046 D6).
pub(crate) const DEFAULT_SELECTED_NOTE: u8 = 60;

const FRAME_INTERVAL: Duration = Duration::from_millis(33);
const IDLE_INTERVAL: Duration = Duration::from_millis(250);
const SLIDER_WIDTH: f32 = 125.0;
const VALUE_WIDTH: f32 = 80.0;

fn repaint_interval(meters_active: [bool; 2], keys: &KeySnapshot, pointer_over: bool) -> Duration {
    if meters_active.into_iter().any(|active| active)
        || !keys.held.is_empty()
        || !keys.sounding.is_empty()
        || pointer_over
    {
        FRAME_INTERVAL
    } else {
        IDLE_INTERVAL
    }
}

const GROUPS: [&str; 6] = [
    "Tuning",
    "Hammer",
    "Strings",
    "Soundboard & mics",
    "Resonance & noises",
    "Output",
];

/// Groups on the Edit tab; Play shows them too when the window is wide (T-045 D5). The pedal
/// settings (T-010) are set up once, not played, and the default Play view has no room left.
const EDIT_GROUPS: [&str; 3] = ["Microtuning", "Resonance & noises", "Quality"];

/// The Play tab's controls: [`GROUPS`] without the ones on the Edit tab.
fn play_sections(
    cells: &[ParamCell],
) -> impl Iterator<Item = (&'static str, impl Iterator<Item = &ParamCell>)> {
    control_sections(cells, &GROUPS).filter(|(group, _)| !EDIT_GROUPS.contains(group))
}

/// The controls of `groups`, in that order, each group with its parameters in table order.
fn control_sections<'a>(
    cells: &'a [ParamCell],
    groups: &'static [&'static str],
) -> impl Iterator<Item = (&'static str, impl Iterator<Item = &'a ParamCell>)> {
    groups.iter().copied().filter_map(|group| {
        let mut controls = cells
            .iter()
            .filter(move |cell| cell.desc().group == group)
            .peekable();
        controls.peek()?;
        Some((group, controls))
    })
}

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
struct PianoGui<'host> {
    window: egui_baseview::baseview::Window,
    repaint: RepaintNotifier,
    params: Arc<SharedParams>,
    host: EditorHost<'host>,
    theme_detection: Option<JoinHandle<()>>,
    editor_notes: Arc<crate::notes::EditorNotes>,
}

impl<'host> PianoGui<'host> {
    fn open(
        parent: Window<'_, '_>,
        shared: &InstrumentShared<Piano>,
        host_size: [u32; 2],
        scale: f64,
        host: HostSharedHandle<'host>,
    ) -> Result<Self, PluginError> {
        let piano = &shared.instrument;
        let model = piano.model();
        let repaint = RepaintNotifier::new();
        let settings = EguiWindowSettings::new()
            .with_title(crate::PLUGIN_NAME)
            .with_size(window_size(host_size))
            .with_resizable(true)
            .with_parent(&parent)
            .with_fallback_scale_factor(scale)
            .with_repaint_notifier(repaint.clone())
            .with_repaint_poll_interval(FRAME_INTERVAL);
        let host = EditorHost::new(host);
        let (start_on_edit, start_zoom) = crate::testing::editor_start();
        let system_theme = Arc::new(AtomicU8::new(Theme::Light as u8));
        let mut app = EditorApp {
            host: Arc::clone(&host.handle),
            params: Arc::clone(piano.params()),
            view: Arc::clone(&shared.view),
            meters: Default::default(),
            theme: Arc::clone(&shared.theme),
            state_dirty: Arc::clone(&shared.state_dirty),
            system_theme: Arc::clone(&system_theme),
            tab: if start_on_edit { Tab::Edit } else { Tab::Play },
            details_open: false,
            presets_open: crate::testing::editor_presets_open(),
            wordmark: None,
            model_name: model.manifest().name.clone(),
            attribution: crate::model::attribution(model),
            tunings: tunings::TuningsPanel::scan(instruments_piano::tuning::tunings_directory()),
            presets_panel: presets::PresetsPanel::scan(model, &shared.import_feedback),
            pending_import: Arc::clone(&shared.pending_import),
            import_feedback: Arc::clone(&shared.import_feedback),
            grip: Grip::new(Arc::clone(&shared.grip_request)),
            dock: keyboard::Dock::new(
                keyboard::Player::new(Arc::clone(&shared.editor_notes), Arc::clone(&host.handle)),
                Arc::clone(&shared.selected_note),
            ),
            string_counts: instruments_piano::params::string_counts(model),
            selected_string: Arc::clone(&shared.selected_string),
            inspector: inspector::Inspector::default(),
        };
        app.dock
            .set_zoom(keyboard::Zoom::ALL[usize::from(start_zoom).min(2)]);
        // The host only sees a generic error; print the cause for its log (main thread, not
        // the audio thread, so writing to stderr is fine here).
        let window = EguiWindow::create(settings, app).map_err(|e| {
            eprintln!(
                "{}: could not open the editor window: {e:?}",
                crate::PLUGIN_NAME
            );
            PluginError::Message("Could not open the editor window")
        })?;
        let theme_repaint = repaint.clone();
        let theme_detection = thread::Builder::new()
            .name("piano-system-theme".into())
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
            params: Arc::clone(piano.params()),
            editor_notes: Arc::clone(&shared.editor_notes),
        })
    }
}

pub(crate) trait EditorWindow {
    fn request_repaint(&self);
    fn show(&self) -> Result<(), PluginError>;
    fn hide(&self) -> Result<(), PluginError>;
    fn resize(&self, host_size: [u32; 2]) -> Result<(), PluginError>;
}

impl EditorWindow for PianoGui<'_> {
    fn request_repaint(&self) {
        self.repaint.request_repaint();
    }

    fn show(&self) -> Result<(), PluginError> {
        self.window
            .show()
            .map_err(|_| PluginError::Message("Could not show the editor window"))
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.window
            .hide()
            .map_err(|_| PluginError::Message("Could not hide the editor window"))
    }

    fn resize(&self, host_size: [u32; 2]) -> Result<(), PluginError> {
        self.window.resize(window_size(host_size)).map_err(|error| {
            eprintln!(
                "{}: could not resize the editor: {error}",
                crate::PLUGIN_NAME
            );
            PluginError::Message("Could not resize the editor window")
        })
    }
}

impl Drop for PianoGui<'_> {
    fn drop(&mut self) {
        finish_gestures(&self.params, &self.host.handle);
        // Closing the editor lets go of its notes (T-046 D3).
        if self.editor_notes.release_all()
            && let Some(host) = self.host.handle.lock().unwrap().as_ref()
        {
            host.request_process();
        }
        // Keep plugin code loaded until the one-shot query returns (bounded by its deadline).
        if let Some(worker) = self.theme_detection.take() {
            let _ = worker.join();
        }
    }
}

/// Keeps the CLAP callback available only for the lifetime of the owning editor.
struct EditorHost<'host> {
    handle: Arc<Mutex<Option<HostSharedHandle<'static>>>>,
    lifetime: PhantomData<HostSharedHandle<'host>>,
}

impl<'host> EditorHost<'host> {
    fn new(host: HostSharedHandle<'host>) -> Self {
        // SAFETY: this private handle is accessed only while holding its mutex. Drop clears it
        // before the plugin can be destroyed, including if window creation fails.
        #[allow(unsafe_code)]
        let host = unsafe { host.with_arbitrary_lifetime() };
        Self {
            handle: Arc::new(Mutex::new(Some(host))),
            lifetime: PhantomData,
        }
    }
}

impl Drop for EditorHost<'_> {
    fn drop(&mut self) {
        self.handle.lock().unwrap().take();
    }
}

fn request_flush(handle: &Mutex<Option<HostSharedHandle<'static>>>) {
    if let Some(host) = handle.lock().unwrap().as_ref() {
        request_parameter_flush(host);
    }
}

fn finish_gestures(params: &SharedParams, host: &Mutex<Option<HostSharedHandle<'static>>>) {
    let mut changed = false;
    for param in params.store.cells() {
        changed |= param.set_gesture(false);
    }
    if changed {
        request_flush(host);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Play,
    Edit,
}

/// The egui application: draws the controls every frame from the shared parameter values.
struct EditorApp {
    host: Arc<Mutex<Option<HostSharedHandle<'static>>>>,
    params: Arc<SharedParams>,
    view: Arc<EngineView>,
    meters: [meter::Meter; 2],
    theme: Arc<AtomicU8>,
    state_dirty: Arc<AtomicBool>,
    system_theme: Arc<AtomicU8>,
    tab: Tab,
    details_open: bool,
    /// The Presets overlay (T-030 D3), opened from the header beside *Details*.
    presets_open: bool,
    model_name: String,
    wordmark: Option<Wordmark>,
    attribution: String,
    tunings: tunings::TuningsPanel,
    /// The Presets overlay's state (T-030).
    presets_panel: presets::PresetsPanel,
    pending_import: Arc<Mutex<Option<PendingImport>>>,
    import_feedback: Arc<Mutex<Option<ImportFeedback>>>,
    grip: Grip,
    /// Keyboard, note picker, Audition and the editor's notes (T-046).
    dock: keyboard::Dock,
    /// The Edit tab's inspector (T-047).
    string_counts: Option<[u8; instruments_piano::model_file::KEYS]>,
    selected_string: Arc<AtomicU8>,
    inspector: inspector::Inspector,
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

    fn show(
        &mut self,
        ui: &mut Ui,
        host: &Mutex<Option<HostSharedHandle<'static>>>,
        palette: Palette,
    ) {
        let window = ui.ctx().content_rect();
        let rect =
            egui::Rect::from_min_max(window.max - egui::vec2(Self::SIZE, Self::SIZE), window.max);
        let response = ui
            .interact(rect, ui.scope_id().with("resize_grip"), egui::Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeNwSe);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, "Resize the editor")
        });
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
                if let Some(host) = host.lock().unwrap().as_ref() {
                    host.request_callback();
                }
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

impl egui_baseview::App for EditorApp {
    fn build(
        &mut self,
        ctx: egui::Context,
        _frame: &mut egui_baseview::Frame,
    ) -> Result<(), egui_baseview::baseview::HandlerError> {
        // egui-baseview resizes its window when egui's zoom factor changes.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        Self::configure(&ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut egui_baseview::Frame) {
        self.draw(ui);
    }
}

impl EditorApp {
    fn configure(ctx: &egui::Context) {
        ctx.set_visuals_of(egui::Theme::Light, Palette::LIGHT.visuals());
        ctx.set_visuals_of(egui::Theme::Dark, Palette::DARK.visuals());
        ctx.all_styles_mut(|style| {
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
            style.spacing.item_spacing = egui::vec2(8.0, 4.0);
            style.spacing.slider_width = SLIDER_WIDTH;
        });
    }

    fn draw(&mut self, ui: &mut Ui) {
        let now = Instant::now();
        for (meter, peak) in self.meters.iter_mut().zip(self.view.take_peaks()) {
            meter.update(peak, now);
        }
        let keys = self.view.keys();
        // Losing the window's focus lets go of the editor's notes (T-046 D3).
        if !ui.input(|input| input.focused) {
            self.dock.player.release_all();
        }
        let pointer_over = ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|pos| input.viewport_rect().contains(pos))
        });
        ui.ctx().request_repaint_after(repaint_interval(
            self.meters.each_ref().map(meter::Meter::is_active),
            &keys,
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
            // The dock's height as drawn, so the first frame (before egui knows the panel's
            // size) already shows the whole keyboard.
            .min_size(keyboard::DOCK_HEIGHT)
            .frame(frame())
            .show(ui, |ui| {
                let narrow = WidthClass::of(ui.ctx().content_rect().width()) == WidthClass::Narrow;
                self.dock.show(ui, &keys, palette, self.tab, narrow);
            });
        let corner = ui.ctx().content_rect().max - egui::vec2(Grip::SIZE, Grip::SIZE);
        let grip = &mut self.grip;
        let host = &self.host;
        egui::Area::new(egui::Id::unique("resize_grip"))
            .fixed_pos(corner)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| grip.show(ui, host, palette));
        egui::CentralPanel::default().frame(frame()).show(ui, |ui| {
            if self.details_open {
                self.details(ui, palette);
            } else if self.presets_open {
                self.presets(ui, palette);
            } else {
                match self.tab {
                    Tab::Play => self.play(ui, palette),
                    Tab::Edit => self.edit(ui, palette),
                }
            }
        });
    }

    fn header(&mut self, ui: &mut Ui, palette: Palette, effective: Theme) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            Wordmark::show(&mut self.wordmark, ui, 26.0, palette.ink);
            ui.add_space(12.0);
            // Narrow windows leave the model's name to Details.
            if WidthClass::of(ui.ctx().content_rect().width()) != WidthClass::Narrow {
                ui.label(eyebrow(&format!("Piano · {}", self.model_name), palette));
                ui.add_space(12.0);
            }
            let old_tab = self.tab;
            let details_were_open = self.details_open;
            let presets_were_open = self.presets_open;
            for (tab, label) in [(Tab::Play, "Play"), (Tab::Edit, "Edit")] {
                let selected = self.tab == tab && !self.details_open && !self.presets_open;
                if pill(ui, label, selected, palette).clicked() {
                    self.tab = tab;
                    self.details_open = false;
                    self.presets_open = false;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme_toggle(ui, effective, palette).clicked()
                    && let Some(host) = self.host.lock().unwrap().as_ref()
                {
                    // Like the website: the first click leaves "System" for the opposite of
                    // what is shown.
                    let next = if effective == Theme::Dark {
                        Theme::Light
                    } else {
                        Theme::Dark
                    };
                    self.theme.store(next as u8, Ordering::Relaxed);
                    self.state_dirty.store(true, Ordering::Release);
                    host.request_callback();
                    ui.ctx().request_repaint();
                }
                if pill(ui, "Details", self.details_open, palette).clicked() {
                    self.details_open = !self.details_open;
                    self.presets_open = false;
                }
                if pill(ui, "Presets", self.presets_open, palette).clicked() {
                    self.presets_open = !self.presets_open;
                    self.details_open = false;
                }
            });
            if presets_were_open && !self.presets_open {
                // Closing the overlay voids its pending overwrite confirmation.
                self.presets_panel.close();
            }
            if old_tab != self.tab
                || details_were_open != self.details_open
                || presets_were_open != self.presets_open
            {
                finish_gestures(&self.params, &self.host);
                self.dock.player.release_all();
            }
        });
    }

    fn play(&mut self, ui: &mut Ui, palette: Palette) {
        let class = WidthClass::of(ui.ctx().content_rect().width());
        egui::ScrollArea::vertical().id_salt("play").show(ui, |ui| {
            let cells = self.params.store.cells();
            let mut sections = play_sections(cells).peekable();
            let host = &self.host;
            let meters = &mut self.meters;
            let params = &self.params;
            let tunings = &mut self.tunings;
            let state_dirty = &self.state_dirty;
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
                        for (group, controls) in sections {
                            Self::control_section(ui, group, controls, host, palette, &enabled);
                        }
                    });
                } else {
                    let column_width = (controls_width - 24.0) / 2.0;
                    ui.vertical(|ui| {
                        ui.set_width(column_width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if sections
                            .peek()
                            .is_some_and(|(group, _)| *group == GROUPS[0])
                            && let Some((group, controls)) = sections.next()
                        {
                            Self::control_section(ui, group, controls, host, palette, &enabled);
                        }
                        if class == WidthClass::Wide {
                            for (group, controls) in control_sections(cells, &EDIT_GROUPS) {
                                Self::control_section(ui, group, controls, host, palette, &|_| {
                                    true
                                });
                                // the Scala choosers belong to Microtuning
                                if group == EDIT_GROUPS[0] {
                                    tunings.show(ui, params, host, state_dirty, palette);
                                }
                            }
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(column_width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (group, controls) in sections {
                            Self::control_section(ui, group, controls, host, palette, &enabled);
                        }
                    });
                }
                if meters_beside {
                    ui.vertical(|ui| {
                        ui.set_width(METER_COLUMN);
                        ui.add_space(2.0);
                        meter_caption(ui, palette);
                        for (meter, channel) in meters.iter_mut().zip(["L", "R"]) {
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
    }

    /// The Edit tab: the inspector (T-047), then microtuning (T-049), which a wide window also
    /// shows on Play.
    fn edit(&mut self, ui: &mut Ui, palette: Palette) {
        let class = WidthClass::of(ui.ctx().content_rect().width());
        // The note list scrolls on its own: about as tall as the rows beside it, less in a low
        // window.
        let list_height = (ui.available_height() - 64.0).clamp(120.0, 300.0);
        egui::ScrollArea::vertical().id_salt("edit").show(ui, |ui| {
            let frame = inspector::Frame {
                string_counts: self.string_counts.as_ref(),
                selected_string: &self.selected_string,
                params: &self.params,
                host: &self.host,
                state_dirty: &self.state_dirty,
                palette,
                class,
                list_height,
            };
            if let Some(note) = self.inspector.show(ui, &frame, self.dock.selected()) {
                self.dock.choose(note);
            }
            ui.separator();
            let cells = self.params.store.cells();
            for (group, controls) in control_sections(cells, &EDIT_GROUPS) {
                Self::control_section(ui, group, controls, &self.host, palette, &|_| true);
                // the Scala choosers belong to Microtuning
                if group == EDIT_GROUPS[0] {
                    self.tunings
                        .show(ui, &self.params, &self.host, &self.state_dirty, palette);
                }
            }
        });
    }

    fn control_section<'a>(
        ui: &mut Ui,
        group: &'static str,
        controls: impl Iterator<Item = &'a ParamCell>,
        host: &Mutex<Option<HostSharedHandle<'static>>>,
        palette: Palette,
        enabled: &dyn Fn(&ParamCell) -> bool,
    ) {
        ui.push_id(group, |ui| {
            ui.add_space(2.0);
            ui.label(eyebrow(group, palette));
            for param in controls {
                ui.push_id(param.desc().id, |ui| {
                    ui.add_enabled_ui(enabled(param), |ui| Self::control(ui, param, host, palette));
                });
            }
        });
    }

    fn details(&self, ui: &mut Ui, palette: Palette) {
        egui::ScrollArea::vertical().id_salt("details").show(ui, |ui| {
            ui.label(eyebrow("Model", palette));
            ui.label(&self.attribution);
            ui.separator();
            for (credit, licence) in [
                (
                    "Wordmark letters: outlines of Liberation Serif (© 2010 Google Corporation, © 2012 Red Hat, Inc.)",
                    include_str!("../assets/fonts/OFL-LiberationSerif.txt"),
                ),
                (
                    "Wordmark clef: outline from Noto Music (© 2022 The Noto Project Authors)",
                    include_str!("../assets/fonts/OFL-NotoMusic.txt"),
                ),
            ] {
                ui.label(credit);
                egui::CollapsingHeader::new(RichText::new("SIL OFL 1.1").color(palette.secondary))
                    .id_salt(credit)
                    .show(ui, |ui| { ui.label(licence); });
                ui.add_space(6.0);
            }
        });
    }

    /// The Presets overlay (T-030 D3): factory and user presets, file import and export, with
    /// the applied import's inline feedback. The bottom dock stays visible.
    fn presets(&mut self, ui: &mut Ui, palette: Palette) {
        let class = WidthClass::of(ui.ctx().content_rect().width());
        self.presets_panel.show(
            ui,
            &presets::Frame {
                params: &self.params,
                host: &self.host,
                pending: &self.pending_import,
                feedback: &self.import_feedback,
                palette,
                class,
            },
        );
    }

    fn control(
        ui: &mut Ui,
        param: &ParamCell,
        host: &Mutex<Option<HostSharedHandle<'static>>>,
        palette: Palette,
    ) {
        let desc = param.desc();
        let original = param.value();
        let mut value = original;
        let dragging = ui
            .horizontal(|ui| {
                let label = ui
                    .allocate_ui_with_layout(
                        egui::vec2(106.0, 18.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(106.0);
                            ui.label(desc.name)
                        },
                    )
                    .inner;
                if !desc.labels.is_empty() {
                    let mut selected = original as usize;
                    egui::ComboBox::from_id_salt(desc.id)
                        .width(165.0)
                        .selected_text(desc.labels[selected])
                        .show_ui(ui, |ui| {
                            for (index, label) in desc.labels.iter().enumerate() {
                                ui.selectable_value(&mut selected, index, *label);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    value = selected as f32;
                    return false;
                }
                let range = desc.min..=desc.max;
                let rail = slider::show(
                    ui,
                    &mut value,
                    range.clone(),
                    desc.scale == Scale::Log,
                    palette,
                )
                .labelled_by(label.id);
                // The rail has drag sense. Check the pointer's double-click over this rail, leaving
                // the numeric field free for text entry.
                let reset = rail.contains_pointer()
                    && ui.input(|input| {
                        input
                            .pointer
                            .button_double_clicked(egui::PointerButton::Primary)
                    });
                let field = ui
                    .add_sized(
                        [VALUE_WIDTH, 18.0],
                        egui::DragValue::new(&mut value)
                            .range(range)
                            .speed((desc.max - desc.min) / ui.spacing().slider_width)
                            .fixed_decimals(desc.decimals)
                            .update_while_editing(false)
                            .custom_formatter(|value, _| {
                                let mut text = String::new();
                                desc.format(value, &mut text)
                                    .expect("formatting into a String");
                                text
                            })
                            .custom_parser(|text| desc.parse(text)),
                    )
                    .labelled_by(label.id);
                if reset {
                    value = desc.default;
                }
                rail.is_pointer_button_down_on() || field.dragged()
            })
            .inner;
        if value != original {
            param.set_from_gui(value);
        }
        let gesture_changed = param.set_gesture(dragging);
        if value != original || gesture_changed {
            request_flush(host);
        }
    }
}

/// A small uppercase label in the monospace face, spaced out, as the website's section labels.
fn eyebrow(text: &str, palette: Palette) -> RichText {
    RichText::new(text.to_uppercase())
        .monospace()
        .size(10.5)
        .extra_letter_spacing(1.2)
        .color(palette.secondary)
}

/// Width of the meter column in the wide layout.
const METER_COLUMN: f32 = 240.0;

/// The meters' caption: what they measure and their unit.
fn meter_caption(ui: &mut Ui, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(eyebrow("Output after Gain", palette));
        ui.label(
            RichText::new("dBFS")
                .monospace()
                .size(10.5)
                .color(palette.secondary),
        );
    });
}

/// The two meters side by side in the rest of the row.
fn show_meter_pair(ui: &mut Ui, meters: &mut [meter::Meter; 2], palette: Palette) {
    let meter_width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
    for (meter, channel) in meters.iter_mut().zip(["L", "R"]) {
        ui.allocate_ui_with_layout(
            egui::vec2(meter_width, 28.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| meter.show(ui, channel, palette),
        );
    }
}

/// A pill button; selected pills are solid ink with inverse text, like the website's primary button.
fn pill(ui: &mut Ui, label: &str, selected: bool, palette: Palette) -> egui::Response {
    let (fill, text, stroke) = if selected {
        (palette.ink, palette.surface, palette.ink)
    } else {
        (Color32::TRANSPARENT, palette.ink, palette.strong)
    };
    ui.add(
        egui::Button::new(RichText::new(label).color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, stroke))
            .corner_radius(PILL)
            .min_size(egui::vec2(52.0, 24.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The website's theme switch: a round button with a sun (light) or a moon (dark).
fn theme_toggle(ui: &mut Ui, shown: Theme, palette: Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            "Switch between light and dark theme",
        )
    });
    let response = response.on_hover_text("Switch between light and dark theme");
    let painter = ui.painter_at(rect.expand(2.0));
    let border = if response.hovered() || response.has_focus() {
        palette.ink
    } else {
        palette.strong
    };
    painter.circle_stroke(rect.center(), 12.5, egui::Stroke::new(1.0, border));
    // The icons are the website's 24-unit SVGs drawn at 15 points.
    let unit = 15.0 / 24.0;
    let at = |x: f32, y: f32| rect.center() + egui::vec2((x - 12.0) * unit, (y - 12.0) * unit);
    let stroke = egui::Stroke::new(1.25, palette.ink);
    if shown == Theme::Dark {
        // Moon: "M20 14.5 A8 8 0 0 1 9.5 4 A8 8 0 1 0 20 14.5 Z".
        let mut points = arc_points([12.64, 11.36], 8.0, [9.5, 4.0], [20.0, 14.5], true);
        points.extend(arc_points(
            [16.86, 7.14],
            8.0,
            [20.0, 14.5],
            [9.5, 4.0],
            false,
        ));
        let points = points.into_iter().map(|[x, y]| at(x, y)).collect();
        painter.add(egui::Shape::closed_line(points, stroke));
    } else {
        painter.circle_stroke(at(12.0, 12.0), 4.2 * unit, stroke);
        for (x0, y0, x1, y1) in [
            (12.0, 2.5, 12.0, 4.5),
            (12.0, 19.5, 12.0, 21.5),
            (2.5, 12.0, 4.5, 12.0),
            (19.5, 12.0, 21.5, 12.0),
            (5.3, 5.3, 6.7, 6.7),
            (17.3, 17.3, 18.7, 18.7),
            (5.3, 18.7, 6.7, 17.3),
            (17.3, 6.7, 18.7, 5.3),
        ] {
            painter.line_segment([at(x0, y0), at(x1, y1)], stroke);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Points on the circle around `centre` from `from` to `to`, the long way round if `long`.
fn arc_points(
    centre: [f32; 2],
    radius: f32,
    from: [f32; 2],
    to: [f32; 2],
    long: bool,
) -> Vec<[f32; 2]> {
    use std::f32::consts::TAU;
    let angle = |[x, y]: [f32; 2]| (y - centre[1]).atan2(x - centre[0]);
    let (a0, a1) = (angle(from), angle(to));
    let mut sweep = (a1 - a0).rem_euclid(TAU); // counter-clockwise in screen terms: +y down
    if (sweep > TAU / 2.0) != long {
        sweep -= TAU;
    }
    (0..=24)
        .map(|i| {
            let a = a0 + sweep * i as f32 / 24.0;
            [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
        })
        .collect()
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
        let gui = I::open_editor(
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

/// Hooks for the embedded editor and its audio-to-editor telemetry.
pub(crate) trait Editor: Instrument {
    const HAS_EDITOR: bool = false;

    fn new_for_plugin() -> Result<Self, PluginError> {
        Self::new()
            .map_err(std::io::Error::other)
            .map_err(Into::into)
    }

    fn connected(_shared: &InstrumentShared<Self>) {}

    fn initial_view(&self) -> crate::view::EngineView {
        crate::view::EngineView::default()
    }

    fn publish_keys(_view: &crate::view::EngineView, _engine: &Self::Engine) {}

    fn open_editor<'host>(
        _parent: Window<'_, '_>,
        _shared: &InstrumentShared<Self>,
        _host_size: [u32; 2],
        _scale: f64,
        _host: HostSharedHandle<'host>,
    ) -> Result<Box<dyn EditorWindow + 'host>, PluginError> {
        Err(PluginError::Message("Instrument has no editor"))
    }
}

impl Editor for Piano {
    const HAS_EDITOR: bool = true;

    fn new_for_plugin() -> Result<Self, PluginError> {
        let model = testing::active_model()?;
        Ok(Self::with_external(
            model,
            SharedParams::default(),
            testing::external_tuning,
        ))
    }

    fn connected(shared: &InstrumentShared<Self>) {
        testing::created_requests(&shared.instrument.params().recompute);
        testing::created_shared(
            &shared.instrument,
            &shared.pending_import,
            &shared.import_feedback,
        );
    }

    fn initial_view(&self) -> crate::view::EngineView {
        crate::view::EngineView::new(self.model())
    }

    fn publish_keys(view: &crate::view::EngineView, engine: &Self::Engine) {
        view.publish_keys(engine);
    }

    fn open_editor<'host>(
        parent: Window<'_, '_>,
        shared: &InstrumentShared<Self>,
        host_size: [u32; 2],
        scale: f64,
        host: HostSharedHandle<'host>,
    ) -> Result<Box<dyn EditorWindow + 'host>, PluginError> {
        Ok(Box::new(PianoGui::open(
            parent, shared, host_size, scale, host,
        )?))
    }
}
