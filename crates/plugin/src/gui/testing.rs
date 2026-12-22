use crate::{ImportFeedback, PendingImport, PluginError, PresetOrigin, model};
use instruments_piano::{Piano, model_file::PianoModelV8};
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use instruments_instrument::ModelManager;
use instruments_params::PresetMetadata;
use instruments_piano::dsp::{ExternalTuning, NoteField, SettingsRequests};
use instruments_tuning::MtsClient;

/// The per-note fields' metadata (T-047), for preset round trips in tests.
pub use instruments_piano::params::{NOTE_FIELDS, STRING_FIELDS};
/// T-030: the file I/O and path helpers of the settings export/import, for spec tests.
pub use instruments_piano::presets::{
    ApplyReport, default_export_path, normalize_preset_path, preset_slug, read_preset_file,
    resolve_user_path, write_preset_file,
};

thread_local! {
    static USE_PHYSICAL:Cell<bool>=const {Cell::new(false)};
    static EDITOR_SCOPE:Cell<u8>=const {Cell::new(1)};
    static EXTERNAL: RefCell<Option<Arc<dyn ExternalTuning>>> = const { RefCell::new(None) };
    static EDITOR_START: Cell<(bool, u8)> = const { Cell::new((false, 0)) };
    static REQUESTS: RefCell<Option<Arc<SettingsRequests>>> = const { RefCell::new(None) };
    static MANAGER:RefCell<std::sync::Weak<ModelManager<Piano>>>=const{RefCell::new(std::sync::Weak::new())};
    static PENDING: RefCell<Option<Arc<Mutex<Option<PendingImport>>>>> = const { RefCell::new(None) };
    static FEEDBACK: RefCell<Option<Arc<Mutex<Option<ImportFeedback>>>>> = const { RefCell::new(None) };
    static PRESET_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static EDITOR_PRESETS: Cell<bool> = const { Cell::new(false) };
}

pub fn last_manager() -> Arc<ModelManager<Piano>> {
    MANAGER.with_borrow(|weak| weak.upgrade().expect("live instance on this thread"))
}
pub(crate) fn created_requests(requests: &Arc<SettingsRequests>) {
    REQUESTS.with_borrow_mut(|r| *r = Some(Arc::clone(requests)));
}

/// Remembers the instance this thread created last, for T-030's export and import hooks.
pub(crate) fn created_shared(
    manager: &Arc<ModelManager<Piano>>,
    pending: &Arc<Mutex<Option<PendingImport>>>,
    feedback: &Arc<Mutex<Option<ImportFeedback>>>,
) {
    MANAGER.with_borrow_mut(|m| *m = Arc::downgrade(manager));
    PENDING.with_borrow_mut(|p| *p = Some(Arc::clone(pending)));
    FEEDBACK.with_borrow_mut(|f| *f = Some(Arc::clone(feedback)));
}

/// Exports the settings of the plugin instance this thread created last (T-030 D1): all
/// parameters, the model identity, the Scala tuning and the note and string edits.
pub fn export_last_instance(path: &Path, metadata: &PresetMetadata) -> Result<(), String> {
    let snapshot = last_manager().snapshot();
    instruments_piano::presets::write_preset_file(path, &snapshot, metadata)
}

/// Validates `path` completely and queues it for `on_main_thread` (T-030 D4): the state
/// still changes only on the main thread. A refused file changes nothing.
pub fn queue_import_last_instance(path: &Path) -> Result<(), String> {
    let (snapshot, metadata) = read_preset_file(path)?;
    let pending = PendingImport {
        snapshot,
        label: metadata.name,
        origin: Some(PresetOrigin::File(path.to_path_buf())),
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
    let (snapshot, metadata) = instruments_piano::presets::read_factory_preset(key)?;
    let pending = PendingImport {
        snapshot,
        label: metadata.name,
        origin: Some(PresetOrigin::Factory(key)),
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

/// Waits until the coefficient worker of the instance this thread created last has built what
/// is requested now, so that the next block takes it, however busy the machine is.
pub fn settle_last_instance() {
    let requests = REQUESTS
        .with_borrow(Clone::clone)
        .expect("a plugin instance on this thread");
    assert!(
        requests.refresh_sync(std::time::Duration::from_secs(60)),
        "the coefficient worker did not finish"
    );
}

pub fn edit_string_of_last_instance(
    midi: u8,
    string: u8,
    field: instruments_piano::dsp::StringField,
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
pub(crate) fn active_model() -> Result<&'static PianoModelV8, PluginError> {
    if !USE_PHYSICAL.get() {
        return model::model();
    }
    static MODEL: std::sync::OnceLock<Option<PianoModelV8>> = std::sync::OnceLock::new();
    MODEL
        .get_or_init(|| {
            PianoModelV8::load(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../models/piano/salamander-c5-physical/2026-12-10"),
            )
            .ok()
        })
        .as_ref()
        .ok_or(PluginError::Message("Cannot load physical test model"))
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
