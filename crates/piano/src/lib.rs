//! **Instruments Piano** — the CLAP plugin of the physical-model piano (Spec 001).
//!
//! It plays `instruments_dsp::PianoEngine` (stage 1: the measured modal model of format v2) with
//! the committed `salamander-c5` model compiled in (T-009). CLAP is written directly with clack
//! (ADR-0001), the DSP core is framework-free (ADR-0002), the egui GUI is embedded in the host's
//! window (ADR-0006). Notes and velocity-curve edits are sample-accurate, the sustain pedal is
//! MIDI CC 64, and the parameter table drives automation, state and editor controls.

#![deny(unsafe_code)]
mod audio;
mod gui;
pub mod model;
mod notes;
mod params;
mod presets;
use instruments_piano_core::tuning;
mod view;

use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use clack_extensions::audio_ports::*;
use clack_extensions::gui::PluginGui;
use clack_extensions::note_ports::*;
use clack_extensions::params::*;
use clack_extensions::preset_discovery::prelude::{
    HostPresetLoad, Location, PluginPresetLoad, PresetDiscoveryFactoryWrapper,
};
use clack_extensions::render::{PluginRender, PluginRenderImpl, RenderMode};
use clack_extensions::state::{HostState, PluginState};
use clack_extensions::thread_pool::{PluginThreadPool, PluginThreadPoolImpl};
use clack_plugin::entry::prelude::*;
use clack_plugin::prelude::*;
use instruments_dsp::piano::{ExternalPoolHandle, MAX_THREADS};
use instruments_model_format::piano::PianoModelV8;
use instruments_params::{Snapshot, Theme};

pub use audio::{PianoAudioProcessor, shape_velocity};
use gui::{EditorSize, PianoGui};
use notes::EditorNotes;
use params::SharedParams;
use view::EngineView;

/// The CLAP plugin id. Never change it: hosts store projects by it.
pub const PLUGIN_ID: &str = "io.github.danielboigk.instruments.piano";
/// The name shown in hosts.
pub const PLUGIN_NAME: &str = "Instruments Piano";

/// The plugin type clack instantiates.
pub struct PianoPlugin;

impl Plugin for PianoPlugin {
    type AudioProcessor<'a> = PianoAudioProcessor<'a>;
    type Shared<'a> = PianoShared;
    type MainThread<'a> = PianoMainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&PianoShared>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginRender>()
            .register::<PluginThreadPool>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginPresetLoad>()
            .register::<PluginGui>();
    }
}

impl PluginRenderImpl for PianoMainThread<'_> {
    fn has_hard_realtime_requirement(&self) -> bool {
        false
    }
    fn set(&self, mode: RenderMode) -> Result<(), PluginError> {
        // The mode is committed (and the worker woken) whether or not the worker finishes the
        // build within the wait; reporting a timeout as an error would leave the host believing
        // the old mode while the plugin already follows the new one (review L1).
        let _built = self.shared.params.recompute.set_offline_sync(
            mode == RenderMode::Offline,
            std::time::Duration::from_millis(250),
        );
        Ok(())
    }
}
impl DefaultPluginFactory for PianoPlugin {
    fn get_descriptor() -> PluginDescriptor {
        use clack_plugin::plugin::features::*;
        PluginDescriptor::new(PLUGIN_ID, PLUGIN_NAME)
            .with_vendor("Instruments")
            .with_url("https://github.com/DanielBoigk/Instruments")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Modal piano fitted to the Salamander Grand Piano (work in progress)")
            .with_features([INSTRUMENT, SYNTHESIZER, STEREO])
    }

    fn new_shared(_host: HostSharedHandle<'_>) -> Result<Self::Shared<'_>, PluginError> {
        let model = testing::active_model()?;
        let params = Arc::new(SharedParams::default());
        let editor_notes = Arc::new(EditorNotes::default());
        testing::created(&editor_notes);
        testing::created_requests(&params.recompute);
        // One MTS-ESP client per instance (T-049 D2); without libMTS it never has a master.
        params.recompute.set_external(testing::external_tuning());
        let pending_import = Arc::new(Mutex::new(None));
        let import_feedback = Arc::new(Mutex::new(None));
        testing::created_shared(&params, model, &pending_import, &import_feedback);
        Ok(PianoShared {
            pools: Default::default(),
            active_pool: 0.into(),
            params,
            model,
            view: Arc::new(EngineView::new(model)),
            theme: Arc::new(AtomicU8::new(Theme::System as u8)),
            editor_size: Arc::default(),
            grip_request: Arc::default(),
            state_dirty: Arc::new(AtomicBool::new(false)),
            pending_import,
            import_feedback,
            editor_notes,
            selected_string: Arc::new(AtomicU8::new(0)),
            selected_note: Arc::new(AtomicU8::new(gui::DEFAULT_SELECTED_NOTE)),
        })
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Self::Shared<'a>,
    ) -> Result<Self::MainThread<'a>, PluginError> {
        Ok(PianoMainThread {
            host,
            shared,
            gui: RefCell::new(None),
            gui_scale: Cell::new(1.0),
            gui_host_size: Cell::new(None),
            warned_missing_b: Cell::new(false),
        })
    }
}

/// A settings import the editor queued for the main thread (T-030 D4): the validated snapshot,
/// the label shown in the editor's feedback line and where it came from, for the host's
/// `preset-load` notification. The latest import wins.
pub(crate) struct PendingImport {
    pub(crate) snapshot: Snapshot,
    pub(crate) label: String,
    pub(crate) origin: Option<PresetOrigin>,
}

/// Where the editor loaded a preset from (T-030): a factory preset's CLAP load key or a file.
pub(crate) enum PresetOrigin {
    Factory(&'static CStr),
    File(PathBuf),
}

/// The outcome of the import the main thread applied last (T-030 D5), polled by the editor's
/// Presets view by `seq`. T-030 D2 = (b): no OS picker, all feedback inline.
pub(crate) struct ImportFeedback {
    pub(crate) seq: u64,
    pub(crate) label: String,
    pub(crate) result: Result<presets::ApplyReport, String>,
}

/// Data shared by all threads of one plugin instance.
pub struct PianoShared {
    pools: [std::sync::OnceLock<Arc<ExternalPoolHandle>>; MAX_THREADS],
    active_pool: AtomicU8,
    params: Arc<SharedParams>,
    view: Arc<EngineView>,
    theme: Arc<AtomicU8>,
    /// The editor's logical size, kept in the project (T-045).
    editor_size: Arc<EditorSize>,
    /// A size the editor's corner grip asks for, handled on the main thread.
    grip_request: Arc<EditorSize>,
    state_dirty: Arc<AtomicBool>,
    /// A validated snapshot waiting for `on_main_thread` (T-030 D4). The audio thread never
    /// touches it; the GUI thread writes it, the main thread drains it.
    pending_import: Arc<Mutex<Option<PendingImport>>>,
    /// The report of the import applied last, for the editor's inline feedback (T-030 D5).
    import_feedback: Arc<Mutex<Option<ImportFeedback>>>,
    /// The keys the editor holds, read by the audio thread (T-046).
    editor_notes: Arc<EditorNotes>,
    /// The note selected in the editor (MIDI), for this instance's lifetime (T-046 D6).
    selected_string: Arc<AtomicU8>,
    selected_note: Arc<AtomicU8>,
    /// The built-in model, parsed once per process.
    model: &'static PianoModelV8,
}

impl PluginThreadPoolImpl for PianoShared {
    fn exec(&self, task_index: u32) {
        let n = self.active_pool.load(Ordering::Acquire) as usize;
        if n > 0
            && let Some(pool) = self.pools[n - 1].get()
        {
            pool.exec(task_index as usize);
        }
    }
}
impl PluginShared<'_> for PianoShared {}

/// The main-thread side of one plugin instance.
pub struct PianoMainThread<'a> {
    host: HostMainThreadHandle<'a>,
    shared: &'a PianoShared,
    gui: RefCell<Option<PianoGui<'a>>>,
    /// Scale factor the host gave through `gui.set_scale` (1.0 until then).
    gui_scale: Cell<f64>,
    /// Exact size in host units for the current resize negotiation or open editor.
    gui_host_size: Cell<Option<[u32; 2]>>,
    warned_missing_b: Cell<bool>,
}

impl<'a> PluginMainThread<'a, PianoShared> for PianoMainThread<'a> {
    /// Deliver editor notifications and repaint after host automation.
    fn on_main_thread(&self) {
        self.handle_grip_request();
        // T-030 D4: the one authoritative import path. Every editor and CLAP preset load runs
        // `apply_snapshot` here, on the main thread, off the audio thread. The mutex guard is
        // dropped before `apply_snapshot`, so host callbacks during it can queue imports.
        let pending = self.shared.pending_import.lock().unwrap().take();
        if let Some(pending) = pending {
            let result = self.apply_snapshot(&pending.snapshot);
            if result.is_ok() {
                // Applied below, in this callback, through the shared `state_dirty` flag.
                self.shared.state_dirty.store(true, Ordering::Release);
                if let Some(host_preset_load) = self.host.get_extension::<HostPresetLoad>()
                    && let Some(origin) = &pending.origin
                {
                    match origin {
                        PresetOrigin::Factory(key) => {
                            host_preset_load.loaded(&self.host, Location::Plugin, Some(key));
                        }
                        PresetOrigin::File(path) => {
                            if let Some(path) = presets::cstring_path(path) {
                                host_preset_load.loaded(
                                    &self.host,
                                    Location::File { path: &path },
                                    None,
                                );
                            }
                        }
                    }
                }
            }
            let seq = IMPORT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
            *self.shared.import_feedback.lock().unwrap() = Some(ImportFeedback {
                seq,
                label: pending.label,
                result,
            });
            if let Some(gui) = self.gui.borrow().as_ref() {
                gui.request_repaint();
            }
        }
        if self.shared.state_dirty.swap(false, Ordering::AcqRel)
            && let Some(state) = self.host.get_extension::<HostState>()
        {
            state.mark_dirty(&self.host);
        }
        self.warn_if_stretch_unavailable();
        if let Some(gui) = self.gui.borrow().as_ref() {
            gui.request_repaint();
        }
        if self.shared.params.store.needs_gui_flush() {
            request_parameter_flush(self.host.as_shared());
        }
    }
}

/// Sequence number of the next `ImportFeedback` (T-030 D5): the editor shows the newest.
static IMPORT_SEQ: AtomicU64 = AtomicU64::new(0);

fn request_parameter_flush(host: &HostSharedHandle<'_>) {
    if let Some(params) = host.get_extension::<HostParams>() {
        params.request_flush(host);
    } else {
        host.request_process();
    }
}

impl PluginAudioPortsImpl for PianoMainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input { 0 } else { 1 }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if !is_input && index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(0),
                name: b"main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl PluginNotePortsImpl for PianoMainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input { 1 } else { 0 }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if is_input && index == 0 {
            writer.set(&NotePortInfo {
                id: ClapId::new(0),
                name: b"notes",
                preferred_dialect: Some(NoteDialect::Clap),
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
            });
        }
    }
}

/// CLAP entry point for the piano and its preset discovery provider.
pub struct PianoEntry {
    piano: SinglePluginEntry<PianoPlugin>,
    presets: PresetDiscoveryFactoryWrapper<presets::PianoPresetFactory>,
}

impl Entry for PianoEntry {
    fn new(bundle_path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        Ok(Self {
            piano: SinglePluginEntry::new(bundle_path)?,
            presets: PresetDiscoveryFactoryWrapper::new(presets::PianoPresetFactory::new()),
        })
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        self.piano.declare_factories(builder);
        builder.register_factory(&self.presets);
    }
}

clack_export_entry!(PianoEntry);

/// Test support for the integration tests. Every setting here is per thread: it reaches the
/// plugin instances (and editors) the calling thread creates afterwards, so tests running in
/// parallel threads (`cargo test`) do not see each other's settings.
#[doc(hidden)]
pub mod testing {
    use std::cell::{Cell, RefCell};
    use std::ffi::CStr;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use instruments_dsp::piano::{ExternalTuning, NoteField, SettingsRequests};
    use instruments_params::PresetMetadata;
    use instruments_tuning::MtsClient;

    use crate::notes::EditorNotes;
    /// The per-note fields' metadata (T-047), for preset round trips in tests.
    pub use crate::params::{NOTE_FIELDS, STRING_FIELDS};
    /// T-030: the file I/O and path helpers of the settings export/import, for spec tests.
    pub use crate::presets::{
        ApplyReport, default_export_path, normalize_preset_path, preset_slug, read_preset_file,
        resolve_user_path, write_preset_file,
    };

    thread_local! {
        static MAX_TASKS:Cell<Option<usize>>=const {Cell::new(None)};
        static USE_PHYSICAL:Cell<bool>=const {Cell::new(false)};
        static EDITOR_SCOPE:Cell<u8>=const {Cell::new(1)};
        static EXTERNAL: RefCell<Option<Arc<dyn ExternalTuning>>> = const { RefCell::new(None) };
        static EDITOR: RefCell<Option<Arc<EditorNotes>>> = const { RefCell::new(None) };
        static EDITOR_START: Cell<(bool, u8)> = const { Cell::new((false, 0)) };
        static REQUESTS: RefCell<Option<Arc<SettingsRequests>>> = const { RefCell::new(None) };
        static PARAMS: RefCell<Option<Arc<crate::params::SharedParams>>> = const { RefCell::new(None) };
        static MODEL: RefCell<Option<&'static super::PianoModelV8>> = const { RefCell::new(None) };
        static PENDING: RefCell<Option<Arc<Mutex<Option<super::PendingImport>>>>> = const { RefCell::new(None) };
        static FEEDBACK: RefCell<Option<Arc<Mutex<Option<super::ImportFeedback>>>>> = const { RefCell::new(None) };
        static PRESET_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
        static EDITOR_PRESETS: Cell<bool> = const { Cell::new(false) };
    }

    pub fn set_thread_pool_max_tasks(limit: Option<usize>) {
        MAX_TASKS.set(limit);
    }
    pub(crate) fn max_tasks() -> usize {
        MAX_TASKS
            .get()
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from))
            .clamp(1, super::MAX_THREADS)
    }

    pub(crate) fn created_requests(requests: &Arc<SettingsRequests>) {
        REQUESTS.with_borrow_mut(|r| *r = Some(Arc::clone(requests)));
    }

    /// Remembers the instance this thread created last, for T-030's export and import hooks.
    pub(crate) fn created_shared(
        params: &Arc<crate::params::SharedParams>,
        model: &'static super::PianoModelV8,
        pending: &Arc<Mutex<Option<super::PendingImport>>>,
        feedback: &Arc<Mutex<Option<super::ImportFeedback>>>,
    ) {
        PARAMS.with_borrow_mut(|p| *p = Some(Arc::clone(params)));
        MODEL.with_borrow_mut(|m| *m = Some(model));
        PENDING.with_borrow_mut(|p| *p = Some(Arc::clone(pending)));
        FEEDBACK.with_borrow_mut(|f| *f = Some(Arc::clone(feedback)));
    }

    /// Exports the settings of the plugin instance this thread created last (T-030 D1): all
    /// parameters, the model identity, the Scala tuning and the note and string edits.
    pub fn export_last_instance(path: &Path, metadata: &PresetMetadata) -> Result<(), String> {
        let params = PARAMS
            .with_borrow(Clone::clone)
            .expect("a plugin instance on this thread");
        let model = MODEL
            .with_borrow(Clone::clone)
            .expect("a plugin instance on this thread");
        let snapshot = crate::presets::export_snapshot(&params, model);
        crate::presets::write_preset_file(path, &snapshot, metadata)
    }

    /// Validates `path` completely and queues it for `on_main_thread` (T-030 D4): the state
    /// still changes only on the main thread. A refused file changes nothing.
    pub fn queue_import_last_instance(path: &Path) -> Result<(), String> {
        let (snapshot, metadata) = read_preset_file(path)?;
        let pending = super::PendingImport {
            snapshot,
            label: metadata.name,
            origin: Some(super::PresetOrigin::File(path.to_path_buf())),
        };
        let slot = PENDING
            .with_borrow(Clone::clone)
            .expect("a plugin instance on this thread");
        *slot.lock().unwrap() = Some(pending);
        Ok(())
    }

    /// Queues the factory preset `key` the way the editor's factory list does, so its
    /// `preset-load` notification can be observed.
    pub fn queue_factory_import_last_instance(key: &'static CStr) -> Result<(), String> {
        let (snapshot, metadata) = crate::presets::read_factory_preset(key)?;
        let pending = super::PendingImport {
            snapshot,
            label: metadata.name,
            origin: Some(super::PresetOrigin::Factory(key)),
        };
        let slot = PENDING
            .with_borrow(Clone::clone)
            .expect("a plugin instance on this thread");
        *slot.lock().unwrap() = Some(pending);
        Ok(())
    }

    /// Whether the queued-import slot of the instance this thread created last can be locked
    /// right now (it must never be held while a snapshot is being applied).
    pub fn pending_import_unlocked() -> bool {
        PENDING
            .with_borrow(Clone::clone)
            .is_none_or(|slot| slot.try_lock().is_ok())
    }

    /// Takes the report of the import applied last (T-030 D5), once.
    pub fn take_last_import_report() -> Option<Result<ApplyReport, String>> {
        let slot = FEEDBACK.with_borrow(Clone::clone)?;
        slot.lock().unwrap().take().map(|feedback| feedback.result)
    }

    /// Points this thread's user presets directory at a test directory (T-030 D3), or back at
    /// the user's own with `None`.
    pub fn use_preset_dir(dir: Option<PathBuf>) {
        PRESET_DIR.with_borrow_mut(|d| *d = dir);
    }

    pub(crate) fn preset_dir_override() -> Option<PathBuf> {
        PRESET_DIR.with_borrow(Clone::clone)
    }

    /// Editors this thread opens afterwards show the Presets view (T-030 D3), for captures.
    pub fn open_editor_presets(open: bool) {
        EDITOR_PRESETS.set(open);
    }

    pub(crate) fn editor_presets_open() -> bool {
        EDITOR_PRESETS.get()
    }

    /// Sets a per-note edit (T-047) of the plugin instance this thread created last, as the
    /// inspector does: `field` is a [`NoteField`].
    pub fn edit_note_of_last_instance(midi: u8, field: NoteField, value: f32) {
        let requests = REQUESTS
            .with_borrow(Clone::clone)
            .expect("a plugin instance on this thread");
        let mut edits = requests.note_edits();
        edits.set(midi, field, value);
        requests.set_note_edits(&edits);
    }

    pub fn edit_string_of_last_instance(
        midi: u8,
        string: u8,
        field: instruments_dsp::piano::StringField,
        value: f32,
    ) {
        let requests = REQUESTS
            .with_borrow(Clone::clone)
            .expect("a plugin instance on this thread");
        let mut edits = requests.string_edits();
        edits.set(midi, string, field, value);
        requests.set_string_edits(&edits);
    }
    pub fn use_physical_model(enabled: bool) {
        USE_PHYSICAL.set(enabled);
    }
    pub fn open_editor_scope(scope: u8) {
        EDITOR_SCOPE.set(scope);
    }
    pub(crate) fn editor_scope() -> u8 {
        EDITOR_SCOPE.get()
    }
    pub(crate) fn active_model() -> Result<&'static super::PianoModelV8, super::PluginError> {
        if !USE_PHYSICAL.get() {
            return super::model::model();
        }
        static MODEL: std::sync::OnceLock<Option<super::PianoModelV8>> = std::sync::OnceLock::new();
        MODEL
            .get_or_init(|| {
                super::PianoModelV8::load(
                    &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../models/piano/salamander-c5-physical/2026-12-10"),
                )
                .ok()
            })
            .as_ref()
            .ok_or(super::PluginError::Message(
                "Cannot load physical test model",
            ))
    }

    /// Replaces the MTS-ESP client of the instances this thread creates afterwards, so that
    /// tests can play a master.
    pub fn use_external_tuning(source: Arc<dyn ExternalTuning>) {
        EXTERNAL.with_borrow_mut(|external| *external = Some(source));
    }

    pub(crate) fn external_tuning() -> Arc<dyn ExternalTuning> {
        EXTERNAL
            .with_borrow(Clone::clone)
            .unwrap_or_else(|| Arc::new(MtsClient::new()))
    }

    /// Editors this thread opens afterwards start on the Edit tab (if `edit`) with the keyboard
    /// zoomed to `zoom` steps (0 = all keys, 1 = four octaves, 2 = two), for captures.
    pub fn open_editor_on(edit: bool, zoom: u8) {
        EDITOR_START.set((edit, zoom));
    }

    pub(crate) fn editor_start() -> (bool, u8) {
        EDITOR_START.get()
    }

    pub(crate) fn created(notes: &Arc<EditorNotes>) {
        EDITOR.with_borrow_mut(|editor| *editor = Some(Arc::clone(notes)));
    }

    /// The editor's note path of the plugin instance this thread created last: tests play keys
    /// as the editor does (T-046), without a window.
    pub struct EditorKeys(Arc<EditorNotes>);

    impl EditorKeys {
        pub fn of_last_instance() -> Self {
            Self(
                EDITOR
                    .with_borrow(Clone::clone)
                    .expect("a plugin instance on this thread"),
            )
        }

        /// Strikes MIDI `key` with a MIDI velocity.
        pub fn press(&self, key: u8, velocity: u8) {
            self.0.press(key, velocity);
        }

        pub fn release(&self, key: u8) {
            let _ = self.0.release(key);
        }
    }
}
