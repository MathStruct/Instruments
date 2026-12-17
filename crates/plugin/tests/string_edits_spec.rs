//! Per-string edits (T-068) through the plugin: they are kept in the project (`STRG`) and in
//! presets (`[strings]`) on the physical model, dropped with one warning on the measured
//! modal model, and the editor path of the last instance reaches the worker.

use instruments_piano::params::EDIT_LIMITS;
use std::time::Duration;

use clack_extensions::log::LogSeverity;
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::event_types::NoteOnEvent;
use clack_host::prelude::*;
use instruments_params::{ModelId, ParamTable, PresetMetadata, Snapshot, StringRecord};
use instruments_piano::dsp::StringField;

mod common;
use common::{Host, HostAudio, load};

const BLOCK: usize = 64;

/// Field ids (`params::STRING_FIELDS`): Detune 1, Sustain 2, Release 3, Inharmonicity 4,
/// Bridge coupling 5, Polarisation coupling 6.
const DETUNE: u16 = 1;
const SUSTAIN: u16 = 2;

/// Loads the physical model for this thread and always resets it, even on panic, so the
/// parallel tests of one process never see another test's model.
struct PhysicalGuard;

impl PhysicalGuard {
    fn new() -> Self {
        instruments_plugin::testing::use_physical_model(true);
        Self
    }
}

impl Drop for PhysicalGuard {
    fn drop(&mut self) {
        instruments_plugin::testing::use_physical_model(false);
    }
}

fn rec(midi: u8, string: u8, field: u16, value: f32) -> StringRecord {
    StringRecord {
        midi,
        string,
        field,
        value,
    }
}

fn saved_state(strings: Vec<StringRecord>, model: Option<ModelId>) -> Vec<u8> {
    Snapshot {
        strings,
        model,
        ..Snapshot::default()
    }
    .to_state(EDIT_LIMITS)
    .unwrap()
}

/// The strings the plugin keeps after loading `saved` and any string-edit warnings the load
/// logged, read back through a save on the same instance.
fn load_strings_and_warnings(saved: &[u8]) -> (Vec<StringRecord>, Vec<(LogSeverity, String)>) {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut saved.to_vec().as_slice()).unwrap();
    let mut after = Vec::new();
    state.save(&handle, &mut after).unwrap();
    let strings = Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after), &[])
        .unwrap()
        .strings;
    let warnings = string_edit_warnings(&plugin);
    (strings, warnings)
}

/// Every warning that mentions string edits, as the host received it.
fn string_edit_warnings(plugin: &PluginInstance<Host>) -> Vec<(LogSeverity, String)> {
    let mut logs = Vec::new();
    plugin.access_shared_handler(|host| {
        let host_logs = host.logs.lock().unwrap();
        logs = host_logs
            .iter()
            .filter(|(_, message)| message.contains("string edits"))
            .cloned()
            .collect();
    });
    logs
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

/// Strikes `key` at 0.8 for 0.2 s in a fresh instance, applying `edit` to the last instance
/// on this thread before activation, as the inspector does.
fn render_with_edit(edit: Option<(u8, u8, StringField, f32)>, key: u16) -> Vec<f32> {
    let (_entry, mut plugin) = load();
    if let Some((midi, string, field, value)) = edit {
        instruments_plugin::testing::edit_string_of_last_instance(midi, string, field, value);
    }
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

#[test]
fn string_fields_metadata_matches_the_contract() {
    let fields = instruments_plugin::testing::STRING_FIELDS;
    assert_eq!(fields.entries().len(), 6);
    let expected = [
        ("Detune", "Tuning & unison", "cents", -100.0, 100.0, 0.0),
        ("Sustain", "Losses & decay", "×", 0.25, 4.0, 1.0),
        ("Release", "Losses & decay", "×", 0.25, 4.0, 1.0),
        ("Inharmonicity", "Dispersion", "×", 0.25, 4.0, 1.0),
        ("Bridge coupling", "Coupling", "×", 0.25, 4.0, 1.0),
        ("Polarisation coupling", "Coupling", "×", 0.25, 4.0, 1.0),
    ];
    for (index, desc) in fields.entries().iter().enumerate() {
        let (name, group, unit, min, max, default) = expected[index];
        assert_eq!(desc.id, index as u32 + 1, "{name}");
        assert_eq!(desc.name, name);
        assert_eq!(desc.group, group);
        assert_eq!(desc.unit, unit);
        assert_eq!(desc.min, min, "{name}");
        assert_eq!(desc.max, max, "{name}");
        assert_eq!(desc.default, default, "{name}");
    }
}

/// The measured modal model has no strings: every record is dropped with one warning.
#[test]
fn measured_modal_drops_all_string_records_and_warns() {
    let saved = saved_state(
        vec![rec(60, 1, DETUNE, 25.0), rec(21, 0, SUSTAIN, 2.0)],
        None,
    );
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    let mut after = Vec::new();
    state.save(&handle, &mut after).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after), &[])
            .unwrap()
            .strings,
        []
    );
    plugin.access_shared_handler(|host| {
        let logs = host.logs.lock().unwrap();
        assert_eq!(logs.len(), 1, "{logs:?}");
        assert_eq!(logs[0].0, LogSeverity::Warning);
        assert!(logs[0].1.contains("2 string edits"), "{logs:?}");
    });
}

/// A preset's `[strings]` records reach the same path: dropped on the measured modal model.
#[test]
fn measured_modal_drops_string_records_from_a_preset() {
    let string_fields = instruments_plugin::testing::STRING_FIELDS;
    let note_fields = instruments_plugin::testing::NOTE_FIELDS;
    let with = Snapshot {
        strings: vec![rec(60, 0, DETUNE, 5.0), rec(61, 1, SUSTAIN, 2.0)],
        ..Snapshot::default()
    };
    let text = with
        .to_preset(
            instruments_piano::PRESET_FORMAT,
            EDIT_LIMITS,
            &PresetMetadata {
                name: "Voiced".into(),
                creator: "".into(),
                description: "".into(),
            },
            ParamTable::new(&[]),
            note_fields,
            string_fields,
        )
        .unwrap();
    let (preset, _) = Snapshot::from_preset(
        instruments_piano::PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        note_fields,
        string_fields,
    )
    .unwrap();
    let saved = preset.to_state(EDIT_LIMITS).unwrap();

    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    let mut after = Vec::new();
    state.save(&handle, &mut after).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after), &[])
            .unwrap()
            .strings,
        []
    );
    plugin.access_shared_handler(|host| {
        let logs = host.logs.lock().unwrap();
        assert_eq!(logs.len(), 1, "{logs:?}");
        assert_eq!(logs[0].0, LogSeverity::Warning);
        assert!(logs[0].1.contains("2 string edits"), "{logs:?}");
    });
}

#[test]
fn physical_keeps_valid_string_edits() {
    let _physical = PhysicalGuard::new();
    let saved = saved_state(
        vec![rec(60, 2, DETUNE, 25.0), rec(21, 0, SUSTAIN, 2.0)],
        None,
    );
    let (kept, warnings) = load_strings_and_warnings(&saved);
    assert_eq!(kept, [rec(21, 0, SUSTAIN, 2.0), rec(60, 2, DETUNE, 25.0)]);
    assert!(
        warnings.is_empty(),
        "nothing was dropped or came from another model: {warnings:?}"
    );
}

/// The physical model's string counts (A0-E1: 1, F1-E2: 2, F2-C8: 3) decide what stays;
/// values clamp to their field's range and everything else drops into one warning.
#[test]
fn physical_clamps_and_drops_and_warns_once() {
    let _physical = PhysicalGuard::new();
    let saved = saved_state(
        vec![
            rec(60, 0, DETUNE, 500.0),     // clamped to 100 cents, kept
            rec(60, 0, 99, 1.0),           // no field
            rec(5, 0, DETUNE, 1.0),        // no key
            rec(61, 0, SUSTAIN, f32::NAN), // no number
            rec(21, 1, DETUNE, 1.0),       // A0 has one string
            rec(29, 2, DETUNE, 1.0),       // F1 has two strings
            rec(60, 3, DETUNE, 1.0),       // C4 has three strings
        ],
        None,
    );
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    let mut after = Vec::new();
    state.save(&handle, &mut after).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after), &[])
            .unwrap()
            .strings,
        [rec(60, 0, DETUNE, 100.0)]
    );
    plugin.access_shared_handler(|host| {
        let logs = host.logs.lock().unwrap();
        assert_eq!(logs.len(), 1, "{logs:?}");
        assert_eq!(logs[0].0, LogSeverity::Warning);
        assert!(logs[0].1.contains("6 string edits"), "{logs:?}");
    });
}

#[test]
fn duplicate_string_records_last_wins() {
    let _physical = PhysicalGuard::new();
    let saved = saved_state(
        vec![rec(60, 1, DETUNE, 10.0), rec(60, 1, DETUNE, -5.0)],
        None,
    );
    let (kept, warnings) = load_strings_and_warnings(&saved);
    assert_eq!(kept, [rec(60, 1, DETUNE, -5.0)]);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// Edits are relative to the fit, so another model keeps them; the log says so.
#[test]
fn another_model_keeps_compatible_string_edits() {
    let _physical = PhysicalGuard::new();
    let other = ModelId {
        name: "another-piano".into(),
        version: "older".into(),
    };
    let saved = saved_state(vec![rec(60, 1, DETUNE, -5.0)], Some(other));
    let (kept, warnings) = load_strings_and_warnings(&saved);
    assert_eq!(kept, [rec(60, 1, DETUNE, -5.0)]);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].0, LogSeverity::Warning);
    assert!(
        warnings[0].1.contains("1 string edits") && warnings[0].1.contains("kept"),
        "{warnings:?}"
    );
}

#[test]
fn loading_without_string_records_clears_them() {
    let _physical = PhysicalGuard::new();
    let with = saved_state(
        vec![rec(60, 1, DETUNE, 5.0), rec(60, 2, SUSTAIN, 2.0)],
        None,
    );
    let without = saved_state(Vec::new(), None);
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut with.as_slice()).unwrap();
    let mut after_with = Vec::new();
    state.save(&handle, &mut after_with).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after_with), &[])
            .unwrap()
            .strings,
        [rec(60, 1, DETUNE, 5.0), rec(60, 2, SUSTAIN, 2.0)]
    );
    state.load(&handle, &mut without.as_slice()).unwrap();
    let mut after_without = Vec::new();
    state.save(&handle, &mut after_without).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after_without), &[])
            .unwrap()
            .strings,
        []
    );
}

/// The editor path of the last instance: the edit is kept as a record and changes only its
/// own note's sound.
#[test]
fn a_string_edit_of_the_last_instance_is_kept_and_changes_only_its_note() {
    let _physical = PhysicalGuard::new();

    // kept: a save carries the record
    {
        let (_entry, mut plugin) = load();
        instruments_plugin::testing::edit_string_of_last_instance(60, 1, StringField::Detune, 30.0);
        let handle = plugin.plugin_handle();
        let state = handle.get_extension::<PluginState>().unwrap();
        let mut bytes = Vec::new();
        state.save(&handle, &mut bytes).unwrap();
        assert_eq!(
            Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&bytes), &[])
                .unwrap()
                .strings,
            [rec(60, 1, DETUNE, 30.0)]
        );
    }

    let plain = render_with_edit(None, 60);
    let edited = render_with_edit(Some((60, 1, StringField::Detune, 30.0)), 60);
    assert_ne!(plain, edited, "a 30-cent detune of one string is inaudible");
    assert_eq!(
        render_with_edit(Some((60, 1, StringField::Detune, 30.0)), 62),
        render_with_edit(None, 62),
        "D4 changed by a C4 string edit"
    );
}

/// Exercise the host's file-preset entry point and compare the resulting saved state.
#[test]
fn physical_file_preset_and_state_restore_the_same_strings() {
    use clack_extensions::preset_discovery::prelude::{Location, PluginPresetLoad};
    let (_entry, mut plugin) = load();
    // The intervening factory preset now selects the measured model. Identify
    // the physical destination explicitly in both formats.
    let physical = common::install_physical();
    let snapshot = Snapshot {
        model: Some(physical.id),
        strings: vec![rec(60, 0, DETUNE, 5.0), rec(61, 1, SUSTAIN, 1.5)],
        ..Default::default()
    };
    let text = snapshot
        .to_preset(
            instruments_piano::PRESET_FORMAT,
            EDIT_LIMITS,
            &PresetMetadata {
                name: "Strings".into(),
                creator: String::new(),
                description: String::new(),
            },
            ParamTable::new(&[]),
            instruments_plugin::testing::NOTE_FIELDS,
            instruments_plugin::testing::STRING_FIELDS,
        )
        .unwrap();
    let path = std::env::temp_dir().join(format!(
        "instruments-string-edits-{}.inpiano",
        std::process::id()
    ));
    std::fs::write(&path, text).unwrap();
    let clap_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();

    let handle = plugin.plugin_handle();
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    let loaded = presets.load_from_location(&handle, Location::File { path: &clap_path }, None);
    std::fs::remove_file(path).unwrap();
    loaded.unwrap();
    let state = handle.get_extension::<PluginState>().unwrap();
    let mut preset_bytes = Vec::new();
    state.save(&handle, &mut preset_bytes).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&preset_bytes), &[])
            .unwrap()
            .strings,
        snapshot.strings
    );
    presets
        .load_from_location(&handle, Location::Plugin, Some(c"long-sustain"))
        .unwrap();
    state
        .load(
            &handle,
            &mut snapshot.to_state(EDIT_LIMITS).unwrap().as_slice(),
        )
        .unwrap();
    let mut state_bytes = Vec::new();
    state.save(&handle, &mut state_bytes).unwrap();
    assert_eq!(preset_bytes, state_bytes);
}
