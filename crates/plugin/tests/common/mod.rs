//! Shared helpers for the integration tests: a minimal in-process CLAP host.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use clack_extensions::log::{HostLog, HostLogImpl, LogSeverity};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags,
};
use clack_extensions::preset_discovery::{
    HostPresetLoad, HostPresetLoadImpl, preset_data::Location,
};
use clack_extensions::state::{HostState, HostStateImpl};
use clack_host::factory::plugin::PluginFactory;
use clack_host::prelude::*;
use instruments_piano::dsp::ExternalTuning;
use instruments_plugin::{PLUGIN_ID, PLUGIN_NAME, PianoEntry};

pub struct Host;
#[derive(Default)]
pub struct HostShared {
    pub restarts: AtomicU64,
    pub logs: Mutex<Vec<(LogSeverity, String)>>,
}

#[derive(Default)]
pub struct HostMainThread {
    pub latency_changes: Cell<usize>,
    pub loaded_keys: RefCell<Vec<Option<CString>>>,
    /// The location of every `preset-load` notification: the path of a file, `None` for a
    /// factory preset.
    pub loaded_files: RefCell<Vec<Option<String>>>,
    pub load_errors: Cell<usize>,
    pub value_rescans: Cell<usize>,
    pub state_dirty_marks: Cell<usize>,
    /// Whether the plugin's queued-import slot was lockable at the last value rescan (which
    /// happens while a snapshot is being applied): `None` before the first rescan.
    pub pending_unlocked: Cell<Option<bool>>,
}

impl HostLogImpl for HostShared {
    fn log(&self, severity: LogSeverity, message: &str) {
        self.logs.lock().unwrap().push((severity, message.into()));
    }
}

impl HostPresetLoadImpl for HostMainThread {
    fn loaded(&self, location: Location, key: Option<&CStr>) {
        self.loaded_keys.borrow_mut().push(key.map(CStr::to_owned));
        self.loaded_files.borrow_mut().push(match location {
            Location::Plugin => None,
            Location::File { path } => Some(path.to_string_lossy().into_owned()),
        });
    }

    fn on_error(
        &self,
        _location: Location,
        _key: Option<&CStr>,
        _code: i32,
        _message: Option<&CStr>,
    ) {
        self.load_errors.set(self.load_errors.get() + 1);
    }
}
pub struct HostAudio;

impl clack_extensions::latency::HostLatencyImpl for HostMainThread {
    fn changed(&self) {
        self.latency_changes.set(self.latency_changes.get() + 1);
    }
}
impl HostStateImpl for HostMainThread {
    fn mark_dirty(&self) {
        self.state_dirty_marks.set(self.state_dirty_marks.get() + 1);
    }
}

impl HostParamsImplShared for HostShared {
    fn request_flush(&self) {}
}

impl HostParamsImplMainThread for HostMainThread {
    fn rescan(&self, flags: ParamRescanFlags) {
        if flags.contains(ParamRescanFlags::VALUES) {
            self.value_rescans.set(self.value_rescans.get() + 1);
            self.pending_unlocked
                .set(Some(instruments_plugin::testing::pending_import_unlocked()));
        }
    }

    fn clear(&self, _: ClapId, _: ParamClearFlags) {}
}

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {
        self.restarts.fetch_add(1, Ordering::Relaxed);
    }
    fn request_process(&self) {}
    fn request_callback(&self) {}
}
impl MainThreadHandler<'_> for HostMainThread {}
impl AudioProcessorHandler<'_> for HostAudio {}
impl HostHandlers for Host {
    type Shared<'a> = HostShared;
    type MainThread<'a> = HostMainThread;
    type AudioProcessor<'a> = HostAudio;

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &HostShared) {
        builder
            .register::<HostLog>()
            .register::<HostPresetLoad>()
            .register::<HostParams>()
            .register::<clack_extensions::latency::HostLatency>()
            .register::<HostState>();
    }
}

pub fn load() -> (PluginEntry, PluginInstance<Host>) {
    load_at(0, PLUGIN_ID, PLUGIN_NAME)
}

/// Loads the plugin at `index` of the bundle, which must have this id and name.
pub fn load_at(index: u32, id: &str, name: &str) -> (PluginEntry, PluginInstance<Host>) {
    let info = HostInfo::new("instruments-test", "", "", "").unwrap();
    let entry = PluginEntry::load_from_clack::<PianoEntry>(c"").unwrap();
    let descriptor = entry
        .get_factory::<PluginFactory>()
        .unwrap()
        .plugin_descriptor(index)
        .unwrap();
    assert_eq!(descriptor.id().unwrap().to_str().unwrap(), id);
    assert_eq!(descriptor.name().unwrap().to_str().unwrap(), name);
    let features: Vec<_> = descriptor
        .features()
        .map(|f| f.to_str().unwrap().to_owned())
        .collect();
    assert!(features.iter().any(|f| f == "instrument"), "{features:?}");

    instruments_plugin::testing::skip_user_midi_map_for_next_instance();
    let instance = PluginInstance::<Host>::new(
        |_| HostShared::default(),
        |_| HostMainThread::default(),
        &entry,
        descriptor.id().unwrap(),
        &info,
    )
    .unwrap();
    (entry, instance)
}

/// The stand-in master: 12-TET at `a4` (f64 bits), `online` while connected, `filtered` = a
/// note it leaves unmapped (0 for none).
#[derive(Debug, Default)]
pub struct Master {
    pub online: AtomicBool,
    pub a4: AtomicU64,
    pub filtered: AtomicU8,
}

impl ExternalTuning for Master {
    fn note_frequencies(&self, out: &mut [f64; 128]) -> bool {
        if !self.has_master() {
            return false;
        }
        let a4 = f64::from_bits(self.a4.load(Ordering::Relaxed));
        for (note, hz) in out.iter_mut().enumerate() {
            *hz = a4 * ((note as f64 - 69.0) / 12.0).exp2();
        }
        true
    }

    fn should_filter_note(&self, note: u8) -> bool {
        self.has_master() && self.filtered.load(Ordering::Relaxed) == note
    }

    fn has_master(&self) -> bool {
        self.online.load(Ordering::Relaxed)
    }

    fn scale_name(&self) -> Option<String> {
        Some("Stand-in".into())
    }
}

/// Extract the payload of state saved by the shipped plugin.
pub fn piano_payload(bytes: &[u8]) -> &[u8] {
    use instruments_instrument::state::{self, State};
    let State::Wrapped("piano", payload) = state::unwrap(bytes).unwrap() else {
        panic!("expected a piano state envelope");
    };
    payload
}

/// Change only the transpose setting through the host's project state.
pub fn set_transpose(plugin: &mut PluginInstance<Host>, transpose: i8) {
    use clack_extensions::state::PluginState;
    use instruments_params::Snapshot;
    use instruments_piano::params::EDIT_LIMITS;
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let mut bytes = Vec::new();
    state.save(&handle, &mut bytes).unwrap();
    let mut snapshot = Snapshot::from_state(EDIT_LIMITS, piano_payload(&bytes), &[]).unwrap();
    snapshot.transpose = transpose;
    state
        .load(
            &handle,
            &mut snapshot.to_state(EDIT_LIMITS).unwrap().as_slice(),
        )
        .unwrap();
    bytes.clear();
    state.save(&handle, &mut bytes).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, piano_payload(&bytes), &[])
            .unwrap()
            .transpose,
        transpose
    );
}

pub fn install_physical() -> instruments_instrument::ModelEntry {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical/2026-12-10");
    let catalog =
        instruments_instrument::ModelCatalog::scan::<instruments_piano::Piano>(&[], &[path]);
    let physical = catalog
        .entries
        .iter()
        .find(|e| e.kind_label == "physical")
        .unwrap()
        .clone();
    let manager = instruments_plugin::testing::last_manager();
    manager.replace_catalog(catalog);
    manager.set_ab_slots(Some(manager.active_entry().key), Some(physical.key.clone()));
    physical
}
