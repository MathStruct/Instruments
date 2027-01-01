//! Loads the plugin through clack's host side, in-process, and plays it: the descriptor, the
//! ports, notes, the sustain pedal, the gain parameter and the state, as a host would use them.

use clack_extensions::audio_ports::PluginAudioPorts;
use clack_extensions::note_ports::PluginNotePorts;
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_piano::params::EDIT_LIMITS;

mod common;
use common::{Host, HostAudio, load};

const BLOCK: usize = 64;
const PARAM_GAIN: u32 = 1;
const PARAM_SYMPATHETIC: u32 = 17;
const PARAM_RELEASE_NOISE: u32 = 18;
const PARAM_PEDAL_NOISE: u32 = 19;

/// Processes `blocks` blocks, sending `events` in the first one; returns the left and right
/// output and the status of the last block.
fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    events: &EventBuffer,
    blocks: usize,
) -> (Vec<f32>, Vec<f32>, ProcessStatus) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut status = ProcessStatus::Continue;
    let empty = EventBuffer::new();
    for b in 0..blocks {
        let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
        let mut output_events = EventBuffer::with_capacity(16);
        let mut out_ports = AudioPorts::with_capacity(2, 1);
        let inputs = InputAudioBuffers::empty();
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let input_events = if b == 0 { events } else { &empty };
        status = processor
            .process(
                &inputs,
                &mut outputs,
                &input_events.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        left.extend_from_slice(&out[0]);
        right.extend_from_slice(&out[1]);
    }
    (left, right, status)
}

fn config(rate: f64) -> PluginAudioConfiguration {
    PluginAudioConfiguration {
        sample_rate: rate,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    }
}

fn note_on(key: u16, velocity: f64) -> EventBuffer {
    let mut e = EventBuffer::with_capacity(4);
    e.push(&NoteOnEvent::new(
        10,
        Pckn::new(0u16, 0u16, key, Match::All),
        velocity,
    ));
    e
}

fn note_off(key: u16) -> EventBuffer {
    let mut e = EventBuffer::with_capacity(4);
    e.push(&NoteOffEvent::new(
        0,
        Pckn::new(0u16, 0u16, key, Match::All),
        0.0,
    ));
    e
}

fn midi(data: [u8; 3]) -> EventBuffer {
    let mut e = EventBuffer::with_capacity(4);
    e.push(&MidiEvent::new(10, 0, data));
    e
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
}

/// Number of blocks in `seconds` at 48 kHz.
fn blocks(seconds: f64) -> usize {
    (seconds * 48_000.0 / BLOCK as f64).ceil() as usize
}

#[test]
fn declares_ports() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let audio = handle.get_extension::<PluginAudioPorts>().unwrap();
    assert_eq!(audio.count(&handle, true), 0);
    assert_eq!(audio.count(&handle, false), 1);
    let notes = handle.get_extension::<PluginNotePorts>().unwrap();
    assert_eq!(notes.count(&handle, true), 1);
    assert_eq!(notes.count(&handle, false), 0);
}

#[test]
fn plays_notes_and_follows_gain() {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();

    let (silence, _, status) = run(&mut processor, &EventBuffer::new(), 4);
    assert_eq!(peak(&silence), 0.0, "no notes, no sound");
    assert_eq!(status, ProcessStatus::Sleep, "nothing sounding: sleep");

    let (left, right, status) = run(&mut processor, &note_on(60, 0.8), 20);
    let loud = peak(&left[BLOCK * 10..]);
    assert!(loud > 0.01, "a struck key must sound, peak {loud}");
    assert!(left.iter().chain(&right).all(|s| s.is_finite()));
    assert_ne!(left, right, "two mics, two different channels");
    assert_eq!(status, ProcessStatus::Continue);

    let mut quiet = EventBuffer::with_capacity(4);
    quiet.push(&ParamValueEvent::new(
        0,
        ClapId::new(PARAM_GAIN),
        Pckn::match_all(),
        -40.0,
    ));
    let (left, _, _) = run(&mut processor, &quiet, 200); // 20 ms smoothing time constant
    let soft = peak(&left[BLOCK * 150..]); // after 200 ms = 10 time constants
    assert!(soft < loud * 0.02, "-40 dB gain: {soft} vs {loud}");

    // The fitted dampers (T-039) give C4 a damped T60 of about 1.5 s: the key is quiet well
    // within 4 s and the plugin goes back to sleep.
    let (left, _, status) = run(&mut processor, &note_off(60), blocks(4.0));
    assert!(
        peak(&left[blocks(3.7) * BLOCK..]) < 1e-6,
        "released key must die away"
    );
    assert_eq!(status, ProcessStatus::Sleep, "released key: sleep again");

    plugin.deactivate(processor.stop_processing());
}

/// Strikes C4, releases it after 0.2 s and returns the RMS of the left channel between 2.0 s
/// and 2.2 s after the release (damped T60 about 1.5 s, T-039), with or without the sustain
/// pedal (MIDI CC 64) held.
fn tail_after_release(pedal: bool) -> f32 {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
    if pedal {
        run(&mut processor, &midi([0xB0, 64, 127]), 1);
    }
    run(&mut processor, &note_on(60, 0.8), blocks(0.2));
    let (left, _, _) = run(&mut processor, &note_off(60), blocks(2.2));
    let tail = rms(&left[blocks(2.0) * BLOCK..]);
    plugin.deactivate(processor.stop_processing());
    tail
}

#[test]
fn sustain_pedal_keeps_released_keys_sounding() {
    let with = tail_after_release(true);
    let without = tail_after_release(false);
    assert!(with > 1e-4, "pedal down: the key rings on ({with})");
    assert!(
        without < with * 0.01,
        "the pedal keeps the tail more than 40 dB above the damped one: {with} vs {without}"
    );
}

#[test]
fn pedal_up_damps_again() {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
    run(&mut processor, &midi([0xB0, 64, 127]), 1);
    run(&mut processor, &note_on(60, 0.8), blocks(0.2));
    run(&mut processor, &note_off(60), blocks(0.2));
    let (left, _, status) = run(&mut processor, &midi([0xB0, 64, 0]), blocks(4.0));
    assert!(peak(&left[blocks(3.7) * BLOCK..]) < 1e-6, "pedal up damps");
    assert_eq!(status, ProcessStatus::Sleep);
    plugin.deactivate(processor.stop_processing());
}

/// The tail of C4 released 0.2 s after its strike, 1.0–1.2 s after the release, with the given
/// MIDI controller messages and parameter events (in that order) before the strike and `after`
/// right after the release.
fn tail_with(before: &[EventBuffer], after: &EventBuffer) -> f32 {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
    for events in before {
        run(&mut processor, events, 1);
    }
    run(&mut processor, &note_on(60, 0.8), blocks(0.2));
    run(&mut processor, &note_off(60), 1);
    let (left, _, _) = run(&mut processor, after, blocks(1.2));
    let tail = rms(&left[blocks(1.0) * BLOCK..]);
    plugin.deactivate(processor.stop_processing());
    tail
}

/// T-010 D1: a sustain value inside the half-pedal zone damps less than none and more than a
/// full pedal; the zone follows its parameters.
#[test]
fn half_pedal_damps_between_up_and_down() {
    let none = EventBuffer::new();
    let up = tail_with(&[], &none);
    let half = tail_with(&[midi([0xB0, 64, 64])], &none);
    let down = tail_with(&[midi([0xB0, 64, 127])], &none);
    eprintln!("tails: up {up:e}, half {half:e}, down {down:e}");
    assert!(up < half && half < down);
    // with the zone moved above 64, value 64 damps fully
    let moved = tail_with(
        &[
            parameter(14, 80.0),
            parameter(15, 90.0),
            midi([0xB0, 64, 64]),
        ],
        &none,
    );
    assert!((moved / up - 1.0).abs() < 1e-3, "{moved} vs {up}");
}

/// T-010 D3: CC 66 holds a held key's damper up after its release; CC 121 lets it go.
#[test]
fn sostenuto_holds_and_reset_all_controllers_releases() {
    let none = EventBuffer::new();
    let up = tail_with(&[], &none);
    let held = tail_with(&[], &midi([0xB0, 66, 127]));
    let caught = {
        let (_entry, mut plugin) = load();
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        run(&mut processor, &note_on(60, 0.8), blocks(0.2));
        run(&mut processor, &midi([0xB0, 66, 127]), 1);
        let (left, _, _) = run(&mut processor, &note_off(60), blocks(1.2));
        let tail = rms(&left[blocks(1.0) * BLOCK..]);
        let (left, _, _) = run(&mut processor, &midi([0xB0, 121, 0]), blocks(2.5));
        let released = rms(&left[blocks(2.3) * BLOCK..]);
        plugin.deactivate(processor.stop_processing());
        assert!(
            released < tail * 0.01,
            "CC 121 releases: {released} vs {tail}"
        );
        tail
    };
    // pressed after the key went up, the sostenuto catches nothing
    assert!((held / up - 1.0).abs() < 1e-3, "{held} vs {up}");
    // 1 s after the release the caught key is about 26 dB above the damped one
    assert!(caught > up * 10.0, "{caught} vs {up}");
}

/// T-010 D4: CC 67 makes a strike quieter by *Soft pedal depth*.
#[test]
fn soft_pedal_lowers_the_strike_by_its_depth() {
    let level = |before: &[EventBuffer]| {
        let (_entry, mut plugin) = load();
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        for events in before {
            run(&mut processor, events, 1);
        }
        let (left, right, _) = run(&mut processor, &note_on(60, 0.6), blocks(0.1));
        plugin.deactivate(processor.stop_processing());
        let e: f64 = left
            .iter()
            .chain(&right)
            .map(|&x| f64::from(x).powi(2))
            .sum();
        10.0 * e.log10()
    };
    let up = level(&[]);
    let down = level(&[midi([0xB0, 67, 127])]);
    let deeper = level(&[parameter(16, 9.0), midi([0xB0, 67, 127])]);
    eprintln!(
        "soft: −{:.2} dB, depth 9: −{:.2} dB",
        up - down,
        up - deeper
    );
    // T-010 D4 / T-109: coherent 0.1 s strike-level table matches rendered drop within 0.5 dB
    // even with T-062/T-109 fast components at depth 9.
    assert!(
        (up - down - 3.0).abs() < 0.5,
        "depth 3: {:.2} dB",
        up - down
    );
    assert!(
        (up - deeper - 9.0).abs() < 0.5,
        "depth 9: {:.2} dB",
        up - deeper
    );
}

/// Renders 0.3 s after one note-on event.
fn render_note(events: &EventBuffer) -> (Vec<f32>, Vec<f32>) {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let (l, r, _) = run(&mut processor, events, blocks(0.3));
    plugin.deactivate(processor.stop_processing());
    (l, r)
}

#[test]
fn midi_note_on_equals_clap_note_on() {
    let (ml, mr) = render_note(&midi([0x90, 60, 102]));
    let (cl, cr) = render_note(&note_on(60, 102.0 / 127.0));
    assert!(peak(&ml) > 0.01);
    let diff = ml
        .iter()
        .zip(&cl)
        .chain(mr.iter().zip(&cr))
        .fold(0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(diff <= 1e-6 * peak(&ml), "MIDI vs CLAP note-on: {diff}");
}

#[test]
fn all_sound_off_silences() {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &note_on(48, 1.0), 10);
    let (left, _, status) = run(&mut processor, &midi([0xB0, 120, 0]), 2);
    assert_eq!(peak(&left[BLOCK..]), 0.0, "CC 120: silence at once");
    assert_eq!(status, ProcessStatus::Sleep);
    plugin.deactivate(processor.stop_processing());
}

/// T-119: All Notes Off (CC 123) and the mode messages that imply it (CC 124-127) release the
/// keys exactly like note-offs; a sustain pedal that is down keeps them ringing.
#[test]
fn all_notes_off_releases_the_keys_and_leaves_the_pedal() {
    let render = |pedal: bool, release: &EventBuffer| {
        let (_entry, mut plugin) = load();
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
        if pedal {
            run(&mut processor, &midi([0xB0, 64, 127]), 1);
        }
        run(&mut processor, &note_on(60, 0.8), blocks(0.2));
        let (left, _, _) = run(&mut processor, release, blocks(1.2));
        plugin.deactivate(processor.stop_processing());
        left
    };
    let mut off = EventBuffer::with_capacity(1);
    off.push(&MidiEvent::new(10, 0, [0x80, 60, 0]));
    for pedal in [false, true] {
        let expected = render(pedal, &off);
        for cc in 123..=127 {
            let left = render(pedal, &midi([0xB0, cc, 0]));
            assert!(left == expected, "CC {cc}, pedal {pedal}: not a note-off");
        }
        let tail = rms(&expected[blocks(1.0) * BLOCK..]);
        assert_eq!(tail > 1e-3, pedal, "pedal {pedal}: tail {tail}");
    }
}

/// T-119: CC 88 carries the low seven bits of the next note's velocity on its channel.
#[test]
fn high_resolution_velocity_prefix_refines_the_next_strike_only() {
    let strike = |events: &[[u8; 3]]| {
        let mut buffer = EventBuffer::with_capacity(4);
        for &data in events {
            buffer.push(&MidiEvent::new(10, 0, data));
        }
        render_note(&buffer).0
    };
    let on = [0x90, 60, 64];
    let plain = strike(&[on]);
    let fine = strike(&[[0xB0, 88, 64], on]);
    let clap = render_note(&note_on(60, 64.5 / 127.0)).0;
    let diff = fine
        .iter()
        .zip(&clap)
        .fold(0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(
        diff <= 1e-6 * peak(&clap),
        "64.5/127 as CLAP plays it: {diff}"
    );
    assert!(rms(&fine) > rms(&plain));
    // a zero prefix, another channel's, or one the last note used up changes nothing
    assert!(strike(&[[0xB0, 88, 0], on]) == plain);
    assert!(strike(&[[0xB1, 88, 64], on]) == plain);
    assert!(strike(&[[0xB0, 88, 64], [0x80, 72, 0], on]) == plain);
    // Review L1: CC 121 (Reset All Controllers) and CC 120 (All Sound Off) clear pending CC 88.
    assert!(strike(&[[0xB0, 88, 64], [0xB0, 121, 0], on]) == plain);
    assert!(strike(&[[0xB0, 88, 64], [0xB0, 120, 0], on]) == plain);
}

/// T-119: the host must not cut the ringing. The tail is infinite whenever the plugin is
/// active; that the sound has ended is reported by the process status.
#[test]
fn reports_an_infinite_tail_and_sleeps_when_the_sound_has_ended() {
    use clack_extensions::tail::{PluginTail, TailLength};
    let (_entry, mut plugin) = load();
    let tail = plugin
        .plugin_handle()
        .get_extension::<PluginTail>()
        .expect("tail extension");
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    // a host may ask only once, before the first note
    assert_eq!(tail.get(&processor.plugin_handle()), TailLength::Infinite);
    run(&mut processor, &note_on(60, 0.8), blocks(0.2));
    let (left, _, status) = run(&mut processor, &note_off(60), 2);
    assert!(peak(&left) > 0.0);
    assert_eq!(status, ProcessStatus::Continue);
    assert_eq!(tail.get(&processor.plugin_handle()), TailLength::Infinite);
    let mut left = Vec::new();
    for _ in 0..60 {
        let (l, _, status) = run(&mut processor, &EventBuffer::new(), blocks(0.5));
        left = l;
        if status == ProcessStatus::Sleep {
            break;
        }
    }
    let (_, _, status) = run(&mut processor, &EventBuffer::new(), 1);
    assert_eq!(status, ProcessStatus::Sleep, "still {} loud", peak(&left));
    assert_eq!(tail.get(&processor.plugin_handle()), TailLength::Infinite);
    plugin.deactivate(processor.stop_processing());
}

#[test]
fn plays_at_other_rates() {
    for rate in [44_100.0, 96_000.0] {
        let (_entry, mut plugin) = load();
        let processor = plugin.activate(|_, _| HostAudio, config(rate)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        let mut chord = note_on(21, 1.0);
        chord.push(&NoteOnEvent::new(
            20,
            Pckn::new(0u16, 0u16, 108u16, Match::All),
            1.0,
        ));
        let (left, right, _) = run(&mut processor, &chord, 100);
        assert!(
            left.iter().chain(&right).all(|s| s.is_finite()),
            "{rate} Hz"
        );
        assert!(peak(&left) > 1e-3, "{rate} Hz: sounds");
        plugin.deactivate(processor.stop_processing());
    }
}

fn parameter(id: u32, value: f64) -> EventBuffer {
    let mut events = EventBuffer::new();
    events.push(&ParamValueEvent::new(
        0,
        ClapId::new(id),
        Pckn::match_all(),
        value,
    ));
    events
}

#[test]
fn parameters_have_stable_host_metadata() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&handle), 34);
    let mut info = ParamInfoBuffer::new();
    for (index, id, name, min, max, default) in [
        (1, 2, b"String sustain".as_slice(), 0.25, 4.0, 1.0),
        (2, 3, b"A4".as_slice(), 415.0, 466.0, 440.0),
        (8, 9, b"Hardest touch".as_slice(), 64.0, 127.0, 127.0), // T-050
        (10, 11, b"Brightness".as_slice(), -6.0, 6.0, 0.0),      // T-047 D3
        (11, 12, b"Release".as_slice(), 0.25, 4.0, 1.0),
        (12, 13, b"Hammer contact".as_slice(), 0.5, 2.0, 1.0),
        (13, 14, b"Half-pedal start".as_slice(), 0.0, 100.0, 35.0), // T-010 D1
        (14, 15, b"Half-pedal end".as_slice(), 0.0, 100.0, 65.0),
        (15, 16, b"Soft pedal depth".as_slice(), 0.0, 12.0, 3.0), // T-010 D4
        (
            16,
            PARAM_SYMPATHETIC,
            b"Sympathetic resonance".as_slice(),
            0.0,
            200.0,
            100.0,
        ),
        (
            17,
            PARAM_RELEASE_NOISE,
            b"Key release noise".as_slice(),
            0.0,
            200.0,
            100.0,
        ),
        (
            18,
            PARAM_PEDAL_NOISE,
            b"Pedal noise".as_slice(),
            0.0,
            200.0,
            100.0,
        ),
    ] {
        let info = params.get_info(&handle, index, &mut info).unwrap();
        if matches!(
            id,
            PARAM_SYMPATHETIC | PARAM_RELEASE_NOISE | PARAM_PEDAL_NOISE
        ) {
            assert_eq!(info.module, b"Resonance & noises");
        }
        assert_eq!(info.id, ClapId::new(id));
        assert_eq!(info.name, name);
        assert_eq!(info.flags, ParamInfoFlags::IS_AUTOMATABLE);
        assert_eq!(
            (info.min_value, info.max_value, info.default_value),
            (min, max, default)
        );
    }
}

fn automated_note(id: u32, value: f64, key: u16) -> Vec<f32> {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &note_on(key, 0.8), blocks(0.1));
    run(&mut processor, &parameter(id, value), 1);
    instruments_plugin::testing::settle_last_instance();
    let samples = run(&mut processor, &EventBuffer::new(), blocks(1.0)).0;
    plugin.deactivate(processor.stop_processing());
    samples
}

fn struck_after(id: u32, value: f64, velocity: f64, key: u16) -> Vec<f32> {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &parameter(id, value), 1);
    let samples = run(&mut processor, &note_on(key, velocity), blocks(0.3)).0;
    plugin.deactivate(processor.stop_processing());
    samples
}

/// T-050 D2: a lower *Hardest touch* (id 9) makes the same input velocity strike harder; at
/// input velocity ≥ H the strike is the loudest.
#[test]
fn hardest_touch_strikes_a_soft_note_harder() {
    let default = rms(&struck_after(9, 127.0, 0.4, 60));
    let compressed = rms(&struck_after(9, 64.0, 0.4, 60));
    assert!(compressed > 1.5 * default, "{compressed} vs {default}");
    let loudest = rms(&struck_after(9, 127.0, 1.0, 60));
    let saturated = rms(&struck_after(9, 64.0, 0.6, 60));
    assert!(
        (saturated / loudest - 1.0).abs() < 1e-3,
        "{saturated} vs {loudest}"
    );
}

#[test]
fn host_sustain_automation_lengthens_a_held_tail() {
    let original = automated_note(2, 1.0, 60);
    let longer = automated_note(2, 4.0, 60);
    let tail = blocks(0.9) * BLOCK;
    assert!(rms(&longer[tail..]) > 1.25 * rms(&original[tail..]));
}

fn pitch(samples: &[f32], bins: std::ops::Range<i32>) -> f64 {
    let window = &samples[..16_384];
    bins.map(|bin| {
        let hz = f64::from(bin) / 10.0;
        let step = hz * std::f64::consts::TAU / 48_000.0;
        let (re, im) = window
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(re, im), (i, &v)| {
                let phase = i as f64;
                let hann = 0.5 - 0.5 * (phase * std::f64::consts::TAU / window.len() as f64).cos();
                let (sin, cos) = (phase * step).sin_cos();
                let v = f64::from(v) * hann;
                (re + v * cos, im + v * sin)
            });
        (hz, re.hypot(im))
    })
    .max_by(|a, b| a.1.total_cmp(&b.1))
    .unwrap()
    .0
}

#[test]
fn host_a4_automation_changes_a_struck_keys_pitch() {
    let original = pitch(&automated_note(3, 440.0, 69), 4250..4800);
    let tuned = pitch(&automated_note(3, 466.0, 69), 4250..4800);
    assert!(
        (tuned / original - 466.0 / 440.0).abs() < 0.002,
        "{original} Hz -> {tuned} Hz"
    );
}

#[test]
fn parameter_text_uses_stable_units_and_clamps_input() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let mut buffer = [0; 32];
    for (id, value, text, high, max) in [
        (1, 0.0, c"0.0 dB", c"20 dB", 6.0),
        (2, 1.0, c"1.00 ×", c"20 ×", 4.0),
        (3, 440.0, c"440.00 Hz", c"480 Hz", 466.0),
    ] {
        let id = ClapId::new(id);
        assert_eq!(
            params
                .value_to_text(&handle, id, value, &mut buffer)
                .unwrap(),
            text.to_bytes()
        );
        assert_eq!(params.text_to_value(&handle, id, text), Some(value));
        assert_eq!(params.text_to_value(&handle, id, high), Some(max));
        assert_eq!(params.text_to_value(&handle, id, c"NaN"), None);
    }
    assert_eq!(
        params.text_to_value(&handle, ClapId::new(3), c" 445 "),
        Some(445.0)
    );
}

#[test]
fn state_v4_round_trips_and_v1_v2_v3_still_load() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let params = handle.get_extension::<PluginParams>().unwrap();

    let mut initial = Vec::new();
    state.save(&handle, &mut initial).unwrap();
    assert_eq!(&initial[..11], b"INST\x01\x05piano");
    assert_eq!(
        &common::piano_payload(&initial)[..3],
        &[4, 3, 0],
        "state version and section count"
    );
    let model =
        instruments_params::Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&initial), &[])
            .unwrap()
            .model
            .unwrap();
    let manifest = instruments_plugin::model::model().unwrap().manifest();
    assert_eq!(model.name, manifest.name);
    assert_eq!(model.version, manifest.model_version);
    let mut inactive = plugin.inactive_plugin_handle().unwrap();
    let mut output = EventBuffer::new();
    for (id, value) in [
        (1, -7.0),
        (2, 2.5),
        (3, 450.0),
        (PARAM_SYMPATHETIC, 175.0),
        (PARAM_RELEASE_NOISE, 50.0),
        (PARAM_PEDAL_NOISE, 125.0),
    ] {
        params.flush(
            &mut inactive,
            &parameter(id, value).as_input(),
            &mut output.as_output(),
        );
    }
    let handle = plugin.plugin_handle();
    let mut saved = Vec::new();
    state.save(&handle, &mut saved).unwrap();
    state.load(&handle, &mut initial.as_slice()).unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    for (id, value) in [
        (1, -7.0),
        (2, 2.5),
        (3, 450.0),
        (PARAM_SYMPATHETIC, 175.0),
        (PARAM_RELEASE_NOISE, 50.0),
        (PARAM_PEDAL_NOISE, 125.0),
    ] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }

    let mut foreign = b"INST\x01\x05organ".to_vec();
    foreign.extend_from_slice(&initial[11..]);
    for mut invalid in [foreign.as_slice(), &initial[..10]] {
        assert!(state.load(&handle, &mut invalid).is_err());
        assert_eq!(params.get_value(&handle, ClapId::new(1)), Some(-7.0));
    }
    state.load(&handle, &mut &initial[11..]).unwrap();
    assert_eq!(
        params.get_value(&handle, ClapId::new(1)),
        Some(f64::from(instruments_piano::params::GAIN_DEFAULT_DB))
    );

    let mut legacy_v4 =
        instruments_params::Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&saved), &[])
            .unwrap();
    legacy_v4.params.retain(|&(id, _)| {
        !matches!(
            id,
            PARAM_SYMPATHETIC | PARAM_RELEASE_NOISE | PARAM_PEDAL_NOISE
        )
    });
    state
        .load(
            &handle,
            &mut legacy_v4.to_state(EDIT_LIMITS).unwrap().as_slice(),
        )
        .unwrap();
    for id in [PARAM_SYMPATHETIC, PARAM_RELEASE_NOISE, PARAM_PEDAL_NOISE] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(100.0));
    }

    let mut v1 = vec![1];
    v1.extend_from_slice(&(-3.0f32).to_le_bytes());
    state.load(&handle, &mut v1.as_slice()).unwrap();
    for (id, value) in [(1, -3.0), (2, 1.0), (3, 440.0), (PARAM_SYMPATHETIC, 100.0)] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }
    let mut v2 = vec![2];
    for value in [-12.5f32, 2.0, 450.0] {
        v2.extend(value.to_le_bytes());
    }
    state.load(&handle, &mut v2.as_slice()).unwrap();
    for (id, value) in [(1, -12.5), (2, 2.0), (3, 450.0), (PARAM_SYMPATHETIC, 100.0)] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }
    let mut v3 = vec![3, 1, 0];
    v3.extend(3u32.to_le_bytes());
    v3.extend(415.0f32.to_le_bytes());
    state.load(&handle, &mut v3.as_slice()).unwrap();
    let gain = f64::from(instruments_piano::params::GAIN_DEFAULT_DB);
    for (id, value) in [(1, gain), (2, 1.0), (3, 415.0), (PARAM_SYMPATHETIC, 100.0)] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }
    assert!(state.load(&handle, &mut &saved[..saved.len() - 1]).is_err());
    saved.push(0);
    assert!(state.load(&handle, &mut saved.as_slice()).is_err());
    assert!(state.load(&handle, &mut [9u8, 0, 0].as_slice()).is_err());
    assert!(state.load(&handle, &mut [2u8, 0, 0].as_slice()).is_err());
}

#[test]
fn targeted_choke_leaves_the_other_key_ringing() {
    use clack_host::events::event_types::NoteChokeEvent;

    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let mut notes = note_on(60, 0.8);
    notes.push(&NoteOnEvent::new(
        10,
        Pckn::new(0u16, 0u16, 64u16, 42u32),
        0.8,
    ));
    run(&mut processor, &notes, 2);

    let mut choke = EventBuffer::new();
    choke.push(&NoteChokeEvent::new(
        0,
        Pckn::new(0u16, 0u16, Match::All, 42u32),
    ));
    assert!(peak(&run(&mut processor, &choke, 1).0) > 0.0);

    plugin.deactivate(processor.stop_processing());
}

#[test]
fn zero_velocity_clap_note_on_starts_the_engine() {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();

    let (left, _, _) = run(&mut processor, &note_on(60, 0.0), 1);
    assert!(peak(&left) > 0.0);

    plugin.deactivate(processor.stop_processing());
}

#[test]
fn wildcard_note_off_releases_matching_keys_without_cutting_the_tail() {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &note_on(60, 0.8), 2);

    let mut release = EventBuffer::new();
    release.push(&NoteOffEvent::new(
        0,
        Pckn::new(0u16, 0u16, Match::All, Match::All),
        0.0,
    ));
    assert!(peak(&run(&mut processor, &release, 1).0) > 0.0);

    plugin.deactivate(processor.stop_processing());
}

#[test]
fn overlapping_same_key_addresses_release_independently() {
    use clack_host::events::event_types::NoteChokeEvent;

    fn render(release_first: bool, choke: bool) -> (Vec<f32>, Vec<f32>) {
        let (_entry, mut plugin) = load();
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        let first = Pckn::new(0u16, 0u16, 60u16, 7u32);
        let second = Pckn::new(0u16, 0u16, 60u16, 8u32);
        let mut strikes = EventBuffer::new();
        strikes.push(&NoteOnEvent::new(0, first, 0.8));
        strikes.push(&NoteOnEvent::new(10, second, 0.7));
        run(&mut processor, &strikes, 2);

        let mut release = EventBuffer::new();
        if release_first {
            if choke {
                release.push(&NoteChokeEvent::new(0, second));
            } else {
                release.push(&NoteOffEvent::new(0, second, 0.0));
            }
        }
        let held = run(&mut processor, &release, 10).0;
        let mut last_release = EventBuffer::new();
        last_release.push(&NoteOffEvent::new(0, first, 0.0));
        let tail = run(&mut processor, &last_release, 10).0;
        plugin.deactivate(processor.stop_processing());
        (held, tail)
    }

    let both_held = render(false, false);
    for choke in [false, true] {
        let (held, tail) = render(true, choke);
        assert!(peak(&held) > 0.0);
        assert_eq!(held, both_held.0, "the other address keeps the damper up");
        assert_ne!(tail, both_held.1, "the last release applies damping");
    }
}

#[test]
fn factory_preset_loads_through_clap_and_matches_state_load() {
    use clack_extensions::preset_discovery::prelude::*;

    let (entry, mut plugin) = load();
    assert_eq!(
        entry
            .get_factory::<PresetDiscoveryFactory>()
            .unwrap()
            .provider_count(),
        6 // one per instrument
    );
    let handle = plugin.plugin_handle();
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let state = handle.get_extension::<PluginState>().unwrap();

    presets
        .load_from_location(&handle, Location::Plugin, Some(c"baroque-pitch"))
        .unwrap();
    let gain = f64::from(instruments_piano::params::GAIN_DEFAULT_DB);
    for (id, value) in [(1, gain), (2, 1.0), (3, 415.0)] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }
    let mut from_preset = Vec::new();
    state.save(&handle, &mut from_preset).unwrap();

    let mut equivalent = vec![3, 1, 0];
    equivalent.extend(3u32.to_le_bytes());
    equivalent.extend(415.0f32.to_le_bytes());
    presets
        .load_from_location(&handle, Location::Plugin, Some(c"long-sustain"))
        .unwrap();
    state.load(&handle, &mut equivalent.as_slice()).unwrap();
    let mut from_state = Vec::new();
    state.save(&handle, &mut from_state).unwrap();
    assert_eq!(from_preset, from_state);
    assert!(
        presets
            .load_from_location(&handle, Location::Plugin, Some(c"missing"))
            .is_err()
    );
    assert_eq!(params.get_value(&handle, ClapId::new(3)), Some(415.0));
    plugin.access_handler(|host| {
        assert_eq!(host.value_rescans.get(), 3);
        assert_eq!(
            *host.loaded_keys.borrow(),
            [
                Some(c"baroque-pitch".to_owned()),
                Some(c"long-sustain".to_owned()),
            ]
        );
        assert_eq!(host.load_errors.get(), 1);
    });
}

#[test]
fn mismatched_model_loads_parameters_and_logs_once() {
    use clack_extensions::log::LogSeverity;
    use instruments_params::{ModelId, Snapshot};

    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let saved = Snapshot {
        transpose: 0,
        midi: None,
        params: vec![(3, 415.0)],
        model: Some(ModelId {
            name: "another-piano".into(),
            version: "older-version".into(),
        }),
        theme: instruments_params::Theme::System,
        editor_size: None,
        tuning: None,
        notes: Vec::new(),
        strings: Vec::new(),
    }
    .to_state(EDIT_LIMITS)
    .unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    assert_eq!(params.get_value(&handle, ClapId::new(3)), Some(415.0));
    plugin.access_shared_handler(|host| {
        let logs = host.logs.lock().unwrap();
        assert_eq!(logs.len(), 1, "{logs:?}");
        let (severity, message) = &logs[0];
        assert_eq!(*severity, LogSeverity::Warning);
        assert!(message.contains("another-piano") && message.contains("older-version"));
        assert!(message.contains("salamander-c5"));
        assert_eq!(message.lines().count(), 1);
    });
}

#[test]
fn discovery_reports_loadable_factory_and_file_presets() {
    use std::ffi::{CStr, CString};

    use clack_extensions::preset_discovery::prelude::*;

    #[derive(Default)]
    struct Indexer {
        factory_locations: usize,
        file_type_declared: bool,
    }

    impl IndexerImpl for Indexer {
        fn declare_filetype(&mut self, file_type: FileType) -> Result<(), HostError> {
            self.file_type_declared = file_type.file_extension == Some(c"inpiano");
            Ok(())
        }

        fn declare_location(&mut self, location: LocationInfo) -> Result<(), HostError> {
            if location.location == Location::Plugin {
                assert!(location.flags.contains(Flags::IS_FACTORY_CONTENT));
                self.factory_locations += 1;
            } else {
                assert!(location.flags.contains(Flags::IS_USER_CONTENT));
            }
            Ok(())
        }

        fn declare_soundpack(&mut self, _: Soundpack) -> Result<(), HostError> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct Receiver {
        presets: Vec<(CString, Option<CString>)>,
        matching_ids: usize,
        errors: usize,
    }

    impl MetadataReceiverImpl for Receiver {
        fn on_error(&mut self, _: i32, _: Option<&CStr>) {
            self.errors += 1;
        }

        fn begin_preset(
            &mut self,
            name: Option<&CStr>,
            load_key: Option<&CStr>,
        ) -> Result<(), HostError> {
            self.presets
                .push((name.unwrap().to_owned(), load_key.map(CStr::to_owned)));
            Ok(())
        }

        fn add_plugin_id(&mut self, id: UniversalPluginId) {
            assert_eq!(
                id,
                UniversalPluginId::clap(c"org.mathstruct.instruments.piano")
            );
            self.matching_ids += 1;
        }

        fn set_soundpack_id(&mut self, _: &CStr) {}
        fn set_flags(&mut self, _: Flags) {}
        fn add_creator(&mut self, _: &CStr) {}
        fn set_description(&mut self, _: &CStr) {}
        fn set_timestamps(&mut self, _: Option<Timestamp>, _: Option<Timestamp>) {}
        fn add_feature(&mut self, _: &CStr) {}
        fn add_extra_info(&mut self, _: &CStr, _: &CStr) {}
    }

    let (entry, mut plugin) = load();
    let factory = entry.get_factory::<PresetDiscoveryFactory>().unwrap();
    let descriptor = factory.provider_descriptors().next().unwrap();
    let info = HostInfo::new("instruments-test", "", "", "").unwrap();
    let mut provider =
        Provider::instantiate(Indexer::default(), &entry, descriptor.id().unwrap(), &info).unwrap();
    assert_eq!(provider.indexer().factory_locations, 1);
    assert!(provider.indexer().file_type_declared);

    let mut receiver = Receiver::default();
    provider.get_metadata(Location::Plugin, &mut receiver);
    assert_eq!(
        receiver.presets,
        [
            (c"Default".to_owned(), Some(c"default".to_owned())),
            (
                c"Baroque pitch".to_owned(),
                Some(c"baroque-pitch".to_owned())
            ),
            (c"Long sustain".to_owned(), Some(c"long-sustain".to_owned())),
            (
                c"Werckmeister III".to_owned(),
                Some(c"werckmeister-iii".to_owned())
            ),
        ]
    );

    let path = CString::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../piano/presets/long-sustain.inpiano"
    ))
    .unwrap();
    let file = Location::File { path: &path };
    provider.get_metadata(file, &mut receiver);
    assert_eq!(receiver.presets[4], (c"Long sustain".to_owned(), None));
    assert_eq!(receiver.matching_ids, 5);
    assert_eq!(receiver.errors, 0);

    let handle = plugin.plugin_handle();
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    let params = handle.get_extension::<PluginParams>().unwrap();
    presets.load_from_location(&handle, file, None).unwrap();
    assert_eq!(params.get_value(&handle, ClapId::new(2)), Some(4.0));
    plugin.access_handler(|host| assert_eq!(*host.loaded_keys.borrow(), [None]));
}

#[test]
fn host_temperament_automation_retunes_a_held_note() {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let empty = EventBuffer::new();
    run(&mut processor, &note_on(60, 0.8), blocks(0.08));
    let before = pitch(&run(&mut processor, &empty, 256).0, 2570..2670);
    // Fractional automation is rounded on the audio thread to Werckmeister III (index 3).
    run(&mut processor, &parameter(7, 2.6), 1);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(10));
        let after = pitch(&run(&mut processor, &empty, 256).0, 2570..2670);
        let cents = 1200.0 * (after / before).log2();
        if (cents - 11.7).abs() < 1.0 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{before} Hz -> {after} Hz ({cents} cents)"
        );
    }
    plugin.deactivate(processor.stop_processing());
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.get_value(&handle, ClapId::new(7)), Some(3.0));
}

#[test]
fn stepped_clap_metadata_labels_and_inactive_host_rounding() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let mut info = ParamInfoBuffer::new();
    let mut text = [0; 64];
    for (id, max, default, label) in [
        (5, 2.0, 0.0, c"Scala"), // T-049 D4
        (7, 6.0, 0.0, c"Young (1799)"),
        (8, 11.0, 0.0, c"B"),
        (10, 1.0, 1.0, c"On"), // MTS-ESP, T-049 D4
    ] {
        let info = params.get_info(&handle, id - 1, &mut info).unwrap();
        assert_eq!(info.id, ClapId::new(id));
        assert!(
            info.flags
                .contains(ParamInfoFlags::IS_STEPPED | ParamInfoFlags::IS_ENUM)
        );
        assert_eq!(
            (info.min_value, info.max_value, info.default_value),
            (0.0, max, default)
        );
        let id = ClapId::new(id);
        assert_eq!(
            params
                .value_to_text(&handle, id, max - 0.25, &mut text)
                .unwrap(),
            label.to_bytes()
        );
        assert_eq!(params.text_to_value(&handle, id, label), Some(max));
        assert_eq!(params.text_to_value(&handle, id, c"1"), None);
    }
    params.flush(
        &mut plugin.inactive_plugin_handle().unwrap(),
        &parameter(8, 1.6).as_input(),
        &mut EventBuffer::new().as_output(),
    );
    assert_eq!(
        params.get_value(&plugin.plugin_handle(), ClapId::new(8)),
        Some(2.0)
    );
}

#[test]
fn new_parameters_round_trip_through_state_and_preset() {
    use clack_extensions::preset_discovery::prelude::*;
    use instruments_params::Snapshot;

    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let state = handle.get_extension::<PluginState>().unwrap();
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    let snapshot = Snapshot {
        transpose: 0,
        midi: None,
        params: vec![
            (4, -30.0),
            (5, 0.8),
            (6, 125.0),
            (7, 2.7),
            (8, 5.6),
            (9, 70.0),
            (PARAM_SYMPATHETIC, 175.0),
        ],
        model: None,
        theme: instruments_params::Theme::System,
        editor_size: None,
        tuning: None,
        notes: Vec::new(),
        strings: Vec::new(),
    };
    state
        .load(
            &handle,
            &mut snapshot.to_state(EDIT_LIMITS).unwrap().as_slice(),
        )
        .unwrap();
    let mut saved = Vec::new();
    state.save(&handle, &mut saved).unwrap();
    let (mut round_trip, metadata) = Snapshot::from_preset(
        instruments_piano::PRESET_FORMAT,
        EDIT_LIMITS,
        include_str!("../../piano/presets/default.inpiano"),
        instruments_plugin::testing::NOTE_FIELDS,
        instruments_plugin::testing::STRING_FIELDS,
    )
    .unwrap();
    round_trip.params = Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&saved), &[])
        .unwrap()
        .params;
    let preset = round_trip
        .to_preset(
            instruments_piano::PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata,
            instruments_params::ParamTable::new(&[]),
            instruments_plugin::testing::NOTE_FIELDS,
            instruments_plugin::testing::STRING_FIELDS,
        )
        .unwrap();
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("t018-round-trip-{}.inpiano", std::process::id()));
    std::fs::write(&path, preset).unwrap();
    let clap_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    presets
        .load_from_location(&handle, Location::Plugin, Some(c"default"))
        .unwrap();
    assert_eq!(
        params.get_value(&handle, ClapId::new(PARAM_SYMPATHETIC)),
        Some(100.0)
    );
    let loaded = presets.load_from_location(&handle, Location::File { path: &clap_path }, None);
    std::fs::remove_file(path).unwrap();
    loaded.unwrap();
    for (id, value) in [
        (4, -30.0),
        (5, 1.0),
        (6, 125.0),
        (7, 3.0),
        (8, 6.0),
        (9, 70.0),
        (PARAM_SYMPATHETIC, 175.0),
    ] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }
}

#[test]
fn project_theme_loads_saves_and_survives_preset_loads() {
    use clack_extensions::preset_discovery::prelude::*;
    use instruments_params::{Snapshot, Theme};

    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let preset = handle.get_extension::<PluginPresetLoad>().unwrap();
    let saved_theme = || {
        let mut bytes = Vec::new();
        state.save(&handle, &mut bytes).unwrap();
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&bytes), &[])
            .unwrap()
            .theme
    };

    for theme in [Theme::Light, Theme::Dark] {
        let bytes = Snapshot {
            transpose: 0,
            midi: None,
            params: vec![],
            model: None,
            theme,
            editor_size: None,
            tuning: None,
            notes: Vec::new(),
            strings: Vec::new(),
        }
        .to_state(EDIT_LIMITS)
        .unwrap();
        state.load(&handle, &mut bytes.as_slice()).unwrap();
        assert_eq!(saved_theme(), theme);
        preset
            .load_from_location(&handle, Location::Plugin, Some(c"default"))
            .unwrap();
        assert_eq!(saved_theme(), theme);
    }

    state.load(&handle, &mut [3, 0, 0].as_slice()).unwrap();
    assert_eq!(saved_theme(), Theme::System);
}

/// T-045: the editor is resizable within its limits, a size set before the window exists is
/// kept, and the size lives in the project state but not in presets.
#[test]
fn editor_size_is_resizable_kept_in_the_project_and_not_in_presets() {
    use clack_extensions::gui::{AspectRatioStrategy, GuiSize, PluginGui};
    use clack_extensions::preset_discovery::prelude::*;
    use instruments_params::Snapshot;

    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let gui = handle.get_extension::<PluginGui>().unwrap();
    let state = handle.get_extension::<PluginState>().unwrap();
    let preset = handle.get_extension::<PluginPresetLoad>().unwrap();
    let saved_size = || {
        let mut bytes = Vec::new();
        state.save(&handle, &mut bytes).unwrap();
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&bytes), &[])
            .unwrap()
            .editor_size
    };
    let size = |width, height| GuiSize { width, height };
    let get = || {
        let size = gui.get_size(&handle).unwrap();
        (size.width, size.height)
    };

    assert!(gui.can_resize(&handle));
    let hints = gui.get_resize_hints(&handle).unwrap();
    assert!(hints.can_resize_horizontally && hints.can_resize_vertically);
    assert!(matches!(hints.strategy, AspectRatioStrategy::Disregard));
    assert_eq!(get(), (720, 400));
    assert_eq!(saved_size(), None);

    let adjusted = gui.adjust_size(&handle, size(100, 100_000)).unwrap();
    assert_eq!((adjusted.width, adjusted.height), (480, 1600));
    let adjusted = gui.adjust_size(&handle, size(1100, 600)).unwrap();
    assert_eq!((adjusted.width, adjusted.height), (1100, 600));

    // Before `set_parent` there is no window; the size is kept for when it opens.
    gui.set_size(&handle, size(1100, 600)).unwrap();
    assert_eq!(get(), (1100, 600));
    assert_eq!(saved_size(), Some([1100, 600]));
    gui.set_size(&handle, size(10, 10)).unwrap();
    assert_eq!(get(), (480, 360));

    if !cfg!(target_os = "macos") {
        // Host units are physical pixels: at scale 2 the logical size doubles.
        gui.set_scale(&handle, 2.0).unwrap();
        assert_eq!(get(), (960, 720));
        gui.set_size(&handle, size(1001, 801)).unwrap();
        assert_eq!(get(), (1001, 801));
        assert_eq!(saved_size(), Some([501, 401]));
        gui.set_scale(&handle, 1.0).unwrap();
    }

    gui.set_size(&handle, size(1100, 600)).unwrap();
    preset
        .load_from_location(&handle, Location::Plugin, Some(c"default"))
        .unwrap();
    assert_eq!(
        saved_size(),
        Some([1100, 600]),
        "a preset keeps the editor size"
    );

    // Loading a project restores its size, or the default when it keeps none.
    let project = |editor_size| {
        Snapshot {
            transpose: 0,
            midi: None,
            params: vec![],
            model: None,
            theme: instruments_params::Theme::System,
            editor_size,
            tuning: None,
            notes: Vec::new(),
            strings: Vec::new(),
        }
        .to_state(EDIT_LIMITS)
        .unwrap()
    };
    state
        .load(&handle, &mut project(Some([900, 500])).as_slice())
        .unwrap();
    assert_eq!(get(), (900, 500));
    state.load(&handle, &mut project(None).as_slice()).unwrap();
    assert_eq!((get(), saved_size()), ((720, 400), None));
    state
        .load(&handle, &mut project(Some([1, 9000])).as_slice())
        .unwrap();
    assert_eq!(
        get(),
        (480, 1600),
        "a size outside the limits loads clamped"
    );
}

/// T-048: the MAESTRO velocity preset (CC BY-NC-SA, outside the plugin) parses, names the
/// compiled-in model, and loads from a file through `preset-load` with its value in range.
#[test]
fn maestro_velocity_preset_loads_from_file() {
    use clack_extensions::preset_discovery::prelude::*;
    use instruments_params::Snapshot;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../presets/maestro/maestro-velocity.inpiano");
    let text = std::fs::read_to_string(&path).unwrap();
    let (snapshot, _) = Snapshot::from_preset(
        instruments_piano::PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        instruments_plugin::testing::NOTE_FIELDS,
        instruments_plugin::testing::STRING_FIELDS,
    )
    .unwrap();
    let (default, _) = Snapshot::from_preset(
        instruments_piano::PRESET_FORMAT,
        EDIT_LIMITS,
        include_str!("../../piano/presets/default.inpiano"),
        instruments_plugin::testing::NOTE_FIELDS,
        instruments_plugin::testing::STRING_FIELDS,
    )
    .unwrap();
    assert_eq!(
        snapshot.model, default.model,
        "the preset names another model"
    );
    let &(_, curve) = snapshot.params.iter().find(|(id, _)| *id == 4).unwrap();
    assert!(
        (-100.0..=100.0).contains(&curve),
        "Velocity curve {curve} out of range"
    );
    // T-050: the preset also holds the Hardest touch
    let &(_, hardest) = snapshot
        .params
        .iter()
        .find(|(id, _)| *id == 9)
        .expect("the preset holds Hardest touch (id 9)");
    assert!(
        (64.0..=127.0).contains(&hardest),
        "Hardest touch {hardest} out of range"
    );

    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    let clap_path = std::ffi::CString::new(path.canonicalize().unwrap().to_str().unwrap()).unwrap();
    presets
        .load_from_location(&handle, Location::File { path: &clap_path }, None)
        .unwrap();
    assert_eq!(
        params.get_value(&handle, ClapId::new(4)),
        Some(f64::from(curve))
    );
    assert_eq!(
        params.get_value(&handle, ClapId::new(9)),
        Some(f64::from(hardest))
    );
}

#[test]
fn sympathetic_automation_changes_the_pedalled_sound() {
    fn render(amount: f64) -> (Vec<f32>, Vec<f32>) {
        let (_entry, mut plugin) = load();
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
        run(&mut processor, &midi([0xB0, 64, 127]), 1);
        let prefix = run(&mut processor, &note_on(60, 0.8), 4).0;
        let mut events = note_off(60);
        events.push(&ParamValueEvent::new(
            23,
            ClapId::new(PARAM_SYMPATHETIC),
            Pckn::match_all(),
            amount,
        ));
        let tail = run(&mut processor, &events, blocks(0.5)).0;
        plugin.deactivate(processor.stop_processing());
        (prefix, tail)
    }

    let (prefix, off) = render(0.0);
    let (default_prefix, normal) = render(100.0);
    let (max_prefix, strong) = render(200.0);
    assert_eq!(prefix, default_prefix);
    assert_eq!(prefix, max_prefix);
    assert_eq!(&off[..23], &normal[..23]);
    assert_eq!(&off[..23], &strong[..23]);
    let difference = |signal: &[f32]| {
        rms(&signal
            .iter()
            .zip(&off)
            .map(|(a, b)| a - b)
            .collect::<Vec<_>>())
    };
    assert!(difference(&normal) > 1e-3 * rms(&off));
    assert!(difference(&strong) > difference(&normal));
}

#[test]
fn mechanical_noise_automation_applies_at_the_event_sample() {
    let run_release = |amount| {
        let (_entry, mut plugin) = load();
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        run(&mut processor, &note_on(100, 0.8), blocks(0.6));
        let mut events = note_off(100);
        events.push(&ParamValueEvent::new(
            23,
            ClapId::new(PARAM_RELEASE_NOISE),
            Pckn::match_all(),
            amount,
        ));
        let tail = run(&mut processor, &events, blocks(0.1)).0;
        plugin.deactivate(processor.stop_processing());
        tail
    };

    let muted = run_release(0.0);
    let audible = run_release(100.0);
    assert_eq!(muted[..23], audible[..23]);
    assert_ne!(muted[23..], audible[23..]);

    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
    let (silent, _, status) = run(&mut processor, &midi([0xB0, 64, 127]), 1);
    assert_eq!(peak(&silent), 0.0);
    assert_eq!(status, ProcessStatus::Sleep);
    let mut events = EventBuffer::new();
    events.push(&ParamValueEvent::new(
        23,
        ClapId::new(PARAM_PEDAL_NOISE),
        Pckn::match_all(),
        100.0,
    ));
    events.push(&MidiEvent::new(23, 0, [0xB0, 64, 0]));
    let (out, _, _) = run(&mut processor, &events, blocks(0.1));
    assert_eq!(peak(&out[..23]), 0.0);
    assert!(peak(&out[23..]) > 0.0);
    plugin.deactivate(processor.stop_processing());
}

#[test]
fn noise_parameters_have_stable_host_metadata() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&handle), 34);
    let mut buffer = ParamInfoBuffer::new();
    for (index, id, name) in [
        (17, PARAM_RELEASE_NOISE, b"Key release noise".as_slice()),
        (18, PARAM_PEDAL_NOISE, b"Pedal noise".as_slice()),
    ] {
        let info = params.get_info(&handle, index, &mut buffer).unwrap();
        assert_eq!(info.id, ClapId::new(id));
        assert_eq!(info.name, name);
        assert_eq!(info.module, b"Resonance & noises");
        assert_eq!(info.flags, ParamInfoFlags::IS_AUTOMATABLE);
        assert_eq!(
            (info.min_value, info.max_value, info.default_value),
            (0.0, 200.0, 100.0)
        );
    }
}

#[test]
fn noise_parameters_round_trip_and_older_states_default_to_100_percent() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let params = handle.get_extension::<PluginParams>().unwrap();
    for id in [PARAM_RELEASE_NOISE, PARAM_PEDAL_NOISE] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(100.0));
    }

    let mut inactive = plugin.inactive_plugin_handle().unwrap();
    let mut output = EventBuffer::new();
    for (id, value) in [
        (PARAM_SYMPATHETIC, 175.0),
        (PARAM_RELEASE_NOISE, 25.0),
        (PARAM_PEDAL_NOISE, 180.0),
    ] {
        params.flush(
            &mut inactive,
            &parameter(id, value).as_input(),
            &mut output.as_output(),
        );
    }
    let handle = plugin.plugin_handle();
    let mut saved = Vec::new();
    state.save(&handle, &mut saved).unwrap();
    let mut defaults = Vec::new();
    {
        let (_e2, mut fresh) = load();
        let h2 = fresh.plugin_handle();
        h2.get_extension::<PluginState>()
            .unwrap()
            .save(&h2, &mut defaults)
            .unwrap();
    }
    state.load(&handle, &mut defaults.as_slice()).unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    for (id, value) in [
        (PARAM_SYMPATHETIC, 175.0),
        (PARAM_RELEASE_NOISE, 25.0),
        (PARAM_PEDAL_NOISE, 180.0),
    ] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }

    let mut v4 =
        instruments_params::Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&saved), &[])
            .unwrap();
    v4.params
        .retain(|&(id, _)| id != PARAM_RELEASE_NOISE && id != PARAM_PEDAL_NOISE);
    state
        .load(&handle, &mut v4.to_state(EDIT_LIMITS).unwrap().as_slice())
        .unwrap();
    for (id, value) in [
        (PARAM_SYMPATHETIC, 175.0),
        (PARAM_RELEASE_NOISE, 100.0),
        (PARAM_PEDAL_NOISE, 100.0),
    ] {
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(value));
    }

    let mut v1 = vec![1];
    v1.extend_from_slice(&(-3.0f32).to_le_bytes());
    let mut v2 = vec![2];
    for value in [-12.5f32, 2.0, 450.0] {
        v2.extend(value.to_le_bytes());
    }
    let mut v3 = vec![3, 1, 0];
    v3.extend(3u32.to_le_bytes());
    v3.extend(415.0f32.to_le_bytes());
    for legacy in [v1, v2, v3] {
        state.load(&handle, &mut saved.as_slice()).unwrap();
        state.load(&handle, &mut legacy.as_slice()).unwrap();
        for id in [PARAM_RELEASE_NOISE, PARAM_PEDAL_NOISE] {
            assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(100.0));
        }
    }
}

fn root_mean_square_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let d: Vec<f32> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    rms(&d)
}

fn scripted_noise(id: u32, value: f64, steps: &[(EventBuffer, f64)]) -> Vec<Vec<f32>> {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &parameter(id, value), blocks(0.3));
    instruments_plugin::testing::settle_last_instance();
    let out = steps
        .iter()
        .map(|(events, seconds)| run(&mut processor, events, blocks(*seconds)).0)
        .collect();
    plugin.deactivate(processor.stop_processing());
    out
}

fn after_release_noise(percent: f64) -> Vec<f32> {
    let steps = [(note_on(60, 0.8), 0.2), (note_off(60), 0.8)];
    scripted_noise(PARAM_RELEASE_NOISE, percent, &steps).remove(1)
}

#[test]
fn key_release_noise_parameter_scales_the_release_noise() {
    let (zero, normal, double) = (
        after_release_noise(0.0),
        after_release_noise(100.0),
        after_release_noise(200.0),
    );
    let d_normal = root_mean_square_diff(&normal, &zero);
    let d_double = root_mean_square_diff(&double, &zero);
    assert!(
        d_normal > 1e-6,
        "100 % differs audibly from 0 %: {d_normal}"
    );
    assert!(
        d_double > 1.5 * d_normal,
        "200 % is louder: {d_double} vs {d_normal}"
    );
}

fn pedal_only_noise(percent: f64) -> [Vec<f32>; 2] {
    let steps = [(midi([0xB0, 64, 127]), 1.0), (midi([0xB0, 64, 0]), 1.0)];
    let mut out = scripted_noise(PARAM_PEDAL_NOISE, percent, &steps);
    let up = out.pop().unwrap();
    [out.pop().unwrap(), up]
}

#[test]
fn pedal_noise_parameter_scales_pedal_down_and_up_noise() {
    let (zero, normal, double) = (
        pedal_only_noise(0.0),
        pedal_only_noise(100.0),
        pedal_only_noise(200.0),
    );
    for part in 0..2 {
        assert!(peak(&zero[part]) < 1e-9, "part {part}: 0 % is silent");
        let (n, d) = (rms(&normal[part]), rms(&double[part]));
        assert!(n > 1e-7, "part {part}: 100 % sounds: {n}");
        assert!(
            (d / n - 2.0).abs() < 0.2,
            "part {part}: 200 % doubles: {d} vs {n}"
        );
    }
}

#[test]
fn the_two_noise_parameters_are_independent() {
    let steps = [(midi([0xB0, 64, 127]), 1.0)];
    let pedal = scripted_noise(PARAM_RELEASE_NOISE, 0.0, &steps).remove(0);
    assert!(rms(&pedal) > 1e-7, "pedal noise still sounds");

    let steps = [(note_on(60, 0.8), 0.2), (note_off(60), 0.8)];
    let off = scripted_noise(PARAM_PEDAL_NOISE, 0.0, &steps).remove(1);
    let silent_release = scripted_noise(PARAM_RELEASE_NOISE, 0.0, &steps).remove(1);
    assert!(
        root_mean_square_diff(&off, &silent_release) > 1e-6,
        "release noise still sounds"
    );
}

#[test]
fn room_and_strike_variation_have_stable_automatable_host_parameters() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let mut buffer = ParamInfoBuffer::new();
    for (index, id, name, module, min, max, stepped) in [
        (30, 31, b"Room".as_slice(), "Room", 0., 1., true),
        (31, 32, b"Room level".as_slice(), "Room", -24., 12., false),
        (32, 33, b"Room engine".as_slice(), "Quality", 0., 1., true),
        (
            33,
            34,
            b"Strike variation".as_slice(),
            "Resonance & noises",
            0.,
            200.,
            false,
        ), // T-130
    ] {
        let info = params.get_info(&handle, index, &mut buffer).unwrap();
        assert_eq!(info.id, ClapId::new(id));
        assert_eq!(info.name, name);
        assert_eq!(info.module, module.as_bytes());
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
        assert_eq!(info.flags.contains(ParamInfoFlags::IS_STEPPED), stepped);
        assert_eq!(
            (info.min_value, info.max_value, info.default_value),
            (min, max, if id == 34 { 100. } else { 0. })
        );
    }
}

#[test]
fn midi_learn_drives_parameter_and_reports_timestamped_clap_event() {
    use clack_host::events::{Event, spaces::CoreEventSpace};
    use instruments_params::midi_map::{Mapping, Source};
    use instruments_plugin::testing::MidiControls;

    let (_entry, mut plugin) = load();
    let controls = MidiControls::of_last_instance();
    controls.set_project_override(true);
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    controls.learn(PARAM_GAIN);
    let mut out = [[0f32; BLOCK]; 2];
    let mut out_ports = AudioPorts::with_capacity(2, 1);
    let mut process = |processor: &mut StartedPluginAudioProcessor<Host>, data| {
        let mut events = EventBuffer::with_capacity(8);
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(out.iter_mut().map(|b| &mut b[..])),
            latency: 0,
        }]);
        processor
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &midi(data).as_input(),
                &mut events.as_output(),
                None,
                None,
            )
            .unwrap();
        events
    };
    for number in 120..=127 {
        assert_eq!(
            process(&mut processor, [0xb2, number, 127]).iter().count(),
            0
        );
        assert!(controls.poll_learn().is_none());
    }
    process(&mut processor, [0xb2, 11, 0]);
    assert_eq!(controls.poll_learn(), Some((Source::Cc(11), 2)));
    controls.set(PARAM_GAIN, Mapping::new(Source::Cc(11), 2));
    plugin.call_on_main_thread_callback();
    assert_eq!(process(&mut processor, [0xb1, 11, 127]).iter().count(), 0);
    let output = process(&mut processor, [0xb2, 11, 127]);
    let values: Vec<_> = output
        .iter()
        .map(|event| {
            let Some(CoreEventSpace::ParamValue(value)) = event.as_core_event() else {
                panic!("expected only a parameter value event");
            };
            (value.time(), value.param_id(), value.value())
        })
        .collect();
    assert_eq!(values, [(10, Some(ClapId::new(PARAM_GAIN)), 6.0)]);
    plugin.deactivate(processor.stop_processing());
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    assert_eq!(
        params.get_value(&handle, ClapId::new(PARAM_GAIN)),
        Some(6.0)
    );
}

#[test]
fn mapped_sustain_cc_still_holds_the_pedal() {
    use instruments_params::midi_map::{Mapping, Source};
    use instruments_plugin::testing::MidiControls;

    let (_entry, mut plugin) = load();
    let controls = MidiControls::of_last_instance();
    controls.set_project_override(true);
    controls.set(PARAM_GAIN, Mapping::new(Source::Cc(64), 0));
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
    run(&mut processor, &midi([0xb0, 64, 127]), 1);
    run(&mut processor, &note_on(60, 0.8), blocks(0.2));
    run(&mut processor, &note_off(60), blocks(2.0));
    let (left, _, _) = run(&mut processor, &EventBuffer::new(), blocks(0.2));
    assert!(rms(&left) > 10. * tail_after_release(false));
    plugin.deactivate(processor.stop_processing());
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    assert_eq!(
        params.get_value(&handle, ClapId::new(PARAM_GAIN)),
        Some(6.0)
    );
}

#[test]
fn midi_project_override_round_trips_and_ignores_unknown_ids() {
    use instruments_params::{
        Snapshot,
        midi_map::{Mapping, MidiMap, Source},
    };
    use instruments_plugin::testing::MidiControls;

    let (_entry, mut plugin) = load();
    let controls = MidiControls::of_last_instance();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let valid = Mapping::new(Source::Cc(17), 3);
    let mut map = MidiMap::new();
    map.insert(PARAM_GAIN, valid);
    map.insert(1000, valid);
    let base = Snapshot {
        params: vec![(PARAM_GAIN, -6.0)],
        ..Snapshot::default()
    };
    let snapshot = Snapshot {
        midi: Some(map),
        ..base.clone()
    };
    state
        .load(
            &handle,
            &mut snapshot.to_state(EDIT_LIMITS).unwrap().as_slice(),
        )
        .unwrap();

    let save = || {
        let mut bytes = Vec::new();
        state.save(&handle, &mut bytes).unwrap();
        Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&bytes), &[]).unwrap()
    };
    let expected = MidiMap::from([(PARAM_GAIN, valid)]);
    let restored = save();
    assert_eq!(restored.midi, Some(expected.clone()));
    assert!(restored.params.contains(&(PARAM_GAIN, -6.0)));
    controls.set_project_override(false);
    assert_eq!(save().midi, None);
    let encoded = restored.to_state(EDIT_LIMITS).unwrap();
    state.load(&handle, &mut encoded.as_slice()).unwrap();
    assert_eq!(save().midi, Some(expected));
    state
        .load(&handle, &mut base.to_state(EDIT_LIMITS).unwrap().as_slice())
        .unwrap();
    assert_eq!(save().midi, None);
}

/// T-143: with *Invert*, CC 64 = 0 is down and 127 up, a pedal that has not moved is up, and
/// turning a resting pedal round takes effect in the next block.
#[test]
fn inverted_sustain_pedal() {
    use instruments_params::midi_map::Pedal;
    use instruments_plugin::testing::MidiControls;

    let tail = |inverted: bool, before: Option<u8>, turn: Option<bool>| {
        let (_entry, mut plugin) = load();
        let controls = MidiControls::of_last_instance();
        controls.set_pedal_inverted(Pedal::Sustain, inverted);
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
        if let Some(value) = before {
            run(&mut processor, &midi([0xB0, 64, value]), 1);
        }
        if let Some(inverted) = turn {
            controls.set_pedal_inverted(Pedal::Sustain, inverted);
        }
        run(&mut processor, &note_on(60, 0.8), blocks(0.2));
        let (left, _, _) = run(&mut processor, &note_off(60), blocks(1.2));
        plugin.deactivate(processor.stop_processing());
        rms(&left[blocks(1.0) * BLOCK..])
    };
    let up = tail(false, None, None);
    let down = tail(false, Some(127), None);
    assert!(down > 10.0 * up, "{down} vs {up}");
    assert_eq!(tail(true, None, None), up);
    assert_eq!(tail(true, Some(127), None), up);
    assert_eq!(tail(true, Some(0), None), down);
    assert_eq!(tail(true, Some(27), None), tail(false, Some(100), None));
    let turned = tail(false, Some(127), Some(true));
    assert!((turned / up - 1.0).abs() < 1e-2, "{turned} vs {up}");
}

#[test]
fn reset_lifts_an_inverted_pedal() {
    use instruments_params::midi_map::Pedal;
    use instruments_plugin::testing::MidiControls;

    for cc in [120, 121] {
        let (_entry, mut plugin) = load();
        MidiControls::of_last_instance().set_pedal_inverted(Pedal::Sustain, true);
        let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        run(&mut processor, &parameter(PARAM_PEDAL_NOISE, 0.0), 1);
        run(&mut processor, &midi([0xB0, 64, 0]), 1);
        run(&mut processor, &midi([0xB0, cc, 0]), 1);
        run(&mut processor, &note_on(60, 0.8), blocks(0.2));
        let (left, _, _) = run(&mut processor, &note_off(60), blocks(2.5));
        let released = rms(&left[blocks(2.3) * BLOCK..]);
        plugin.deactivate(processor.stop_processing());
        assert!(released < 1e-5, "CC {cc}: {released}");
    }
}
