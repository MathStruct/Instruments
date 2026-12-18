//! Per-note edits (T-047) through the plugin: they change only their note, are kept in the
//! project (`NOTE`) and in presets, survive a model change, and drop what names nothing.

use clack_extensions::log::LogSeverity;
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::event_types::{NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_params::{ModelId, NoteRecord, Snapshot};
use instruments_piano::params::EDIT_LIMITS;

mod common;
use common::{Host, HostAudio, load};

const BLOCK: usize = 64;

/// Field ids (`params::NOTE_FIELDS`): Tune 1, Level 2, Brightness 3, Sustain 4, Release 5,
/// Hammer contact 6.
const LEVEL: u16 = 2;
const TUNE: u16 = 1;

fn note(midi: u8, field: u16, value: f32) -> NoteRecord {
    NoteRecord { midi, field, value }
}

fn saved_state(notes: Vec<NoteRecord>, model: Option<ModelId>) -> Vec<u8> {
    Snapshot {
        notes,
        model,
        ..Snapshot::default()
    }
    .to_state(EDIT_LIMITS)
    .unwrap()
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

/// Renders `key` struck at 0.8 for 0.2 s in a fresh instance after loading `saved` (if any)
/// and sending `params`.
fn render(saved: Option<&[u8]>, params: &[(u32, f64)], key: u16) -> Vec<f32> {
    let (_entry, mut plugin) = load();
    if let Some(mut bytes) = saved {
        let handle = plugin.plugin_handle();
        let state = handle.get_extension::<PluginState>().unwrap();
        state.load(&handle, &mut bytes).unwrap();
    }
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let mut events = EventBuffer::new();
    for &(id, value) in params {
        events.push(&ParamValueEvent::new(
            0,
            ClapId::new(id),
            Pckn::match_all(),
            value,
        ));
    }
    run(&mut processor, &events, 1);
    // the worker publishes a new coefficient set within a few milliseconds; 300 ms leaves room
    // for slower machines and the larger tables of the 2026-12-18 model (30 ms was flaky)
    std::thread::sleep(std::time::Duration::from_millis(300));
    run(&mut processor, &EventBuffer::new(), 1);
    let out = run(&mut processor, &strike(key), 150);
    plugin.deactivate(processor.stop_processing());
    out
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / x.len() as f64).sqrt()
}

#[test]
fn an_edited_note_changes_and_its_neighbour_does_not() {
    let saved = saved_state(vec![note(60, LEVEL, 6.0), note(60, TUNE, 30.0)], None);
    let edited = render(Some(&saved), &[], 60);
    let plain = render(None, &[], 60);
    let ratio = rms(&edited) / rms(&plain);
    assert!((ratio - 2.0).abs() < 0.05, "+6 dB on C4 gives {ratio}");
    assert_eq!(
        render(Some(&saved), &[], 62),
        render(None, &[], 62),
        "D4 untouched"
    );
}

#[test]
fn neutral_voicing_parameters_and_no_edits_keep_the_default_sound() {
    let plain = render(None, &[], 60);
    let neutral = render(None, &[(11, 0.0), (12, 1.0), (13, 1.0)], 60);
    assert_eq!(plain, neutral);
    // Brightness changes the sound, Hammer contact too
    assert_ne!(render(None, &[(11, 3.0)], 60), plain);
    assert_ne!(render(None, &[(13, 2.0)], 60), plain);
}

#[test]
fn a_project_keeps_its_note_edits_and_a_load_replaces_them() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let mut before = Vec::new();
    state.save(&handle, &mut before).unwrap();
    assert!(
        !before.windows(4).any(|w| w == b"NOTE"),
        "no edits, no section"
    );
    let saved = state_bytes(vec![note(60, LEVEL, 6.0), note(21, 4, 2.0)]);
    state.load(&handle, &mut saved.as_slice()).unwrap();
    let mut after = Vec::new();
    state.save(&handle, &mut after).unwrap();
    let snapshot = Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after), &[]).unwrap();
    assert_eq!(snapshot.notes, [note(21, 4, 2.0), note(60, LEVEL, 6.0)]);
    // loading a state without edits removes them (D6)
    state.load(&handle, &mut before.as_slice()).unwrap();
    let mut cleared = Vec::new();
    state.save(&handle, &mut cleared).unwrap();
    assert_eq!(cleared, before);
    let _ = plugin.plugin_handle().get_extension::<PluginParams>();
}

fn state_bytes(notes: Vec<NoteRecord>) -> Vec<u8> {
    saved_state(notes, None)
}

#[test]
fn values_are_clamped_and_records_that_name_nothing_are_dropped_and_reported() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let saved = state_bytes(vec![
        note(60, TUNE, 500.0),
        note(60, 99, 1.0),
        note(5, TUNE, 1.0),
        note(61, LEVEL, f32::NAN),
    ]);
    state.load(&handle, &mut saved.as_slice()).unwrap();
    let mut after = Vec::new();
    state.save(&handle, &mut after).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after), &[])
            .unwrap()
            .notes,
        [note(60, TUNE, 100.0)]
    );
    plugin.access_shared_handler(|host| {
        let logs = host.logs.lock().unwrap();
        assert_eq!(logs.len(), 1, "{logs:?}");
        assert_eq!(logs[0].0, LogSeverity::Warning);
        assert!(logs[0].1.contains("3 note edits"), "{logs:?}");
    });
}

/// D6: edits are relative to the fit, so another model keeps them; the log says so.
#[test]
fn another_model_keeps_the_edits_and_reports_them() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let other = ModelId {
        name: "another-piano".into(),
        version: "older".into(),
    };
    let saved = saved_state(vec![note(60, LEVEL, -3.0)], Some(other));
    state.load(&handle, &mut saved.as_slice()).unwrap();
    let mut after = Vec::new();
    state.save(&handle, &mut after).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&after), &[])
            .unwrap()
            .notes,
        [note(60, LEVEL, -3.0)]
    );
    plugin.access_shared_handler(|host| {
        let logs = host.logs.lock().unwrap();
        assert_eq!(logs.len(), 2, "{logs:?}");
        assert!(
            logs[1]
                .1
                .contains("1 note edits were made with model \"another-piano\"")
        );
    });
}

/// D6: a preset carries `[notes]`, and loading a preset replaces every note edit.
#[test]
fn presets_carry_note_edits_like_state() {
    use instruments_params::PresetMetadata;
    let fields = instruments_plugin::testing::NOTE_FIELDS;
    let with = Snapshot {
        notes: vec![note(60, LEVEL, 6.0)],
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
            instruments_params::ParamTable::new(&[]),
            fields,
            instruments_plugin::testing::STRING_FIELDS,
        )
        .unwrap();
    assert!(text.contains("[notes.C4]\nlevel = 6.0"), "{text}");
    let (read, _) = Snapshot::from_preset(
        instruments_piano::PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        fields,
        instruments_plugin::testing::STRING_FIELDS,
    )
    .unwrap();
    assert_eq!(read.notes, with.notes);
}
