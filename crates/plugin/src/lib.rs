//! The Instruments CLAP front end.

#![deny(unsafe_code)]
mod audio;
mod entry;
mod gui;
mod instruments;
mod midi;
mod notes;
mod params;
mod presets;
#[allow(unsafe_code)]
// Constant CLAP tail callback; avoids clack-extensions 0.2.0 audio_processor aliasing
mod tail;
pub mod texts;

use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use clack_extensions::audio_ports::*;
use clack_extensions::gui::PluginGui;
use clack_extensions::latency::{PluginLatency, PluginLatencyImpl};
use clack_extensions::note_ports::*;
use clack_extensions::params::*;
use clack_extensions::preset_discovery::prelude::{HostPresetLoad, Location, PluginPresetLoad};
use clack_extensions::render::{PluginRender, PluginRenderImpl, RenderMode};
use clack_extensions::state::{HostState, PluginState};
use clack_extensions::thread_pool::{PluginThreadPool, PluginThreadPoolImpl};
use clack_plugin::entry::DefaultPluginFactory;
use clack_plugin::prelude::*;
use instruments_dsp::parallel::{ExternalPoolHandle, MAX_THREADS};
use instruments_instrument::{Instrument, presets::ApplyReport};
use instruments_instrument::{ModelCatalog, ModelManager, swap::TelemetryMeters};
use instruments_params::{Snapshot, Theme};

use audio::InstrumentAudioProcessor;
use gui::Editor;
use gui::{EditorSize, PluginWindow};
pub use instruments::model;
pub use instruments::{InstrumentsEntry, PLUGIN_ID, PLUGIN_NAME, PianoEntry};
use instruments_gui::meter::OutputPeaks;
use instruments_instrument::editor_notes::EditorNotes;

fn plugin_id<I: Instrument>() -> String {
    format!("org.mathstruct.instruments.{}", I::INFO.id)
}

fn plugin_name<I: Instrument>() -> String {
    format!("Instruments {}", I::INFO.name)
}

/// The plugin type clack instantiates.
pub(crate) struct InstrumentPlugin<I>(std::marker::PhantomData<I>);

impl<I: Editor> Plugin for InstrumentPlugin<I> {
    type AudioProcessor<'a> = InstrumentAudioProcessor<'a, I>;
    type Shared<'a> = InstrumentShared<I>;
    type MainThread<'a> = InstrumentMainThread<'a, I>;

    fn declare_extensions(
        builder: &mut PluginExtensions<Self>,
        _shared: Option<&InstrumentShared<I>>,
    ) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginLatency>()
            .register::<tail::ConstantInfiniteTail>()
            .register::<PluginRender>()
            .register::<PluginThreadPool>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginPresetLoad>();
        if I::HAS_EDITOR {
            builder.register::<PluginGui>();
        }
    }
}

impl<I: Editor> PluginLatencyImpl for InstrumentMainThread<'_, I> {
    fn get(&self) -> u32 {
        if self.shared.active.load(Ordering::Acquire) {
            self.shared.reported_latency.load(Ordering::Relaxed)
        } else {
            0
        }
    }
}
impl<I: Editor> PluginRenderImpl for InstrumentMainThread<'_, I> {
    fn has_hard_realtime_requirement(&self) -> bool {
        false
    }
    fn set(&self, mode: RenderMode) -> Result<(), PluginError> {
        // The mode is committed (and the worker woken) whether or not the worker finishes the
        // build within the wait; reporting a timeout as an error would leave the host believing
        // the old mode while the plugin already follows the new one (review L1). A bounce waits
        // longer than a return to real time: its first blocks are in the file.
        let offline = mode == RenderMode::Offline;
        let wait = std::time::Duration::from_millis(if offline { 2_000 } else { 250 });
        self.shared.offline.store(offline, Ordering::Release);
        self.shared.instrument.set_offline(offline, wait);
        // Without its worker the engine cannot change the mode at all.
        if self.shared.instrument.worker_failed() {
            if offline {
                self.shared.offline.store(false, Ordering::Release);
                self.shared
                    .instrument
                    .set_offline(false, std::time::Duration::ZERO);
            }
            return Err(PluginError::Message(
                "The render mode cannot change before the plugin is activated again",
            ));
        }
        // A bounce starts on the chosen model, if it can be prepared in time.
        if offline {
            self.shared
                .model_manager
                .wait_pending(std::time::Duration::from_millis(250));
        }
        Ok(())
    }
}
impl<I: Editor> DefaultPluginFactory for InstrumentPlugin<I> {
    fn get_descriptor() -> PluginDescriptor {
        use clack_plugin::plugin::features::*;
        PluginDescriptor::new(&plugin_id::<I>(), &plugin_name::<I>())
            .with_vendor("Instruments")
            .with_url("https://github.com/MathStruct/Instruments")
            .with_version(instruments_instrument::version::version())
            .with_description(I::INFO.description)
            .with_features([INSTRUMENT, SYNTHESIZER, STEREO])
    }

    fn new_shared(_host: HostSharedHandle<'_>) -> Result<Self::Shared<'_>, PluginError> {
        let instrument = I::new_for_plugin()?;
        let shared = InstrumentShared::new(instrument);
        testing::created(&shared.editor_notes);
        midi::testing::created(&shared.midi);
        I::connected(&shared);
        Ok(shared)
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Self::Shared<'a>,
    ) -> Result<Self::MainThread<'a>, PluginError> {
        Ok(InstrumentMainThread {
            host,
            shared,
            gui: RefCell::new(None),
            gui_scale: Cell::new(1.0),
            gui_host_size: Cell::new(None),
            warned_notice: Cell::new(false),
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
    pub(crate) result: Result<ApplyReport, String>,
}

/// Data shared by all threads of one plugin instance.
pub(crate) struct InstrumentShared<I: Editor> {
    pools: [std::sync::OnceLock<Arc<ExternalPoolHandle>>; MAX_THREADS],
    active_pool: AtomicU8,
    midi: Arc<midi::MidiState>,
    model_manager: Arc<ModelManager<I>>,
    meters: Arc<TelemetryMeters>,
    active: AtomicBool,
    offline: AtomicBool,
    reported_latency: std::sync::atomic::AtomicU32,
    instrument: Arc<I>,
    editor_state: Arc<I::EditorState>,
    peaks: Arc<OutputPeaks>,
    transpose: Arc<AtomicI8>,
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
}

impl<I: Editor> InstrumentShared<I> {
    fn new(instrument: I) -> Self {
        let instrument = Arc::new(instrument);
        let editor_notes = Arc::new(EditorNotes::default());
        Self {
            pools: Default::default(),
            active_pool: 0.into(),
            midi: Arc::new(midi::MidiState::new(I::PARAMETERS, I::INFO.name)),
            editor_state: Arc::new(instrument.editor_state()),
            peaks: Arc::default(),
            model_manager: Arc::new(ModelManager::new(
                instrument.clone(),
                ModelCatalog::scan::<I>(&[], &[]),
            )),
            meters: Arc::default(),
            active: false.into(),
            offline: false.into(),
            reported_latency: 0.into(),
            instrument,
            transpose: Arc::default(),
            theme: Arc::new(AtomicU8::new(Theme::System as u8)),
            editor_size: Arc::default(),
            grip_request: Arc::default(),
            state_dirty: Arc::new(AtomicBool::new(false)),
            pending_import: Arc::default(),
            import_feedback: Arc::default(),
            editor_notes,
        }
    }
}

impl<I: Editor> PluginThreadPoolImpl for InstrumentShared<I> {
    fn exec(&self, task_index: u32) {
        let n = self.active_pool.load(Ordering::Acquire) as usize;
        if n > 0
            && let Some(pool) = self.pools[n - 1].get()
        {
            pool.exec(task_index as usize);
        }
    }
}
impl<I: Editor> PluginShared<'_> for InstrumentShared<I> {}

/// The main-thread side of one plugin instance.
pub(crate) struct InstrumentMainThread<'a, I: Editor> {
    host: HostMainThreadHandle<'a>,
    shared: &'a InstrumentShared<I>,
    gui: RefCell<Option<PluginWindow<'a, I>>>,
    /// Scale factor the host gave through `gui.set_scale` (1.0 until then).
    gui_scale: Cell<f64>,
    /// Exact size in host units for the current resize negotiation or open editor.
    gui_host_size: Cell<Option<[u32; 2]>>,
    warned_notice: Cell<bool>,
}

impl<'a, I: Editor> PluginMainThread<'a, InstrumentShared<I>> for InstrumentMainThread<'a, I> {
    /// Deliver editor notifications and repaint after host automation.
    fn on_main_thread(&self) {
        if self.shared.model_manager.take_latency_changed()
            && self.shared.active.load(Ordering::Acquire)
            && self.shared.model_manager.active_latency_samples()
                != self.shared.reported_latency.load(Ordering::Relaxed)
        {
            self.host.as_shared().request_restart();
        }
        self.handle_grip_request();
        if self.shared.midi.service() {
            self.host.as_shared().request_process();
        }
        // T-030 D4: the one authoritative import path. Every editor and CLAP preset load runs
        // `apply_snapshot` here, on the main thread, off the audio thread. The mutex guard is
        // dropped before `apply_snapshot`, so host callbacks during it can queue imports.
        let pending = self.shared.pending_import.lock().unwrap().take();
        if let Some(mut pending) = pending {
            // A factory preset changes settings, not the player's choice of model.
            if matches!(pending.origin, Some(PresetOrigin::Factory(_))) {
                pending.snapshot.model = None;
            }
            let result = self.apply_snapshot(&pending.snapshot, false);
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
        // The project changed again when the chosen model arrived.
        if self.shared.model_manager.take_switch_committed() {
            self.shared.state_dirty.store(true, Ordering::Release);
        }
        if self.shared.state_dirty.swap(false, Ordering::AcqRel)
            && let Some(state) = self.host.get_extension::<HostState>()
        {
            state.mark_dirty(&self.host);
        }
        self.warn_if_needed();
        if let Some(gui) = self.gui.borrow().as_ref() {
            gui.request_repaint();
        }
        if self.shared.instrument.store().needs_gui_flush() {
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

impl<I: Editor> PluginAudioPortsImpl for InstrumentMainThread<'_, I> {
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

impl<I: Editor> PluginNotePortsImpl for InstrumentMainThread<'_, I> {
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

/// Per-thread hooks for host integration tests.
#[doc(hidden)]
pub mod testing {
    pub use crate::gui::testing::*;
    pub use crate::midi::testing::{MidiControls, skip_user_midi_map_for_next_instance};
    use instruments_instrument::editor_notes::EditorNotes;
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    thread_local! {
        static MAX_TASKS: Cell<Option<usize>> = const { Cell::new(None) };
        static EDITOR: RefCell<Option<Arc<EditorNotes>>> = const { RefCell::new(None) };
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

    pub(crate) fn created(notes: &Arc<EditorNotes>) {
        EDITOR.with_borrow_mut(|editor| *editor = Some(Arc::clone(notes)));
    }

    /// The editor's note path of the plugin instance this thread created last.
    pub struct EditorKeys(Arc<EditorNotes>);

    impl EditorKeys {
        pub fn of_last_instance() -> Self {
            Self(
                EDITOR
                    .with_borrow(Clone::clone)
                    .expect("a plugin instance on this thread"),
            )
        }

        pub fn press(&self, key: u8, velocity: u8) {
            self.0.press(key, velocity);
        }

        pub fn release(&self, key: u8) {
            let _ = self.0.release(key);
        }
    }
}
