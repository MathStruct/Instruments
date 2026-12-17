//! T-030 (piano settings export/import from the GUI), written from the specification before the
//! implementation: file names and paths (D6), atomic writes (D6), atomic refusal of invalid
//! files (D5), full round trips on both models (D1), compatibility reports (D5) and the
//! main-thread hop with its host notifications (D4).
//!
//! Every test uses its own temporary directory and resets the thread-local hooks of
//! `instruments_plugin::testing` in `Drop` guards: `cargo test` runs these tests in parallel
//! threads of one process.

use instruments_piano::params::EDIT_LIMITS;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use clack_extensions::params::PluginParams;
use clack_extensions::preset_discovery::prelude::{Location, PluginPresetLoad};
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::event_types::NoteOnEvent;
use clack_host::prelude::*;
use instruments_params::{
    ModelId, NoteRecord, ParamTable, PresetMetadata, Snapshot, StringRecord, Theme, TuningFiles,
};
use instruments_piano::dsp::{NoteField, StringField};
use instruments_plugin::testing::{
    self, ApplyReport, default_export_path, export_last_instance, normalize_preset_path,
    preset_slug, queue_import_last_instance, read_preset_file, take_last_import_report,
    write_preset_file,
};

mod common;
use common::{Host, HostAudio, load};

const BLOCK: usize = 64;

/// Parameter ids (`params.rs`).
const GAIN: u32 = 1;
const SUSTAIN: u32 = 2;
const A4: u32 = 3;
const TUNING: u32 = 5;
const SYMPATHETIC: u32 = 17;
const RELEASE_NOISE: u32 = 18;
const PARAM_COUNT: u32 = 33;
/// `Tuning = Scala`.
const TUNING_SCALA: f32 = 2.0;

/// Per-note field ids (`NOTE_FIELDS`).
const NOTE_TUNE: u16 = 1;
const NOTE_LEVEL: u16 = 2;
const NOTE_BRIGHTNESS: u16 = 3;

/// Per-string field ids (`STRING_FIELDS`).
const STRING_DETUNE: u16 = 1;
const STRING_SUSTAIN: u16 = 2;
const STRING_INHARMONICITY: u16 = 4;

const EQUAL: &str = "! 12tet.scl\n12-TET\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n";
/// A4 = 432 Hz; the black keys unmapped.
const WHITE_432: &str = "12\n0\n127\n60\n69\n432.0\n12\n0\nx\n2\nx\n4\n5\nx\n7\nx\n9\nx\n11\n";

// ---------------------------------------------------------------------------------------------
// Guards and helpers
// ---------------------------------------------------------------------------------------------

/// A unique, empty directory per test, removed on drop (also on panic).
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "instruments-t030-{}-{tag}-{n}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The names in the directory, sorted: shows leftover temporary files.
    fn entries(&self) -> Vec<String> {
        entries(&self.0)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Loads the physical model for this thread and always resets it.
struct PhysicalGuard;

impl PhysicalGuard {
    fn new() -> Self {
        testing::use_physical_model(true);
        Self
    }
}

impl Drop for PhysicalGuard {
    fn drop(&mut self) {
        testing::use_physical_model(false);
    }
}

/// Points this thread's user presets directory at a test directory and always resets it.
struct PresetDirGuard;

impl PresetDirGuard {
    fn new(dir: &Path) -> Self {
        testing::use_preset_dir(Some(dir.to_path_buf()));
        Self
    }
}

impl Drop for PresetDirGuard {
    fn drop(&mut self) {
        testing::use_preset_dir(None);
        testing::open_editor_presets(false);
    }
}

fn metadata(name: &str) -> PresetMetadata {
    PresetMetadata {
        name: name.into(),
        creator: "Spec".into(),
        description: "T-030 test preset".into(),
    }
}

fn scala() -> TuningFiles {
    TuningFiles {
        scl_name: "12tet.scl".into(),
        scl: EQUAL.into(),
        kbm_name: "white-432.kbm".into(),
        kbm: WHITE_432.into(),
    }
}

fn note(midi: u8, field: u16, value: f32) -> NoteRecord {
    NoteRecord { midi, field, value }
}

fn string(midi: u8, string: u8, field: u16, value: f32) -> StringRecord {
    StringRecord {
        midi,
        string,
        field,
        value,
    }
}

/// `.inpiano` text of `snapshot`, as the CLAP preset path reads it.
fn preset_text(snapshot: &Snapshot, meta: &PresetMetadata) -> String {
    snapshot
        .to_preset(
            instruments_piano::PRESET_FORMAT,
            EDIT_LIMITS,
            meta,
            ParamTable::new(&[]),
            testing::NOTE_FIELDS,
            testing::STRING_FIELDS,
        )
        .unwrap()
}

fn write_text(path: &Path, snapshot: &Snapshot) {
    std::fs::write(path, preset_text(snapshot, &metadata("Fixture"))).unwrap();
}

fn save_state(plugin: &mut PluginInstance<Host>) -> Vec<u8> {
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let mut bytes = Vec::new();
    state.save(&handle, &mut bytes).unwrap();
    bytes
}

fn load_state(plugin: &mut PluginInstance<Host>, bytes: &[u8]) {
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut &bytes[..]).unwrap();
}

/// The saved state without the project-only `EDIT` section (theme, editor size; D1).
fn comparable(bytes: &[u8]) -> Snapshot {
    let mut snapshot =
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(bytes), &[]).unwrap();
    snapshot.theme = Theme::System;
    snapshot.editor_size = None;
    snapshot
}

fn param_values(plugin: &mut PluginInstance<Host>) -> Vec<Option<f64>> {
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    (1..=PARAM_COUNT)
        .map(|id| params.get_value(&handle, ClapId::new(id)))
        .collect()
}

fn param(plugin: &mut PluginInstance<Host>, id: u32) -> Option<f64> {
    param_values(plugin)[id as usize - 1]
}

fn value_rescans(plugin: &mut PluginInstance<Host>) -> usize {
    let mut count = 0;
    plugin.access_handler(|host| count = host.value_rescans.get());
    count
}

/// How often the plugin has marked the host state dirty (T-030 D4).
fn state_dirty_marks(plugin: &mut PluginInstance<Host>) -> usize {
    let mut count = 0;
    plugin.access_handler(|host| count = host.state_dirty_marks.get());
    count
}

/// Imports `path` into the last instance on this thread the way the editor does: queue it,
/// then let the host call `on_main_thread`, then take the report.
fn import(plugin: &mut PluginInstance<Host>, path: &Path) -> Result<ApplyReport, String> {
    queue_import_last_instance(path)?;
    plugin.call_on_main_thread_callback();
    take_last_import_report().expect("on_main_thread applied the queued import")
}

/// Loads `path` through the host's CLAP `preset-load` entry point; whether it loaded.
fn load_file_preset(plugin: &mut PluginInstance<Host>, path: &Path) -> bool {
    let clap_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    let handle = plugin.plugin_handle();
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    presets
        .load_from_location(&handle, Location::File { path: &clap_path }, None)
        .is_ok()
}

fn assert_latin1(warnings: &[String]) {
    for warning in warnings {
        assert!(
            warning.chars().all(|c| c as u32 <= 0xFF),
            "the editor font covers Latin-1 only: {warning:?}"
        );
    }
}

/// A non-empty stem made of `[a-z0-9-]`, without a leading or trailing dash.
fn assert_safe_stem(name: &str, slug: &str) {
    assert!(!slug.is_empty(), "{name:?} -> empty slug");
    assert!(
        slug.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
        "{name:?} -> {slug:?}"
    );
    assert!(
        !slug.starts_with('-') && !slug.ends_with('-'),
        "{name:?} -> {slug:?}"
    );
    assert!(!slug.contains('/') && !slug.contains('\\') && !slug.contains(".."));
}

fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    events: &EventBuffer,
    blocks: usize,
) -> Vec<f32> {
    let mut left = Vec::new();
    for b in 0..blocks {
        let empty = EventBuffer::new();
        let events = if b == 0 { events } else { &empty };
        let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
        let mut output_events = EventBuffer::with_capacity(16);
        let mut ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        processor
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &events.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        left.extend_from_slice(&out[0]);
    }
    left
}

fn strike(key: u16) -> EventBuffer {
    let mut events = EventBuffer::new();
    events.push(&NoteOnEvent::new(
        0,
        Pckn::new(0u16, 0u16, key, Match::All),
        0.8,
    ));
    events
}

/// Activates `plugin`, strikes `key` at 0.8 and renders 0.2 s of its left channel.
fn render(plugin: &mut PluginInstance<Host>, key: u16) -> Vec<f32> {
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &EventBuffer::new(), 1);
    // the worker publishes a new coefficient set within a few milliseconds
    std::thread::sleep(Duration::from_millis(30));
    run(&mut processor, &EventBuffer::new(), 1);
    let out = run(&mut processor, &strike(key), 150);
    plugin.deactivate(processor.stop_processing());
    out
}

/// The non-default parameters and Scala tuning of the round trip.
fn configured_params() -> Vec<(u32, f32)> {
    vec![
        (GAIN, -3.5),
        (SUSTAIN, 1.8),
        (A4, 415.0),
        (TUNING, TUNING_SCALA),
        (SYMPATHETIC, 150.0),
        (RELEASE_NOISE, 50.0),
    ]
}

/// Configures the last instance on this thread (which must be `plugin`): parameters and Scala
/// through state, note and string edits through the inspector's path.
fn configure(plugin: &mut PluginInstance<Host>, physical: bool) {
    let state = Snapshot {
        params: configured_params(),
        tuning: Some(scala()),
        ..Snapshot::default()
    }
    .to_state(EDIT_LIMITS)
    .unwrap();
    load_state(plugin, &state);
    testing::edit_note_of_last_instance(60, NoteField::Tune, 25.0);
    testing::edit_note_of_last_instance(60, NoteField::Level, -4.0);
    testing::edit_note_of_last_instance(64, NoteField::Brightness, 2.0);
    if physical {
        testing::edit_string_of_last_instance(60, 0, StringField::Detune, 8.0);
        testing::edit_string_of_last_instance(60, 1, StringField::Sustain, 1.4);
        testing::edit_string_of_last_instance(29, 1, StringField::Inharmonicity, 1.5);
    }
}

fn configured_notes() -> Vec<NoteRecord> {
    vec![
        note(60, NOTE_TUNE, 25.0),
        note(60, NOTE_LEVEL, -4.0),
        note(64, NOTE_BRIGHTNESS, 2.0),
    ]
}

fn configured_strings() -> Vec<StringRecord> {
    vec![
        string(29, 1, STRING_INHARMONICITY, 1.5),
        string(60, 0, STRING_DETUNE, 8.0),
        string(60, 1, STRING_SUSTAIN, 1.4),
    ]
}

// ---------------------------------------------------------------------------------------------
// D6: file names and paths
// ---------------------------------------------------------------------------------------------

#[test]
fn preset_slug_lowercases_and_joins_words_with_dashes() {
    assert_eq!(preset_slug("My Grand Piano"), "my-grand-piano");
    assert_eq!(preset_slug("Baroque Pitch 415"), "baroque-pitch-415");
    assert_eq!(preset_slug("soft"), "soft");
    assert_eq!(preset_slug("--soft--"), "soft");
    assert_eq!(preset_slug("  Long   Sustain  "), "long-sustain");
}

#[test]
fn preset_slug_of_punctuation_and_unicode_is_a_safe_ascii_stem() {
    for name in [
        "Bright! (v2)",
        "Hall; \"Concert\" * Mix?",
        "Café Ünïcode Flügel",
        "Klavier — mit Dämpfer",
        "a\tb\nc\r",
        "C:\\Users\\Name",
        "name.with.dots",
        "trailing.",
        ".hidden",
    ] {
        assert_safe_stem(name, &preset_slug(name));
    }
    let slug = preset_slug("Bright! (v2)");
    assert!(slug.contains("bright") && slug.contains("v2"), "{slug}");
}

#[test]
fn preset_slug_falls_back_to_preset_when_nothing_is_left() {
    for name in [
        "",
        " ",
        "   \t\n",
        "---",
        "!!!",
        "日本語",
        "..",
        ".",
        "/",
        "\\",
    ] {
        assert_eq!(preset_slug(name), "preset", "{name:?}");
    }
}

#[test]
fn preset_slug_strips_path_separators_and_traversal() {
    for name in [
        "../../etc/passwd",
        "a/b\\c",
        "..\\..\\windows\\system32",
        "/absolute/path",
        "./here",
        "a/../b",
    ] {
        let slug = preset_slug(name);
        assert_safe_stem(name, &slug);
        assert_eq!(
            Path::new(&slug).components().count(),
            1,
            "{name:?} -> {slug}"
        );
    }
}

#[test]
fn default_export_path_is_the_slug_inside_the_presets_directory() {
    let dir = Path::new("/home/user/.local/share/Instruments/Piano/Presets");
    assert_eq!(
        default_export_path(dir, "My Grand Piano"),
        dir.join("my-grand-piano.inpiano")
    );
    assert_eq!(default_export_path(dir, ""), dir.join("preset.inpiano"));
    for name in ["../../etc/passwd", "a/b\\c", "/absolute"] {
        let path = default_export_path(dir, name);
        assert_eq!(path.parent(), Some(dir), "{name:?} escapes: {path:?}");
        assert_eq!(path.extension().unwrap(), "inpiano");
    }
}

#[test]
fn normalize_preset_path_adds_the_extension_only_when_absent() {
    assert_eq!(
        normalize_preset_path(Path::new("/tmp/presets/bright")),
        PathBuf::from("/tmp/presets/bright.inpiano")
    );
    assert_eq!(
        normalize_preset_path(Path::new("/tmp/presets/bright.inpiano")),
        PathBuf::from("/tmp/presets/bright.inpiano")
    );
    assert_eq!(
        normalize_preset_path(Path::new("relative")),
        PathBuf::from("relative.inpiano")
    );
    // an extension the user typed is kept
    assert_eq!(
        normalize_preset_path(Path::new("/tmp/presets/bright.toml")),
        PathBuf::from("/tmp/presets/bright.toml")
    );
    // idempotent
    let once = normalize_preset_path(Path::new("/tmp/x"));
    assert_eq!(normalize_preset_path(&once), once);
}

// ---------------------------------------------------------------------------------------------
// D6: atomic writes
// ---------------------------------------------------------------------------------------------

#[test]
fn write_preset_file_creates_parents_and_leaves_only_the_file() {
    let dir = TempDir::new("write-parents");
    let path = dir
        .path()
        .join("user")
        .join("Presets")
        .join("bright.inpiano");
    let snapshot = Snapshot {
        params: vec![(A4, 432.0)],
        notes: vec![note(60, NOTE_LEVEL, 3.0)],
        ..Snapshot::default()
    };
    let meta = metadata("Bright");
    write_preset_file(&path, &snapshot, &meta).unwrap();

    assert_eq!(entries(path.parent().unwrap()), ["bright.inpiano"]);
    let text = std::fs::read_to_string(&path).expect("valid UTF-8");
    assert!(
        text.contains("format = \"instruments-piano-preset\""),
        "{text}"
    );
    assert!(text.contains("format_version = 1"), "{text}");
    let (read, read_meta) = Snapshot::from_preset(
        instruments_piano::PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        testing::NOTE_FIELDS,
        testing::STRING_FIELDS,
    )
    .unwrap();
    assert_eq!(read_meta, meta);
    assert_eq!(read.params, snapshot.params);
    assert_eq!(read.notes, snapshot.notes);
    let (again, again_meta) = read_preset_file(&path).unwrap();
    assert_eq!((again, again_meta), (read, meta));
}

#[test]
fn write_preset_file_keeps_awkward_metadata_exactly() {
    let dir = TempDir::new("write-metadata");
    let path = dir.join("awkward.inpiano");
    let meta = PresetMetadata {
        name: "Flügel \"Hall\" = [x]".into(),
        creator: "O'Brien # not a comment".into(),
        description: "line one\nline two\ttabbed \\ backslash".into(),
    };
    write_preset_file(&path, &Snapshot::default(), &meta).unwrap();
    assert_eq!(read_preset_file(&path).unwrap().1, meta);
}

#[test]
fn write_preset_file_to_a_directory_fails_and_leaves_no_temporary_file() {
    let dir = TempDir::new("write-dir");
    let target = dir.join("folder.inpiano");
    std::fs::create_dir(&target).unwrap();
    let result = write_preset_file(&target, &Snapshot::default(), &metadata("x"));
    assert!(result.is_err());
    assert!(target.is_dir());
    assert_eq!(dir.entries(), ["folder.inpiano"]);
    assert_eq!(entries(&target), Vec::<String>::new());
}

#[test]
fn write_preset_file_overwrites_cleanly() {
    let dir = TempDir::new("write-overwrite");
    let path = dir.join("p.inpiano");
    let first = Snapshot {
        params: vec![(A4, 415.0)],
        notes: vec![note(60, NOTE_TUNE, 10.0)],
        ..Snapshot::default()
    };
    let second = Snapshot {
        params: vec![(A4, 442.0)],
        ..Snapshot::default()
    };
    write_preset_file(&path, &first, &metadata("First")).unwrap();
    write_preset_file(&path, &second, &metadata("Second")).unwrap();
    assert_eq!(dir.entries(), ["p.inpiano"]);
    let (read, meta) = read_preset_file(&path).unwrap();
    assert_eq!(meta.name, "Second");
    assert_eq!(read.params, second.params);
    assert_eq!(read.notes, [], "nothing of the first file is left");
}

/// A snapshot that cannot be encoded within 64 KiB fails before the file is touched.
#[test]
fn a_failed_write_leaves_the_existing_file_untouched() {
    let dir = TempDir::new("write-fail");
    let path = dir.join("keep.inpiano");
    write_preset_file(&path, &Snapshot::default(), &metadata("Keep")).unwrap();
    let before = std::fs::read(&path).unwrap();
    let huge = Snapshot {
        params: (1000..7000).map(|id| (id, 1.0)).collect(),
        ..Snapshot::default()
    };
    assert!(write_preset_file(&path, &huge, &metadata("Huge")).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(dir.entries(), ["keep.inpiano"]);
}

#[test]
fn factory_preset_files_read_back() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../piano/presets/baroque-pitch.inpiano");
    let (snapshot, meta) = read_preset_file(&path).unwrap();
    assert_eq!(meta.name, "Baroque pitch");
    assert!(
        snapshot.params.contains(&(A4, 415.0)),
        "{:?}",
        snapshot.params
    );
}

// ---------------------------------------------------------------------------------------------
// D5: atomic refusal
// ---------------------------------------------------------------------------------------------

/// A valid preset with many records of unknown fields, from a valid base text.
fn with_records(base: &str, strings: bool) -> String {
    let mut text = base.to_owned();
    for midi in 21..=108u8 {
        if strings {
            for s in 1..=3 {
                writeln!(text, "\n[strings.\"{midi}\".\"{s}\"]").unwrap();
                for field in 1..=17 {
                    writeln!(text, "\"{field}\" = 1").unwrap();
                }
            }
        } else {
            writeln!(text, "\n[notes.\"{midi}\"]").unwrap();
            for field in 1..=17 {
                writeln!(text, "\"{field}\" = 0").unwrap();
            }
        }
    }
    assert!(
        text.len() <= Snapshot::MAX_PRESET_BYTES,
        "the record limit, not the size limit, must refuse it ({} bytes)",
        text.len()
    );
    text
}

/// Every file D5 refuses, named.
fn invalid_files(dir: &TempDir) -> Vec<(&'static str, PathBuf)> {
    let valid = preset_text(
        &Snapshot {
            params: vec![(A4, 430.0)],
            ..Snapshot::default()
        },
        &metadata("Valid"),
    );
    assert!(valid.contains("format_version = 1"));
    let mut files: Vec<(&'static str, PathBuf)> = Vec::new();
    let mut add = |name: &'static str, bytes: Vec<u8>| {
        let path = dir.join(&format!("{name}.inpiano"));
        std::fs::write(&path, bytes).unwrap();
        files.push((name, path));
    };

    let mut padded = valid.clone();
    padded.push('#');
    while padded.len() <= Snapshot::MAX_PRESET_BYTES {
        padded.push('x');
    }
    add("too-large", padded.into_bytes());

    let mut not_utf8 = valid.clone().into_bytes();
    not_utf8.extend_from_slice(b"# \xff\xfe\n");
    add("invalid-utf8", not_utf8);

    add("empty", Vec::new());
    add(
        "malformed-toml",
        b"format = \"instruments-piano-preset\"\nformat_version = 1\n[preset\nname = \"x\"\n"
            .to_vec(),
    );
    add(
        "no-preset-table",
        b"format = \"instruments-piano-preset\"\nformat_version = 1\n".to_vec(),
    );
    add(
        "wrong-format",
        valid
            .replace("instruments-piano-preset", "instruments-organ-preset")
            .into_bytes(),
    );
    add(
        "version-2",
        valid
            .replace("format_version = 1", "format_version = 2")
            .into_bytes(),
    );
    add(
        "version-0",
        valid
            .replace("format_version = 1", "format_version = 0")
            .into_bytes(),
    );

    let tuning = |tuning: TuningFiles| {
        preset_text(
            &Snapshot {
                params: vec![(TUNING, TUNING_SCALA)],
                tuning: Some(tuning),
                ..Snapshot::default()
            },
            &metadata("Tuning"),
        )
        .into_bytes()
    };
    add(
        "tuning-too-large",
        tuning(TuningFiles {
            scl: format!(
                "{EQUAL}{}",
                "!\n".repeat(TuningFiles::MAX_FILE_BYTES / 2 + 1)
            ),
            ..scala()
        }),
    );
    add(
        "bad-scl",
        tuning(TuningFiles {
            scl: "x\n3\n100.\n".into(),
            ..scala()
        }),
    );
    add(
        "bad-kbm",
        tuning(TuningFiles {
            kbm: "12\n".into(),
            ..scala()
        }),
    );
    add("too-many-notes", with_records(&valid, false).into_bytes());
    add("too-many-strings", with_records(&valid, true).into_bytes());

    let folder = dir.join("folder.inpiano");
    std::fs::create_dir(&folder).unwrap();
    files.push(("directory", folder));
    files.push(("missing", dir.join("missing.inpiano")));
    files
}

#[test]
fn read_preset_file_refuses_every_invalid_file() {
    let dir = TempDir::new("refuse-read");
    for (name, path) in invalid_files(&dir) {
        let result = read_preset_file(&path);
        assert!(result.is_err(), "{name} was accepted");
        let message = result.unwrap_err();
        assert!(!message.is_empty(), "{name}: empty error");
    }
}

/// A refused import changes nothing: parameters, note edits, string edits, Scala tuning (and
/// so the saved state), no host rescan, no report.
#[test]
fn a_refused_import_leaves_the_instance_unchanged() {
    let _physical = PhysicalGuard::new();
    let dir = TempDir::new("refuse-import");
    let files = invalid_files(&dir);

    let (_entry, mut plugin) = load();
    configure(&mut plugin, true);
    let before = save_state(&mut plugin);
    let params_before = param_values(&mut plugin);
    let rescans_before = value_rescans(&mut plugin);
    assert_eq!(comparable(&before).notes, configured_notes());
    assert_eq!(comparable(&before).strings, configured_strings());
    assert_eq!(comparable(&before).tuning, Some(scala()));

    for (name, path) in files {
        assert!(
            queue_import_last_instance(&path).is_err(),
            "{name} was queued"
        );
        plugin.call_on_main_thread_callback();
        assert!(
            take_last_import_report().is_none(),
            "{name}: a refused file produced an import report"
        );
        assert_eq!(save_state(&mut plugin), before, "{name} changed the state");
        assert_eq!(param_values(&mut plugin), params_before, "{name}");
        assert_eq!(value_rescans(&mut plugin), rescans_before, "{name}");
    }
}

// ---------------------------------------------------------------------------------------------
// D1, D4: full round trip
// ---------------------------------------------------------------------------------------------

fn round_trip(physical: bool) {
    let _physical = physical.then(PhysicalGuard::new);
    let dir = TempDir::new(if physical { "rt-physical" } else { "rt-modal" });
    let presets = dir.path().join("Presets");
    let _presets = PresetDirGuard::new(&presets);
    let meta = PresetMetadata {
        name: "Round Trip 415".into(),
        creator: "Spec".into(),
        description: "T-030 round trip".into(),
    };
    let path = default_export_path(&presets, &meta.name);
    assert_eq!(path, presets.join("round-trip-415.inpiano"));

    // source: configured, exported (the presets directory is created on demand)
    let (_source_entry, mut source) = load();
    configure(&mut source, physical);
    let source_bytes = save_state(&mut source);
    let source_params = param_values(&mut source);
    let expected = comparable(&source_bytes);
    assert_eq!(expected.notes, configured_notes());
    if physical {
        assert_eq!(expected.strings, configured_strings());
    }
    export_last_instance(&path, &meta).unwrap();
    assert_eq!(
        save_state(&mut source),
        source_bytes,
        "export changed the source"
    );
    assert_eq!(entries(&presets), ["round-trip-415.inpiano"]);

    // the file: D1 contents, project-only settings outside
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        !text.contains("theme") && !text.contains("editor_size"),
        "{text}"
    );
    assert!(
        text.contains("[model]") && text.contains("[tuning]"),
        "{text}"
    );
    let (snapshot, read_meta) = read_preset_file(&path).unwrap();
    assert_eq!(read_meta, meta);
    assert_eq!(
        snapshot.params.len(),
        PARAM_COUNT as usize,
        "all 30 parameters"
    );
    for (id, value) in configured_params() {
        assert!(snapshot.params.contains(&(id, value)), "{id} = {value}");
    }
    assert_eq!(snapshot.tuning, Some(scala()));
    assert_eq!(snapshot.notes, configured_notes());
    assert_eq!(snapshot.model, expected.model);

    // import into a fresh instance through the main-thread hop
    let (_imported_entry, mut imported) = load();
    let report = import(&mut imported, &path).unwrap();
    assert!(report.model_mismatch.is_none());
    assert_eq!(report.dropped_note_edits, 0);
    assert_eq!(report.dropped_string_edits, 0);
    assert_eq!(report.kept_note_edits, configured_notes().len());
    let strings = if physical {
        configured_strings().len()
    } else {
        0
    };
    assert_eq!(report.kept_string_edits, strings);
    assert!(report.warnings().is_empty(), "{:?}", report.warnings());
    let imported_bytes = save_state(&mut imported);
    assert_eq!(comparable(&imported_bytes), expected);
    assert_eq!(param_values(&mut imported), source_params);

    // the host's preset-load path reads the same file to the same state
    let (_clap_entry, mut via_clap) = load();
    assert!(
        load_file_preset(&mut via_clap, &path),
        "preset-load refused the export"
    );
    assert_eq!(comparable(&save_state(&mut via_clap)), expected);
    assert_eq!(param_values(&mut via_clap), source_params);

    // and it is heard: the imported instance sounds like the source, not like a default one
    let (_plain_entry, mut plain) = load();
    let default_a4 = render(&mut plain, 69);
    let imported_a4 = render(&mut imported, 69);
    assert_ne!(
        imported_a4, default_a4,
        "A4 = 415 / Scala 432 / -3.5 dB unheard"
    );
    if !physical {
        let (_restored_entry, mut restored) = load();
        load_state(&mut restored, &source_bytes);
        assert_eq!(imported_a4, render(&mut restored, 69));
    }
}

#[test]
fn measured_modal_settings_round_trip_through_a_file() {
    round_trip(false);
}

#[test]
fn physical_settings_round_trip_through_a_file() {
    round_trip(true);
}

// ---------------------------------------------------------------------------------------------
// D5: compatibility reports
// ---------------------------------------------------------------------------------------------

#[test]
fn another_model_loads_everything_and_reports_the_mismatch() {
    let dir = TempDir::new("mismatch");
    let path = dir.join("other.inpiano");
    let other = ModelId {
        name: "another-piano".into(),
        version: "older".into(),
    };
    write_text(
        &path,
        &Snapshot {
            params: vec![(A4, 415.0), (GAIN, -2.0)],
            model: Some(other.clone()),
            notes: vec![note(60, NOTE_LEVEL, -3.0)],
            ..Snapshot::default()
        },
    );
    let (_entry, mut plugin) = load();
    let report = import(&mut plugin, &path).unwrap();
    let (a, b) = report.model_mismatch.clone().expect("a model mismatch");
    assert!(a == other || b == other, "the preset's model is not named");
    assert_ne!(a, b);
    assert_eq!(report.kept_note_edits, 1);
    assert_eq!(report.dropped_note_edits, 0);
    let warnings = report.warnings();
    assert!(!warnings.is_empty());
    assert!(
        warnings.iter().any(|w| w.contains("another-piano")),
        "{warnings:?}"
    );
    assert_latin1(&warnings);
    assert_eq!(param(&mut plugin, A4), Some(415.0));
    assert_eq!(param(&mut plugin, GAIN), Some(-2.0));
    assert_eq!(
        comparable(&save_state(&mut plugin)).notes,
        [note(60, NOTE_LEVEL, -3.0)]
    );
}

/// A physical preset's `[strings]` on the measured modal model: everything else loads, the
/// string edits are dropped and reported.
#[test]
fn a_physical_preset_on_the_measured_modal_model_drops_its_strings() {
    let dir = TempDir::new("strings-on-modal");
    let path = dir.join("physical.inpiano");
    {
        let _physical = PhysicalGuard::new();
        let (_entry, mut source) = load();
        load_state(
            &mut source,
            &Snapshot {
                params: vec![(A4, 415.0)],
                ..Snapshot::default()
            }
            .to_state(EDIT_LIMITS)
            .unwrap(),
        );
        testing::edit_note_of_last_instance(60, NoteField::Tune, 25.0);
        testing::edit_string_of_last_instance(60, 0, StringField::Detune, 8.0);
        testing::edit_string_of_last_instance(21, 0, StringField::Sustain, 2.0);
        export_last_instance(&path, &metadata("Physical")).unwrap();
    }
    let (_entry, mut plugin) = load();
    let report = import(&mut plugin, &path).unwrap();
    assert_eq!(report.dropped_string_edits, 2);
    assert_eq!(report.kept_string_edits, 0);
    assert_eq!(report.kept_note_edits, 1);
    assert_eq!(report.dropped_note_edits, 0);
    let warnings = report.warnings();
    assert!(!warnings.is_empty());
    assert_latin1(&warnings);
    assert_eq!(param(&mut plugin, A4), Some(415.0));
    let saved = comparable(&save_state(&mut plugin));
    assert_eq!(saved.notes, [note(60, NOTE_TUNE, 25.0)]);
    assert_eq!(saved.strings, []);
}

/// A0 (MIDI 21) has one string on the physical model: string 3 there names nothing.
#[test]
fn a_string_the_note_does_not_have_is_dropped_and_the_rest_kept() {
    let _physical = PhysicalGuard::new();
    let dir = TempDir::new("monochord");
    let path = dir.join("strings.inpiano");
    write_text(
        &path,
        &Snapshot {
            strings: vec![
                string(21, 2, STRING_DETUNE, 3.0),
                string(60, 0, STRING_DETUNE, 8.0),
            ],
            ..Snapshot::default()
        },
    );
    let (_entry, mut plugin) = load();
    let report = import(&mut plugin, &path).unwrap();
    assert!(report.model_mismatch.is_none());
    assert_eq!(report.kept_string_edits, 1);
    assert_eq!(report.dropped_string_edits, 1);
    assert_latin1(&report.warnings());
    assert!(!report.warnings().is_empty());
    assert_eq!(
        comparable(&save_state(&mut plugin)).strings,
        [string(60, 0, STRING_DETUNE, 8.0)]
    );
}

/// Unknown notes and fields in `[notes]` are dropped and counted; the valid ones load.
#[test]
fn note_edits_that_name_nothing_are_dropped_and_counted() {
    let dir = TempDir::new("bad-notes");
    let path = dir.join("notes.inpiano");
    write_text(
        &path,
        &Snapshot {
            notes: vec![note(60, NOTE_LEVEL, 2.0), note(60, 99, 1.0)],
            ..Snapshot::default()
        },
    );
    let (_entry, mut plugin) = load();
    let report = import(&mut plugin, &path).unwrap();
    assert_eq!(report.kept_note_edits, 1);
    assert_eq!(report.dropped_note_edits, 1);
    assert!(!report.warnings().is_empty());
    assert_latin1(&report.warnings());
    assert_eq!(
        comparable(&save_state(&mut plugin)).notes,
        [note(60, NOTE_LEVEL, 2.0)]
    );
}

/// An import replaces everything: a preset without `[notes]`, `[strings]` or `[tuning]`
/// clears the edits and the Scala tuning loaded before.
#[test]
fn a_preset_without_edits_or_tuning_clears_them() {
    let _physical = PhysicalGuard::new();
    let dir = TempDir::new("clear");
    let full = dir.join("full.inpiano");
    let bare = dir.join("bare.inpiano");
    write_text(
        &full,
        &Snapshot {
            params: vec![(A4, 415.0), (TUNING, TUNING_SCALA)],
            tuning: Some(scala()),
            notes: configured_notes(),
            strings: configured_strings(),
            ..Snapshot::default()
        },
    );
    write_text(
        &bare,
        &Snapshot {
            params: vec![(A4, 442.0)],
            ..Snapshot::default()
        },
    );
    let (_entry, mut plugin) = load();
    import(&mut plugin, &full).unwrap();
    let loaded = comparable(&save_state(&mut plugin));
    assert_eq!(loaded.notes, configured_notes());
    assert_eq!(loaded.strings, configured_strings());
    assert_eq!(loaded.tuning, Some(scala()));

    let report = import(&mut plugin, &bare).unwrap();
    assert_eq!(report.kept_note_edits, 0);
    assert_eq!(report.kept_string_edits, 0);
    let cleared = comparable(&save_state(&mut plugin));
    assert_eq!(cleared.notes, []);
    assert_eq!(cleared.strings, []);
    assert_eq!(cleared.tuning, None);
    assert_eq!(param(&mut plugin, A4), Some(442.0));
}

// ---------------------------------------------------------------------------------------------
// D4: the main-thread hop and host notifications
// ---------------------------------------------------------------------------------------------

/// Queuing reads and validates only; the state changes in `on_main_thread`, which also asks
/// the host to rescan parameter values and marks the host state dirty.
#[test]
fn an_import_applies_on_the_main_thread_and_notifies_the_host() {
    let dir = TempDir::new("notify");
    let path = dir.join("notify.inpiano");
    write_text(
        &path,
        &Snapshot {
            params: vec![(A4, 415.0)],
            notes: vec![note(64, NOTE_TUNE, -10.0)],
            ..Snapshot::default()
        },
    );
    let (_entry, mut plugin) = load();
    let before = save_state(&mut plugin);
    let rescans = value_rescans(&mut plugin);
    let dirty_marks = state_dirty_marks(&mut plugin);
    assert!(take_last_import_report().is_none(), "nothing imported yet");

    queue_import_last_instance(&path).unwrap();
    assert_eq!(
        save_state(&mut plugin),
        before,
        "applied before on_main_thread"
    );
    assert_eq!(value_rescans(&mut plugin), rescans);
    assert_eq!(state_dirty_marks(&mut plugin), dirty_marks);

    plugin.call_on_main_thread_callback();
    let report = take_last_import_report()
        .expect("a report after on_main_thread")
        .unwrap();
    assert_eq!(report.kept_note_edits, 1);
    assert!(
        take_last_import_report().is_none(),
        "the report is taken once"
    );
    assert!(
        value_rescans(&mut plugin) > rescans,
        "no HostParams::rescan(VALUES)"
    );
    assert!(
        state_dirty_marks(&mut plugin) > dirty_marks,
        "no HostState::mark_dirty"
    );
    assert_eq!(param(&mut plugin, A4), Some(415.0));
    assert_eq!(
        comparable(&save_state(&mut plugin)).notes,
        [note(64, NOTE_TUNE, -10.0)]
    );

    // a further main-thread callback without a queued import changes nothing
    let after = save_state(&mut plugin);
    let rescans = value_rescans(&mut plugin);
    let dirty_marks = state_dirty_marks(&mut plugin);
    plugin.call_on_main_thread_callback();
    assert!(take_last_import_report().is_none());
    assert_eq!(save_state(&mut plugin), after);
    assert_eq!(value_rescans(&mut plugin), rescans);
    assert_eq!(state_dirty_marks(&mut plugin), dirty_marks);
}

/// Two imports queued before the host calls back: the latest one wins.
#[test]
fn the_latest_queued_import_wins() {
    let dir = TempDir::new("latest");
    let first = dir.join("first.inpiano");
    let second = dir.join("second.inpiano");
    write_text(
        &first,
        &Snapshot {
            params: vec![(A4, 415.0)],
            ..Snapshot::default()
        },
    );
    write_text(
        &second,
        &Snapshot {
            params: vec![(A4, 442.0)],
            ..Snapshot::default()
        },
    );
    let (_entry, mut plugin) = load();
    queue_import_last_instance(&first).unwrap();
    queue_import_last_instance(&second).unwrap();
    plugin.call_on_main_thread_callback();
    take_last_import_report().expect("a report").unwrap();
    assert_eq!(param(&mut plugin, A4), Some(442.0));
}

/// Review #17: Windows reserved device names (`con`, `prn`, `aux`, `nul`, `com1..9`, `lpt1..9`)
/// are prefixed so an export never targets a Windows device.
#[test]
fn preset_slug_prefixes_windows_reserved_device_names() {
    for reserved in ["CON", "prn", "Aux", "nul", "COM1", "com9", "LPT1", "lpt9"] {
        let slug = preset_slug(reserved);
        assert!(
            slug.starts_with("preset-"),
            "{reserved:?} -> {slug:?} should be prefixed"
        );
        assert_safe_stem(reserved, &slug);
    }
    // Non-reserved neighbours keep their plain slug.
    assert_eq!(preset_slug("com0"), "com0");
    assert_eq!(preset_slug("concert"), "concert");
}

/// Review #2 & #8: trailing path separators never turn into `dir/.inpiano`, and
/// `resolve_user_path` keeps relative paths out of the working directory.
#[test]
fn trailing_separators_and_relative_user_paths_are_handled_safely() {
    assert_eq!(
        normalize_preset_path(Path::new("/tmp/presets/")),
        PathBuf::from("/tmp/presets/")
    );
    assert_eq!(normalize_preset_path(Path::new("")), PathBuf::from(""));

    let base = Path::new("/tmp/user-presets");
    assert_eq!(
        testing::resolve_user_path("my-piano", Some(base)).unwrap(),
        base.join("my-piano")
    );
    assert!(testing::resolve_user_path("my-piano", None).is_err());
    assert!(testing::resolve_user_path("/tmp/dir/", Some(base)).is_err());
    assert!(testing::resolve_user_path("   ", Some(base)).is_err());
}

/// Review #3: symlinks (both dangling and pointing at an existing file) are refused by
/// `write_preset_file` and never replaced or followed destructively.
#[cfg(unix)]
#[test]
fn write_preset_file_refuses_symlinks_and_leaves_target_untouched() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new("symlinks");
    let real = dir.join("real.inpiano");
    write_preset_file(&real, &Snapshot::default(), &metadata("Real")).unwrap();
    let before = std::fs::read(&real).unwrap();

    let live_link = dir.join("live-link.inpiano");
    symlink(&real, &live_link).unwrap();
    assert!(write_preset_file(&live_link, &Snapshot::default(), &metadata("X")).is_err());
    assert!(
        std::fs::symlink_metadata(&live_link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read(&real).unwrap(), before);

    let dangling = dir.join("dangling.inpiano");
    symlink(dir.join("missing.inpiano"), &dangling).unwrap();
    assert!(write_preset_file(&dangling, &Snapshot::default(), &metadata("X")).is_err());
    assert!(
        std::fs::symlink_metadata(&dangling)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

/// Review #6 & #15: `pending_import` is unlocked before `apply_snapshot` calls into the host
/// (`HostParams::rescan`), and GUI loads notify `HostPresetLoad::loaded` for both file and
/// factory presets.
#[test]
fn on_main_thread_unlocks_pending_import_before_apply_and_notifies_preset_load() {
    let dir = TempDir::new("host-loaded");
    let path = dir.join("warm.inpiano");
    write_text(
        &path,
        &Snapshot {
            params: vec![(A4, 432.0)],
            ..Snapshot::default()
        },
    );
    let (_entry, mut plugin) = load();
    queue_import_last_instance(&path).unwrap();
    plugin.call_on_main_thread_callback();
    take_last_import_report().expect("a report").unwrap();

    let mut unlocked = None;
    let mut files = Vec::new();
    let mut keys = Vec::new();
    plugin.access_handler(|host| {
        unlocked = host.pending_unlocked.get();
        files = host.loaded_files.borrow().clone();
        keys = host.loaded_keys.borrow().clone();
    });
    assert_eq!(
        unlocked,
        Some(true),
        "pending_import must not stay locked across apply_snapshot / HostParams::rescan"
    );
    assert_eq!(files, [Some(path.to_string_lossy().into_owned())]);
    assert_eq!(keys, [None]);

    testing::queue_factory_import_last_instance(c"baroque-pitch").unwrap();
    plugin.call_on_main_thread_callback();
    take_last_import_report().expect("a report").unwrap();
    plugin.access_handler(|host| {
        files = host.loaded_files.borrow().clone();
        keys = host.loaded_keys.borrow().clone();
    });
    assert_eq!(files.last(), Some(&None));
    assert_eq!(keys.last(), Some(&Some(c"baroque-pitch".to_owned())));
    assert_eq!(param(&mut plugin, A4), Some(415.0));
}

/// Review #7: a host `state.load` or CLAP `preset-load` arriving before `on_main_thread`
/// supersedes any earlier queued GUI import so the stale import never overwrites the newer load.
#[test]
fn host_state_or_preset_load_clears_stale_queued_gui_import() {
    let dir = TempDir::new("supersede");
    let gui_file = dir.join("stale-gui.inpiano");
    write_text(
        &gui_file,
        &Snapshot {
            params: vec![(A4, 415.0)],
            ..Snapshot::default()
        },
    );
    let host_file = dir.join("newer-host.inpiano");
    write_text(
        &host_file,
        &Snapshot {
            params: vec![(A4, 444.0)],
            ..Snapshot::default()
        },
    );

    // Case 1: PluginState::load supersedes queued GUI import.
    let (_entry, mut plugin) = load();
    queue_import_last_instance(&gui_file).unwrap();
    let host_state = Snapshot {
        params: vec![(A4, 438.0)],
        ..Snapshot::default()
    }
    .to_state(EDIT_LIMITS)
    .unwrap();
    load_state(&mut plugin, &host_state);
    plugin.call_on_main_thread_callback();
    assert_eq!(param(&mut plugin, A4), Some(438.0));
    assert!(take_last_import_report().is_none());

    // Case 2: PluginPresetLoad supersedes queued GUI import.
    queue_import_last_instance(&gui_file).unwrap();
    assert!(load_file_preset(&mut plugin, &host_file));
    plugin.call_on_main_thread_callback();
    assert_eq!(param(&mut plugin, A4), Some(444.0));
    assert!(take_last_import_report().is_none());
}

#[test]
fn room_parameters_round_trip_and_missing_ids_default() {
    const ROOM: u32 = 31;
    const LEVEL: u32 = 32;
    const ENGINE: u32 = 33;
    let (_entry, mut plugin) = load();
    assert_eq!(param(&mut plugin, ROOM), Some(0.));
    assert_eq!(param(&mut plugin, LEVEL), Some(0.));
    assert_eq!(param(&mut plugin, ENGINE), Some(0.));
    let defaults = save_state(&mut plugin);
    let mut legacy = comparable(&defaults);
    legacy
        .params
        .retain(|&(id, _)| ![ROOM, LEVEL, ENGINE].contains(&id));
    let mut enabled = legacy.clone();
    enabled
        .params
        .extend([(ROOM, 1.), (LEVEL, -12.), (ENGINE, 1.)]);

    load_state(&mut plugin, &enabled.to_state(EDIT_LIMITS).unwrap());
    let saved = save_state(&mut plugin);
    load_state(&mut plugin, &defaults);
    load_state(&mut plugin, &saved);
    assert_eq!(param(&mut plugin, ROOM), Some(1.));
    assert_eq!(param(&mut plugin, LEVEL), Some(-12.));
    assert_eq!(param(&mut plugin, ENGINE), Some(1.));
    load_state(&mut plugin, &legacy.to_state(EDIT_LIMITS).unwrap());
    assert_eq!(param(&mut plugin, ROOM), Some(0.));
    assert_eq!(param(&mut plugin, LEVEL), Some(0.));
    assert_eq!(param(&mut plugin, ENGINE), Some(0.));

    let dir = TempDir::new("room");
    let path = dir.join("room.inpiano");
    write_preset_file(&path, &comparable(&saved), &metadata("Room")).unwrap();
    assert!(load_file_preset(&mut plugin, &path));
    assert_eq!(param(&mut plugin, ROOM), Some(1.));
    assert_eq!(param(&mut plugin, LEVEL), Some(-12.));
    assert_eq!(param(&mut plugin, ENGINE), Some(1.));
    let path = dir.join("old.inpiano");
    write_text(&path, &legacy);
    assert!(load_file_preset(&mut plugin, &path));
    assert_eq!(param(&mut plugin, ROOM), Some(0.));
    assert_eq!(param(&mut plugin, LEVEL), Some(0.));
    assert_eq!(param(&mut plugin, ENGINE), Some(0.));
}

#[test]
fn state_and_file_import_restore_external_identity_or_default() {
    use instruments_instrument::ModelSwitchStatus;
    let (_entry, mut plugin) = load();
    let manager = testing::last_manager();
    let default = manager.active_entry();
    let external = common::install_physical();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model.inpiano");
    for missing in [false, true] {
        let mut target = external.id.clone();
        if missing {
            target.version.push_str("-missing");
        }
        let snapshot = Snapshot {
            model: Some(target),
            strings: vec![StringRecord {
                midi: 60,
                string: 1,
                field: 1,
                value: 4.,
            }],
            ..Default::default()
        };
        write_text(&path, &snapshot);
        for file in [false, true] {
            manager
                .switch_sync(if missing { &external.key } else { &default.key })
                .unwrap();
            if file {
                assert!(load_file_preset(&mut plugin, &path));
            } else {
                load_state(&mut plugin, &snapshot.to_state(EDIT_LIMITS).unwrap());
            }
            let saved = comparable(&save_state(&mut plugin));
            // Project state preserves a missing model and its edits; preset file imports
            // fall back cleanly and drop incompatible string edits as reported to the user.
            if missing && file {
                assert_eq!(saved.model, Some(default.id.clone()));
                assert!(saved.strings.is_empty());
            } else {
                assert_eq!(saved.model, snapshot.model);
                assert_eq!(saved.strings, snapshot.strings);
            }
            assert_eq!(
                matches!(manager.status(), ModelSwitchStatus::Fallback { .. }),
                missing
            );
            let active = manager.active_entry().id;
            assert_eq!(active, *if missing { &default.id } else { &external.id });
        }
    }
    // Picking a model ends the reference to the missing one.
    manager.switch_sync(&external.key).unwrap();
    assert_eq!(
        comparable(&save_state(&mut plugin)).model,
        Some(external.id)
    );
}

#[test]
fn a_truncated_model_falls_back_and_the_rest_of_the_state_loads() {
    use instruments_instrument::{ModelCatalog, ModelSwitchStatus};
    let (_entry, mut plugin) = load();
    let manager = testing::last_manager();
    let default = manager.active_entry();

    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical/2026-12-10");
    let dir = TempDir::new("truncated");
    std::fs::copy(source.join("manifest.toml"), dir.join("manifest.toml")).unwrap();
    let tensors = std::fs::read(source.join("model.safetensors")).unwrap();
    std::fs::write(dir.join("model.safetensors"), &tensors[..100]).unwrap();
    let catalog =
        ModelCatalog::scan_only_dirs::<instruments_piano::Piano>(&[dir.path().to_owned()]);
    let broken = catalog
        .entries
        .iter()
        .find(|e| e.key != default.key)
        .unwrap()
        .clone();
    manager.replace_catalog(catalog);

    let snapshot = Snapshot {
        model: Some(broken.id.clone()),
        params: vec![(A4, 415.0)],
        tuning: Some(scala()),
        transpose: 3,
        ..Default::default()
    };
    load_state(&mut plugin, &snapshot.to_state(EDIT_LIMITS).unwrap());
    assert_eq!(
        manager.status(),
        ModelSwitchStatus::Fallback {
            requested: broken.id.clone(),
            active_name: default.display_name.clone(),
        }
    );
    assert_eq!(manager.active_entry(), default);
    assert_eq!(param(&mut plugin, A4), Some(415.0));
    let saved = comparable(&save_state(&mut plugin));
    assert_eq!(saved.model, Some(broken.id));
    assert_eq!(saved.tuning, Some(scala()));
    assert_eq!(saved.transpose, 3);
}

#[test]
fn a_pending_switch_is_saved_and_marks_the_project_when_it_arrives() {
    let (_entry, mut plugin) = load();
    let manager = testing::last_manager();
    let external = common::install_physical();
    let proc = plugin
        .activate(
            |_, _| HostAudio,
            PluginAudioConfiguration {
                sample_rate: 48000.,
                min_frames_count: 1,
                max_frames_count: BLOCK as u32,
            },
        )
        .unwrap();
    let mut proc = proc.start_processing().unwrap();
    manager.request_switch(&external.key).unwrap();
    // Nothing is installed before the next block, so the switch is still pending.
    let saved = comparable(&save_state(&mut plugin));
    assert_eq!(saved.model, Some(external.id.clone()));
    plugin.call_on_main_thread_callback();
    let marks = state_dirty_marks(&mut plugin);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while manager.loading() {
        run(&mut proc, &EventBuffer::new(), 1);
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    plugin.call_on_main_thread_callback();
    assert_eq!(state_dirty_marks(&mut plugin), marks + 1);
    plugin.deactivate(proc.stop_processing());
}

#[test]
fn a_factory_preset_keeps_the_chosen_model() {
    let (_entry, mut plugin) = load();
    let manager = testing::last_manager();
    let external = common::install_physical();
    manager.switch_sync(&external.key).unwrap();
    for through_editor in [false, true] {
        load_state(
            &mut plugin,
            &Snapshot {
                params: vec![(A4, 440.0)],
                ..Default::default()
            }
            .to_state(EDIT_LIMITS)
            .unwrap(),
        );
        if through_editor {
            testing::queue_factory_import_last_instance(c"baroque-pitch").unwrap();
            plugin.call_on_main_thread_callback();
        } else {
            let handle = plugin.plugin_handle();
            let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
            presets
                .load_from_location(&handle, Location::Plugin, Some(c"baroque-pitch"))
                .unwrap();
        }
        assert_eq!(param(&mut plugin, A4), Some(415.0));
        assert_eq!(manager.active_entry().key, external.key);
    }
}

#[test]
fn active_state_defers_string_validation_to_loaded_model() {
    let (_entry, mut plugin) = load();
    let manager = testing::last_manager();
    let external = common::install_physical();
    let proc = plugin
        .activate(
            |_, _| HostAudio,
            PluginAudioConfiguration {
                sample_rate: 48000.,
                min_frames_count: 1,
                max_frames_count: BLOCK as u32,
            },
        )
        .unwrap();
    let mut proc = proc.start_processing().unwrap();
    let snapshot = Snapshot {
        model: Some(external.id),
        strings: vec![StringRecord {
            midi: 60,
            string: 1,
            field: 1,
            value: 4.,
        }],
        ..Default::default()
    };
    load_state(&mut plugin, &snapshot.to_state(EDIT_LIMITS).unwrap());
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while manager.loading() {
        run(&mut proc, &EventBuffer::new(), 1);
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let saved = comparable(&save_state(&mut plugin));
    assert_eq!(saved.model, snapshot.model);
    assert_eq!(saved.strings, snapshot.strings);
    plugin.deactivate(proc.stop_processing());
}
