//! T-049 through the CLAP entry: an MTS-ESP master (a stand-in installed with
//! `instruments_plugin::testing`) and Scala tunings in state and presets, with their precedence
//! (MTS-ESP followed and connected > Scala > the T-018 tuning) and the notes they leave unplayed.

use instruments_piano::params::EDIT_LIMITS;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use clack_extensions::params::PluginParams;
use clack_extensions::preset_discovery::prelude::*;
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::event_types::{NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_params::{Snapshot, Theme, TuningFiles};

mod common;
use common::{Host, HostAudio, Master, load};

const BLOCK: usize = 256;
const RATE: f64 = 48_000.0;
const TUNING_ID: u32 = 5;
const TEMPERAMENT_ID: u32 = 7;
const MTS_ID: u32 = 10;

const EQUAL: &str = "! 12tet.scl\n12-TET\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n";
/// A4 = 432 Hz; the black keys unmapped (a white-key map of a 12-note scale).
const WHITE_432: &str = "12\n0\n127\n60\n69\n432.0\n12\n0\nx\n2\nx\n4\n5\nx\n7\nx\n9\nx\n11\n";

fn scala() -> TuningFiles {
    TuningFiles {
        scl_name: "12tet.scl".into(),
        scl: EQUAL.into(),
        kbm_name: "white-432.kbm".into(),
        kbm: WHITE_432.into(),
    }
}

fn state(tuning: Option<TuningFiles>, params: Vec<(u32, f32)>) -> Vec<u8> {
    Snapshot {
        transpose: 0,
        midi: None,
        params,
        model: None,
        theme: Theme::System,
        editor_size: None,
        tuning,
        notes: Vec::new(),
        strings: Vec::new(),
    }
    .to_state(EDIT_LIMITS)
    .unwrap()
}

fn events(push: impl FnOnce(&mut EventBuffer)) -> EventBuffer {
    let mut events = EventBuffer::with_capacity(4);
    push(&mut events);
    events
}

fn note_on(key: u16) -> EventBuffer {
    events(|e| {
        e.push(&NoteOnEvent::new(
            0,
            Pckn::new(0u16, 0u16, key, Match::All),
            0.8,
        ))
    })
}

fn note_off(key: u16) -> EventBuffer {
    events(|e| {
        e.push(&NoteOffEvent::new(
            0,
            Pckn::new(0u16, 0u16, key, Match::All),
            0.0,
        ))
    })
}

fn parameter(id: u32, value: f64) -> EventBuffer {
    events(|e| {
        e.push(&ParamValueEvent::new(
            0,
            ClapId::new(id),
            Pckn::match_all(),
            value,
        ))
    })
}

/// Left channel of `blocks` blocks, `input` in the first.
fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    input: &EventBuffer,
    blocks: usize,
) -> Vec<f32> {
    let mut left = Vec::new();
    let empty = EventBuffer::new();
    for b in 0..blocks {
        let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
        let mut out_ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        processor
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &if b == 0 { input } else { &empty }.as_input(),
                &mut EventBuffer::new().as_output(),
                None,
                None,
            )
            .unwrap();
        left.extend_from_slice(&out[0]);
    }
    left
}

/// The strongest frequency between `lo` and `hi` Hz, in 0.05 Hz steps (Hann window).
fn pitch(samples: &[f32], lo: f64, hi: f64) -> f64 {
    let window = &samples[..16_384];
    let steps = ((hi - lo) / 0.05) as usize;
    (0..=steps)
        .map(|i| {
            let hz = lo + i as f64 * 0.05;
            let step = hz * std::f64::consts::TAU / RATE;
            let (re, im) = window
                .iter()
                .enumerate()
                .fold((0.0, 0.0), |(re, im), (n, &v)| {
                    let n = n as f64;
                    let hann = 0.5 - 0.5 * (n * std::f64::consts::TAU / window.len() as f64).cos();
                    let (sin, cos) = (n * step).sin_cos();
                    (
                        re + f64::from(v) * hann * cos,
                        im + f64::from(v) * hann * sin,
                    )
                });
            (hz, re.hypot(im))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
        .0
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Releases `key` and renders until its damped tail has gone (1.5 s).
fn release(processor: &mut StartedPluginAudioProcessor<Host>, key: u16) {
    run(processor, &note_off(key), (1.5 * RATE) as usize / BLOCK);
}

/// Lets the coefficient worker poll and build, then strikes A4 and returns its pitch.
fn a4(processor: &mut StartedPluginAudioProcessor<Host>) -> f64 {
    std::thread::sleep(Duration::from_millis(40));
    run(processor, &EventBuffer::new(), 1); // the swap
    let samples = run(processor, &note_on(69), 16_384 / BLOCK + 1);
    release(processor, 69);
    pitch(&samples, 425.0, 445.0)
}

/// Whether striking `key` makes a sound (over 0.1 s, against the decaying tail before it);
/// releases it again.
fn sounds(processor: &mut StartedPluginAudioProcessor<Host>, key: u16) -> bool {
    let before = peak(&run(processor, &EventBuffer::new(), 20));
    let level = peak(&run(processor, &note_on(key), 20));
    release(processor, key);
    let silent = level <= before * 1.001;
    assert!(
        silent || level > 10.0 * before.max(1e-3),
        "key {key}: ambiguous peak {level} after a tail of {before}"
    );
    !silent
}

#[test]
fn a_master_overrides_scala_and_temperament_and_filters_notes() {
    let master = Arc::new(Master::default());
    master.a4.store(436.0_f64.to_bits(), Ordering::Relaxed);
    instruments_plugin::testing::use_external_tuning(master.clone());
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state_ext = handle.get_extension::<PluginState>().unwrap();
    state_ext
        .load(
            &handle,
            &mut state(Some(scala()), vec![(TUNING_ID, 2.0), (TEMPERAMENT_ID, 3.0)]).as_slice(),
        )
        .unwrap();
    let processor = plugin.activate(|_, _| HostAudio, config()).unwrap();
    let mut processor = processor.start_processing().unwrap();
    // within 2 cents: T-063's attack noise in the window (a different realisation at each
    // strike) moves the DFT's peak by up to about a cent; the targets are 16 cents apart or more
    let close = |hz: f64, target: f64| (1200.0 * (hz / target).log2()).abs() < 2.0;

    // No master: the Scala mapping (A4 = 432), its black keys silent.
    let hz = a4(&mut processor);
    assert!(close(hz, 432.0), "Scala: {hz} Hz");
    assert!(!sounds(&mut processor, 70));
    assert!(sounds(&mut processor, 71));

    // A master connects: its table wins, and its filter replaces the mapping's.
    master.online.store(true, Ordering::Relaxed);
    master.filtered.store(72, Ordering::Relaxed);
    let hz = a4(&mut processor);
    assert!(close(hz, 436.0), "master: {hz} Hz");
    assert!(sounds(&mut processor, 70));
    assert!(!sounds(&mut processor, 72)); // its note-off is harmless

    // The master retunes while connected.
    master.a4.store(445.0_f64.to_bits(), Ordering::Relaxed);
    let hz = a4(&mut processor);
    assert!(close(hz, 445.0), "retuned master: {hz} Hz");

    // MTS-ESP off: back to Scala, and the master's filter no longer applies.
    run(&mut processor, &parameter(MTS_ID, 0.0), 1);
    let hz = a4(&mut processor);
    assert!(close(hz, 432.0), "MTS-ESP off: {hz} Hz");
    assert!(sounds(&mut processor, 72));

    // On again, then the master leaves: Scala again.
    run(&mut processor, &parameter(MTS_ID, 1.0), 1);
    assert!(close(a4(&mut processor), 445.0));
    master.online.store(false, Ordering::Relaxed);
    assert!(close(a4(&mut processor), 432.0));

    // Tuning back to Recorded with Werckmeister III: A stays at the model's own A4.
    run(&mut processor, &parameter(TUNING_ID, 0.0), 1);
    let hz = a4(&mut processor);
    assert!(close(hz, 440.08), "Recorded: {hz} Hz");
    assert!(sounds(&mut processor, 70));
    plugin.deactivate(processor.stop_processing());
}

fn config() -> PluginAudioConfiguration {
    PluginAudioConfiguration {
        sample_rate: RATE,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    }
}

#[test]
fn scala_tunings_round_trip_through_state_and_presets_and_bad_ones_are_refused() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state_ext = handle.get_extension::<PluginState>().unwrap();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let saved = || {
        let mut bytes = Vec::new();
        state_ext.save(&handle, &mut bytes).unwrap();
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&bytes), &[]).unwrap()
    };
    assert_eq!(saved().tuning, None);

    state_ext
        .load(
            &handle,
            &mut state(Some(scala()), vec![(TUNING_ID, 2.0)]).as_slice(),
        )
        .unwrap();
    assert_eq!(saved().tuning, Some(scala()));

    // A scale that does not parse refuses the whole state; nothing changes.
    let broken = TuningFiles {
        scl: "x\n3\n100.\n".into(),
        ..scala()
    };
    assert!(
        state_ext
            .load(
                &handle,
                &mut state(Some(broken), vec![(TUNING_ID, 0.0)]).as_slice()
            )
            .is_err()
    );
    assert_eq!(saved().tuning, Some(scala()));
    assert_eq!(params.get_value(&handle, ClapId::new(TUNING_ID)), Some(2.0));

    // A state without SCAL unloads the scale, as it sets missing parameters to defaults.
    state_ext
        .load(&handle, &mut state(None, vec![]).as_slice())
        .unwrap();
    assert_eq!(saved().tuning, None);

    // Presets carry the scale; one with a scale that does not parse is refused.
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let metadata = instruments_params::PresetMetadata {
        name: "432".into(),
        creator: "test".into(),
        description: String::new(),
    };
    for (name, tuning, ok) in [
        ("good", scala(), true),
        (
            "bad",
            TuningFiles {
                kbm: "12\n".into(),
                ..scala()
            },
            false,
        ),
    ] {
        let text = Snapshot {
            transpose: 0,
            midi: None,
            params: vec![(TUNING_ID, 2.0)],
            model: None,
            theme: Theme::System,
            editor_size: None,
            tuning: Some(tuning),
            notes: Vec::new(),
            strings: Vec::new(),
        }
        .to_preset(
            instruments_piano::PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata,
            instruments_params::ParamTable::new(&[]),
            instruments_plugin::testing::NOTE_FIELDS,
            instruments_plugin::testing::STRING_FIELDS,
        )
        .unwrap();
        let path = dir.join(format!("t049-{name}-{}.inpiano", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let clap_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        let loaded = presets.load_from_location(&handle, Location::File { path: &clap_path }, None);
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.is_ok(), ok, "{name}");
        assert_eq!(saved().tuning, Some(scala()), "{name}");
    }
}
