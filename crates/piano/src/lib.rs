//! **Instruments Piano** — the CLAP plugin of the physical-model piano (Spec 001).
//!
//! It plays `instruments_dsp::PianoEngine` (stage 1: the measured modal model of format v2) with
//! the committed `salamander-c5` model compiled in (T-009). CLAP is written directly with clack
//! (ADR-0001), the DSP core is framework-free (ADR-0002), the egui GUI is embedded in the host's
//! window (ADR-0006). Notes and velocity-curve edits are sample-accurate, the sustain pedal is
//! MIDI CC 64, and the parameter table drives automation, state and editor controls.

mod audio;
mod gui;
pub mod model;
mod notes;
mod params;
mod presets;
mod tuning;
mod view;

use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use clack_extensions::audio_ports::*;
use clack_extensions::gui::PluginGui;
use clack_extensions::note_ports::*;
use clack_extensions::params::*;
use clack_extensions::preset_discovery::prelude::{
    PluginPresetLoad, PresetDiscoveryFactoryWrapper,
};
use clack_extensions::state::{HostState, PluginState};
use clack_plugin::entry::prelude::*;
use clack_plugin::prelude::*;
use instruments_model_format::piano::PianoModelV8;
use instruments_params::Theme;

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
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginPresetLoad>()
            .register::<PluginGui>();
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
        let params = SharedParams::default();
        let editor_notes = Arc::new(EditorNotes::default());
        testing::created(&editor_notes);
        testing::created_requests(&params.recompute);
        // One MTS-ESP client per instance (T-049 D2); without libMTS it never has a master.
        params.recompute.set_external(testing::external_tuning());
        Ok(PianoShared {
            params: Arc::new(params),
            model,
            view: Arc::new(EngineView::new(model)),
            theme: Arc::new(AtomicU8::new(Theme::System as u8)),
            editor_size: Arc::default(),
            grip_request: Arc::default(),
            state_dirty: Arc::new(AtomicBool::new(false)),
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

/// Data shared by all threads of one plugin instance.
pub struct PianoShared {
    params: Arc<SharedParams>,
    view: Arc<EngineView>,
    theme: Arc<AtomicU8>,
    /// The editor's logical size, kept in the project (T-045).
    editor_size: Arc<EditorSize>,
    /// A size the editor's corner grip asks for, handled on the main thread.
    grip_request: Arc<EditorSize>,
    state_dirty: Arc<AtomicBool>,
    /// The keys the editor holds, read by the audio thread (T-046).
    editor_notes: Arc<EditorNotes>,
    /// The note selected in the editor (MIDI), for this instance's lifetime (T-046 D6).
    selected_string: Arc<AtomicU8>,
    selected_note: Arc<AtomicU8>,
    /// The built-in model, parsed once per process.
    model: &'static PianoModelV8,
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
    use std::sync::Arc;

    use instruments_dsp::piano::{ExternalTuning, NoteField, SettingsRequests};
    use instruments_tuning::MtsClient;

    use crate::notes::EditorNotes;
    /// The per-note fields' metadata (T-047), for preset round trips in tests.
    pub use crate::params::{NOTE_FIELDS, STRING_FIELDS};

    thread_local! {
        static USE_PHYSICAL:Cell<bool>=const {Cell::new(false)};
        static EDITOR_SCOPE:Cell<u8>=const {Cell::new(1)};
        static EXTERNAL: RefCell<Option<Arc<dyn ExternalTuning>>> = const { RefCell::new(None) };
        static EDITOR: RefCell<Option<Arc<EditorNotes>>> = const { RefCell::new(None) };
        static EDITOR_START: Cell<(bool, u8)> = const { Cell::new((false, 0)) };
        static REQUESTS: RefCell<Option<Arc<SettingsRequests>>> = const { RefCell::new(None) };
    }

    pub(crate) fn created_requests(requests: &Arc<SettingsRequests>) {
        REQUESTS.with_borrow_mut(|r| *r = Some(Arc::clone(requests)));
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
