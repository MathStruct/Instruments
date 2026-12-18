//! Spec-driven tests of the format-v7 *physical* piano engine (`model = "physical"`).
//!
//! Written from the specification and the public API only, without a physical engine to run
//! against: it has not been compiled or executed. Numerical margins that the specification does
//! not fix (loudness ratios, decay ratios, the worker's latency bound) are choices of this file.

use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{
    NoteEdits, NoteField, PedalSettings, Pedals, PhysicalModelData, Settings, SettingsRequests,
};
use instruments_piano::model_file::{EventKind, FIRST_MIDI, KEYS, PianoGolden, PianoModelV8};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const RATE: f64 = 48_000.0;
const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];

type Stereo = [Vec<f32>; 2];

// ---------------------------------------------------------------------------------------------
// Model and engines
// ---------------------------------------------------------------------------------------------

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn model_dir() -> PathBuf {
    repo_dir("models/piano/salamander-c5-physical/2026-12-10")
}

fn model() -> &'static (PianoModelV8, PianoGolden) {
    static M: OnceLock<(PianoModelV8, PianoGolden)> = OnceLock::new();
    M.get_or_init(|| {
        let m = PianoModelV8::load(&model_dir()).expect("committed physical model loads");
        let g = PianoGolden::load(&model_dir(), &m).expect("golden vectors load");
        (m, g)
    })
}

/// The complete engine with default settings.
fn engine(rate: f64) -> PianoEngine {
    let mut e = PianoEngine::new(&model().0).expect("engine");
    e.prepare(rate, 512);
    e
}

/// Strings and soundboard only: no knock and no mechanical noises.
fn string_model() -> PhysicalModelData {
    let mut m = PhysicalModelData::new(&model().0).expect("engine layout");
    m.attack = None;
    m.noises = None;
    m
}

fn string_engine(rate: f64) -> PianoEngine {
    let mut e = PianoEngine::from_physical(string_model());
    e.prepare(rate, 512);
    e
}

/// A string engine activated at the settings `setup` requests (applied during `activate`).
fn configured(rate: f64, setup: impl FnOnce(&SettingsRequests)) -> PianoEngine {
    let requests = Arc::new(SettingsRequests::default());
    setup(&requests);
    let mut e = string_engine(rate);
    e.activate(rate, requests).expect("activate");
    e
}

// ---------------------------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------------------------

fn note_on(key: u8, midi_velocity: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: midi_velocity / 127.0,
    }
}

fn note_off(key: u8) -> Event {
    Event::NoteOff { key }
}

fn samples(rate: f64, seconds: f64) -> usize {
    (rate * seconds).round() as usize
}

/// Renders `len` samples in blocks of `block`, applying events (sorted by sample) exactly at
/// their samples; everything on the "audio thread" runs with allocation forbidden.
fn render_with(
    e: &mut PianoEngine,
    block: usize,
    len: usize,
    events: &[(usize, Event)],
    segmented: bool,
) -> Stereo {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let mut next = 0;
    let mut pos = 0;
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        assert_no_alloc(|| {
            if segmented {
                e.begin_block();
            }
            while next < events.len() && events[next].0 < end {
                let at = events[next].0.max(start);
                if segmented {
                    e.render_segment(&mut left[start..at], &mut right[start..at]);
                } else {
                    e.render(&mut left[start..at], &mut right[start..at]);
                }
                e.event(events[next].1);
                start = at;
                next += 1;
            }
            if segmented {
                e.render_segment(&mut left[start..end], &mut right[start..end]);
            } else {
                e.render(&mut left[start..end], &mut right[start..end]);
            }
        });
        pos = end;
    }
    [left, right]
}

fn render(e: &mut PianoEngine, len: usize, events: &[(usize, Event)]) -> Stereo {
    render_with(e, 256, len, events, false)
}

// ---------------------------------------------------------------------------------------------
// Measurements
// ---------------------------------------------------------------------------------------------

fn peak(x: &Stereo) -> f32 {
    x.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

fn assert_finite(x: &Stereo, what: &str) {
    assert!(
        x.iter().flatten().all(|v| v.is_finite()),
        "{what}: non-finite sample"
    );
}

fn window(x: &Stereo, rate: f64, from_s: f64, to_s: f64) -> Stereo {
    let (a, b) = (samples(rate, from_s), samples(rate, to_s));
    [x[0][a..b].to_vec(), x[1][a..b].to_vec()]
}

fn rms(x: &Stereo, rate: f64, from_s: f64, to_s: f64) -> f64 {
    let w = window(x, rate, from_s, to_s);
    let sum: f64 = w.iter().flatten().map(|&v| f64::from(v).powi(2)).sum();
    (sum / (2 * w[0].len()) as f64).sqrt()
}

fn difference(a: &Stereo, b: &Stereo) -> Stereo {
    [0, 1].map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| x - y).collect())
}

/// Largest sample difference of the two, relative to the peak of `want`.
fn rel_error(got: &Stereo, want: &Stereo) -> f32 {
    assert_eq!(got[0].len(), want[0].len());
    let pk = peak(want);
    assert!(pk > 0.0, "reference is silent");
    peak(&difference(got, want)) / pk
}

fn assert_close(got: &Stereo, want: &Stereo, tolerance: f32, what: &str) {
    assert_finite(got, what);
    let err = rel_error(got, want);
    assert!(
        err <= tolerance,
        "{what}: relative error {err:e} > {tolerance:e}"
    );
}

fn max_step(x: &Stereo) -> f32 {
    x.iter()
        .flat_map(|ch| ch.windows(2).map(|w| (w[1] - w[0]).abs()))
        .fold(0.0, f32::max)
}

fn hann(x: &[f32]) -> Vec<f64> {
    let n = x.len() as f64;
    x.iter()
        .enumerate()
        .map(|(i, &v)| f64::from(v) * (0.5 - 0.5 * (2.0 * PI * i as f64 / n).cos()))
        .collect()
}

/// Goertzel: magnitude of the (already windowed) signal at `hz`.
fn magnitude(x: &[f64], rate: f64, hz: f64) -> f64 {
    let k = 2.0 * (2.0 * PI * hz / rate).cos();
    let (mut s1, mut s2) = (0.0, 0.0);
    for &v in x {
        let s0 = v + k * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    (s1 * s1 + s2 * s2 - k * s1 * s2).max(0.0).sqrt()
}

/// Frequency of the strongest spectral peak within `range` cents of `centre` Hz.
fn peak_hz(x: &[f32], rate: f64, centre: f64, range: i32) -> f64 {
    let w = hann(x);
    let at = |cents: f64| magnitude(&w, rate, centre * 2f64.powf(cents / 1200.0));
    let best = (-range..=range)
        .map(|c| (f64::from(c), at(f64::from(c))))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .expect("non-empty search range")
        .0;
    let (mut lo, mut hi) = (best - 1.0, best + 1.0);
    for _ in 0..30 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if at(a) < at(b) {
            lo = a;
        } else {
            hi = b;
        }
    }
    centre * 2f64.powf(0.5 * (lo + hi) / 1200.0)
}

fn cents(from_hz: f64, to_hz: f64) -> f64 {
    1200.0 * (to_hz / from_hz).log2()
}

/// In-place radix-2 FFT; the length is a power of two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-2.0 * PI / len as f64).sin_cos();
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for a in start..start + len / 2 {
                let b = a + len / 2;
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
}

/// Power-weighted spectral centroid (20 Hz to 16 kHz) of both channels over a time window.
fn centroid(x: &Stereo, rate: f64, from_s: f64, to_s: f64) -> f64 {
    let (mut weighted, mut total) = (0.0, 0.0);
    for channel in window(x, rate, from_s, to_s) {
        let mut re = hann(&channel);
        re.resize(re.len().next_power_of_two(), 0.0);
        let n = re.len();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        for k in 1..n / 2 {
            let hz = k as f64 * rate / n as f64;
            if (20.0..=16_000.0).contains(&hz) {
                let p = re[k] * re[k] + im[k] * im[k];
                weighted += hz * p;
                total += p;
            }
        }
    }
    assert!(total > 0.0, "centroid of silence");
    weighted / total
}

fn key_index(midi: u8) -> usize {
    usize::from(midi - FIRST_MIDI)
}

fn undamped(e: &PianoEngine, midi: u8) -> bool {
    e.key_states().nth(key_index(midi)).expect("key").undamped
}

fn sounding_keys(e: &PianoEngine) -> Vec<usize> {
    e.key_states()
        .enumerate()
        .filter_map(|(k, s)| s.sounding.then_some(k))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// 1. Golden vectors
// ---------------------------------------------------------------------------------------------

fn golden_events() -> Vec<(usize, Event)> {
    events_from_golden(&model().1)
}

fn events_from_golden(golden: &PianoGolden) -> Vec<(usize, Event)> {
    golden
        .events()
        .iter()
        .map(|g| {
            let ev = match g.kind {
                EventKind::NoteOn => note_on(g.key, g.velocity),
                EventKind::NoteOff => note_off(g.key),
                EventKind::PedalDown => Event::Sustain(1.0),
                EventKind::PedalUp => Event::Sustain(0.0),
                EventKind::SustainTravel => Event::Sustain(g.velocity),
                EventKind::SoftTravel => Event::Soft(g.velocity),
                EventKind::Sostenuto => Event::Sostenuto(g.velocity >= 0.5),
            };
            (g.sample as usize, ev)
        })
        .collect()
}

fn golden_output() -> Stereo {
    stereo_from_golden(&model().1)
}

fn stereo_from_golden(golden: &PianoGolden) -> Stereo {
    let out = golden.output();
    assert_eq!(out.shape()[1], 2);
    let n = out.shape()[0];
    [0, 1].map(|ch| (0..n).map(|t| out.at(&[t, ch])).collect())
}

fn check_golden(block: usize, segmented: bool) {
    let spec = model().1.spec();
    let want = golden_output();
    let mut e = engine(f64::from(spec.rate_hz));
    assert_eq!(e.sympathetic_amount(), 1.0);
    assert_eq!(e.release_noise_amount(), 1.0);
    assert_eq!(e.pedal_noise_amount(), 1.0);
    e.set_pedal_settings(PedalSettings::default());
    let got = render_with(&mut e, block, want[0].len(), &golden_events(), segmented);
    assert_close(
        &got,
        &want,
        spec.max_abs_error_rel_peak as f32,
        &format!("golden, block {block}, segmented {segmented}"),
    );
}

#[test]
fn golden_spec_is_the_committed_one() {
    let (m, golden) = model();
    let spec = golden.spec();
    assert_eq!(spec.rate_hz, 48_000);
    assert_eq!(spec.block_sizes, [1, 64, 513]);
    assert!(spec.max_abs_error_rel_peak <= 1e-4);
    assert_eq!(golden.events().len(), 27);
    assert_eq!(golden_output()[0].len(), 96_000);
    assert!(PianoEngine::new(m).expect("engine").modes() > 0);
}

#[test]
fn golden_block_1() {
    check_golden(1, false);
}

#[test]
fn golden_block_64() {
    check_golden(64, false);
}

#[test]
fn golden_block_513() {
    check_golden(513, false);
}

#[test]
fn golden_through_begin_block_and_render_segment() {
    check_golden(64, true);
}

// ---------------------------------------------------------------------------------------------
// 2. Block-size independence
// ---------------------------------------------------------------------------------------------

#[test]
fn output_does_not_depend_on_the_block_size() {
    let events = [
        (0, note_on(48, 90.0)),
        (0, note_on(52, 80.0)),
        (0, note_on(55, 70.0)),
        (100, note_on(60, 100.0)),
        (160, note_on(60, 110.0)), // re-strike during contact
        (1500, Event::Sustain(0.5)),
        (2000, Event::Sostenuto(true)),
        (2500, note_off(48)),
        (2500, note_off(60)),
        (3500, Event::Soft(1.0)),
        (3600, note_on(69, 90.0)),
        (5000, Event::Sustain(0.0)),
        (6500, Event::Sostenuto(false)),
    ];
    let len = 8000;
    let want = render_with(&mut engine(RATE), 1, len, &events, false);
    assert_finite(&want, "block 1");
    for block in [13, 64, 513] {
        let got = render_with(&mut engine(RATE), block, len, &events, false);
        assert_close(&got, &want, 1e-4, &format!("block {block}"));
    }
}

// ---------------------------------------------------------------------------------------------
// 3. Sample rates, A0 precision and passivity
// ---------------------------------------------------------------------------------------------

#[test]
fn a0_keeps_its_pitch_at_every_rate_and_decays_over_20_seconds() {
    let mut pitches = Vec::new();
    for rate in RATES {
        let seconds = if rate == RATE { 20.0 } else { 2.0 };
        let mut e = string_engine(rate);
        assert_eq!(e.sample_rate(), rate);
        e.set_sympathetic_amount(0.0);
        let out = render(&mut e, samples(rate, seconds), &[(0, note_on(21, 100.0))]);
        assert_finite(&out, "A0");
        assert!(peak(&out) > 0.0, "A0 is silent at {rate}");
        let w = window(&out, rate, 0.3, 2.0);
        pitches.push(peak_hz(&w[0], rate, 27.24, 40));

        if rate == RATE {
            let levels: Vec<f64> = (0..4)
                .map(|i| rms(&out, rate, 5.0 * f64::from(i), 5.0 * f64::from(i + 1)))
                .collect();
            assert!(
                levels.windows(2).all(|w| w[1] < w[0]),
                "no decay: {levels:?}"
            );
            assert!(rms(&out, rate, 19.0, 20.0) < 0.5 * rms(&out, rate, 0.0, 1.0));
        } else {
            assert!(rms(&out, rate, 1.5, 2.0) < rms(&out, rate, 0.0, 0.5));
        }
    }
    for &f in &pitches {
        assert!(cents(27.24, f).abs() < 35.0, "A0 at {f} Hz");
        assert!(
            cents(pitches[1], f).abs() <= 2.0,
            "A0 pitch depends on the rate: {pitches:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 4. Passivity under stress
// ---------------------------------------------------------------------------------------------

fn all_keys_forte() -> Vec<(usize, Event)> {
    let mut events = vec![(0, Event::Sustain(1.0))];
    events.extend((0..KEYS).map(|k| (0, note_on(FIRST_MIDI + k as u8, 127.0))));
    events
}

fn check_stress(mut e: PianoEngine, rate: f64, what: &str) {
    let single = peak(&render(
        &mut string_engine(rate),
        samples(rate, 0.1),
        &[(0, note_on(60, 127.0))],
    ));
    let out = render(&mut e, samples(rate, 0.8), &all_keys_forte());
    assert_finite(&out, what);
    assert!(peak(&out) > 0.0, "{what}: silent");
    assert!(
        peak(&out) < 200.0 * single,
        "{what}: peak {} against single note {single}",
        peak(&out)
    );
    // Low coupled board modes (45.5 Hz) build up over 0.1–0.3 s before decaying.
    let (early, late) = (rms(&out, rate, 0.1, 0.3), rms(&out, rate, 0.6, 0.8));
    assert!(late < early, "{what}: late {late} >= early {early}");
}

#[test]
fn all_88_keys_stay_bounded_at_44100() {
    check_stress(engine(44_100.0), 44_100.0, "88 keys, 44.1 kHz");
}

#[test]
fn all_88_keys_stay_bounded_at_48000() {
    check_stress(engine(48_000.0), 48_000.0, "88 keys, 48 kHz");
}

#[test]
fn all_88_keys_stay_bounded_at_96000() {
    check_stress(engine(96_000.0), 96_000.0, "88 keys, 96 kHz");
}

#[test]
fn extreme_sustain_and_release_stay_bounded() {
    for v in [0.25, 4.0] {
        let e = configured(44_100.0, |r| r.set_sustain(v));
        check_stress(e, 44_100.0, &format!("sustain {v}"));
        let e = configured(44_100.0, |r| r.set_release(v));
        check_stress(e, 44_100.0, &format!("release {v}"));
    }
}

#[test]
fn extreme_brightness_and_contact_stay_bounded() {
    for v in [-6.0, 6.0] {
        let e = configured(44_100.0, |r| r.set_brightness(v));
        check_stress(e, 44_100.0, &format!("brightness {v}"));
    }
    for v in [0.5, 2.0] {
        let e = configured(44_100.0, |r| r.set_contact(v));
        check_stress(e, 44_100.0, &format!("contact {v}"));
    }
}

// ---------------------------------------------------------------------------------------------
// 5. Coupled nonlinear hammer
// ---------------------------------------------------------------------------------------------

#[test]
fn harder_strikes_are_louder_and_brighter() {
    for key in [60, 84] {
        let strike = |velocity| {
            render(
                &mut string_engine(RATE),
                samples(RATE, 0.3),
                &[(0, note_on(key, velocity))],
            )
        };
        let (soft, loud) = (strike(30.0), strike(120.0));
        assert!(
            peak(&window(&loud, RATE, 0.0, 0.05)) > peak(&window(&soft, RATE, 0.0, 0.05)),
            "key {key}: peak"
        );
        let (cs, cl) = (
            centroid(&soft, RATE, 0.05, 0.3),
            centroid(&loud, RATE, 0.05, 0.3),
        );
        assert!(cl > cs, "key {key}: centroid {cl} <= {cs}");
    }
}

#[test]
fn restrikes_are_distinct_and_continuous() {
    let len = samples(RATE, 0.3);
    let single = render(&mut string_engine(RATE), len, &[(0, note_on(60, 90.0))]);
    // 60 samples: hammer still in contact. 2400 samples: free vibration.
    for at in [60, 2400] {
        let events = [(0, note_on(60, 90.0)), (at, note_on(60, 90.0))];
        let double = render(&mut string_engine(RATE), len, &events);
        assert_finite(&double, "re-strike");
        assert!(
            rel_error(&double, &single) > 1e-2,
            "re-strike at {at} ignored"
        );
        // A hammer starts without force: a state reset would break these samples.
        let pk = peak(&single);
        for c in 0..2 {
            for i in 0..=at {
                assert!(
                    (double[c][i] - single[c][i]).abs() <= 0.02 * pk,
                    "discontinuity at sample {i}, re-strike at {at}"
                );
            }
        }
        assert!(
            max_step(&double) <= 3.0 * max_step(&single),
            "click at {at}"
        );
    }
}

#[test]
fn simultaneous_chord_does_not_depend_on_key_order() {
    let len = samples(RATE, 0.3);
    let chord = |keys: [u8; 4]| {
        let events = keys.map(|k| (0, note_on(k, 110.0)));
        render(&mut string_engine(RATE), len, &events)
    };
    let up = chord([48, 52, 55, 60]);
    let down = chord([60, 55, 52, 48]);
    assert_close(&down, &up, 1e-4, "chord order");
}

// ---------------------------------------------------------------------------------------------
// 6. Una corda
// ---------------------------------------------------------------------------------------------

fn soft_strike(key: u8, soft: f32, seconds: f64) -> Stereo {
    render(
        &mut string_engine(RATE),
        samples(RATE, seconds),
        &[(0, Event::Soft(soft)), (0, note_on(key, 90.0))],
    )
}

#[test]
fn una_corda_is_quieter_and_rings_differently() {
    for key in [60, 69] {
        let open = soft_strike(key, 0.0, 2.0);
        let corda = soft_strike(key, 1.0, 2.0);
        assert_finite(&corda, "una corda");
        let (eo, ec) = (rms(&open, RATE, 0.0, 0.2), rms(&corda, RATE, 0.0, 0.2));
        let db = 20.0 * (eo / ec).log10();
        assert!(db > 0.5, "key {key}: only {db} dB quieter");
        let ratio_open = rms(&open, RATE, 1.5, 2.0) / eo;
        let ratio_corda = rms(&corda, RATE, 1.5, 2.0) / ec;
        let darker = centroid(&corda, RATE, 0.05, 0.3) < centroid(&open, RATE, 0.05, 0.3);
        assert!(
            ratio_corda > ratio_open || darker,
            "key {key}: no aftersound ({ratio_corda} vs {ratio_open}) and not darker"
        );
    }
}

#[test]
fn una_corda_travel_is_continuous() {
    let level = |soft| rms(&soft_strike(60, soft, 0.2), RATE, 0.0, 0.2);
    let (open, half, full) = (level(0.0), level(0.5), level(1.0));
    assert!(full < half && half < open, "{full} < {half} < {open}");
}

#[test]
fn una_corda_is_latched_at_the_strike() {
    let len = samples(RATE, 0.3);
    for at in [0, 30, 4800] {
        let run = |soft| {
            let events = [(0, note_on(60, 90.0)), (at, Event::Soft(soft))];
            render(&mut string_engine(RATE), len, &events)
        };
        assert_eq!(
            run(1.0),
            run(0.0),
            "soft pedal at {at} changed a struck note"
        );
    }
}

#[test]
fn soft_depth_setting_does_not_affect_physical_una_corda() {
    let run = |soft_depth_db| {
        let mut e = string_engine(RATE);
        e.set_pedal_settings(PedalSettings {
            soft_depth_db,
            ..PedalSettings::default()
        });
        let events = [(0, Event::Soft(1.0)), (0, note_on(60, 90.0))];
        render(&mut e, samples(RATE, 0.3), &events)
    };
    assert_eq!(run(3.0), run(12.0));
}

// ---------------------------------------------------------------------------------------------
// 7. Pedals, sympathetic resonance, activity
// ---------------------------------------------------------------------------------------------

#[test]
fn half_pedal_decays_between_up_and_down() {
    let level = |travel| {
        let mut e = string_engine(RATE);
        e.set_sympathetic_amount(0.0);
        let events = [
            (0, Event::Sustain(travel)),
            (0, note_on(60, 90.0)),
            (samples(RATE, 0.2), note_off(60)),
        ];
        let out = render(&mut e, samples(RATE, 0.7), &events);
        assert_finite(&out, "half pedal");
        rms(&out, RATE, 0.4, 0.7)
    };
    let (up, half, down) = (level(0.0), level(0.5), level(1.0));
    assert!(half > 1.05 * up, "half {half} vs up {up}");
    assert!(down > 1.05 * half, "down {down} vs half {half}");
}

/// A note held against the same note released at 0.1 s, release noise off.
fn held_and_released(key: u8) -> (Stereo, Stereo, PianoEngine) {
    let len = samples(RATE, 0.8);
    let at = samples(RATE, 0.1);
    let mut h = string_engine(RATE);
    let held = render(&mut h, len, &[(0, note_on(key, 90.0))]);
    let mut r = string_engine(RATE);
    r.set_release_noise_amount(0.0);
    let released = render(&mut r, len, &[(0, note_on(key, 90.0)), (at, note_off(key))]);
    (held, released, r)
}

#[test]
fn treble_from_f_sharp_6_has_no_dampers() {
    for key in [90, 91, 108] {
        let (held, released, e) = held_and_released(key);
        assert_close(&released, &held, 1e-4, &format!("undamped key {key}"));
        assert!(undamped(&e, key), "key {key}");
    }
    // The last damped key below the boundary (T-039 fitted damper rate ~2.7 1/s at F6).
    let (held, released, e) = held_and_released(89);
    assert!(!undamped(&e, 89));
    assert!(rms(&released, RATE, 0.4, 0.8) < 0.8 * rms(&held, RATE, 0.4, 0.8));
}

fn pedal_run(events: &[(usize, Event)]) -> (Stereo, PianoEngine) {
    let mut e = string_engine(RATE);
    e.set_sympathetic_amount(0.0);
    let out = render(&mut e, samples(RATE, 0.8), events);
    assert_finite(&out, "pedal run");
    (out, e)
}

#[test]
fn sostenuto_holds_a_caught_key_until_released() {
    let (on, off) = (samples(RATE, 0.05), samples(RATE, 0.1));
    let (held, _) = pedal_run(&[(0, note_on(60, 90.0))]);
    let (caught, e) = pedal_run(&[
        (0, note_on(60, 90.0)),
        (on, Event::Sostenuto(true)),
        (off, note_off(60)),
    ]);
    assert!(undamped(&e, 60));
    assert!(e.pedals().sostenuto);
    assert_close(&caught, &held, 1e-4, "caught key");

    let (lifted, e) = pedal_run(&[
        (0, note_on(60, 90.0)),
        (on, Event::Sostenuto(true)),
        (off, note_off(60)),
        (samples(RATE, 0.2), Event::Sostenuto(false)),
    ]);
    assert!(!undamped(&e, 60));
    // C4 T-039 fitted damped T60 is ~1.5 s; check decay 0.3–0.6 s after lift.
    assert!(rms(&lifted, RATE, 0.5, 0.8) < 0.5 * rms(&held, RATE, 0.5, 0.8));
}

#[test]
fn sostenuto_ignores_keys_struck_later_or_held_only_by_sustain() {
    let off = samples(RATE, 0.1);
    let (held, _) = pedal_run(&[(0, note_on(60, 90.0))]);

    let (later, e) = pedal_run(&[
        (0, Event::Sostenuto(true)),
        (0, note_on(60, 90.0)),
        (off, note_off(60)),
    ]);
    assert!(!undamped(&e, 60), "caught a key struck after the pedal");
    assert!(rms(&later, RATE, 0.3, 0.5) < 0.5 * rms(&held, RATE, 0.3, 0.5));

    let (sustained, e) = pedal_run(&[
        (0, Event::Sustain(1.0)),
        (0, note_on(60, 90.0)),
        (samples(RATE, 0.05), note_off(60)),
        (off, Event::Sostenuto(true)),
        (samples(RATE, 0.15), Event::Sustain(0.0)),
    ]);
    assert!(!undamped(&e, 60), "caught a key held only by sustain");
    assert!(rms(&sustained, RATE, 0.35, 0.5) < 0.5 * rms(&held, RATE, 0.35, 0.5));
}

#[test]
fn open_strings_resonate_sympathetically() {
    let run = |amount| {
        let mut e = string_engine(RATE);
        e.set_sympathetic_amount(amount);
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(48, 110.0)),
            (samples(RATE, 0.1), note_off(48)),
            (samples(RATE, 0.8), Event::Sustain(0.0)),
        ];
        let out = render(&mut e, samples(RATE, 1.0), &events);
        assert_finite(&out, "sympathetic");
        out
    };
    let (with, without) = (run(1.0), run(0.0));
    let diff = difference(&with, &without);
    assert!(rms(&diff, RATE, 0.3, 0.8) > 1e-3 * rms(&without, RATE, 0.3, 0.8));

    // C4 and G4: partials of C3 which un-struck strings pick up.
    let d = hann(&window(&diff, RATE, 0.3, 0.8)[0]);
    let w = hann(&window(&without, RATE, 0.3, 0.8)[0]);
    let relative = [261.63, 392.0].map(|centre| {
        let strongest = |x: &[f64]| {
            (-30..=30)
                .map(|c| magnitude(x, RATE, centre * 2f64.powf(f64::from(c) / 1200.0)))
                .fold(0.0, f64::max)
        };
        strongest(&d) / strongest(&w)
    });
    assert!(relative.iter().any(|&r| r > 1e-3), "{relative:?}");
}

#[test]
fn only_struck_keys_report_sounding() {
    let mut e = string_engine(RATE);
    assert!(!e.is_active());
    assert_eq!(e.key_states().len(), KEYS);
    let events = [(0, Event::Sustain(1.0)), (0, note_on(48, 110.0))];
    render(&mut e, samples(RATE, 0.3), &events);
    assert!(e.is_active());
    assert!(e.active_keys() >= 1);
    assert_eq!(sounding_keys(&e), [key_index(48)]);
    let held: Vec<bool> = e.key_states().map(|s| s.held).collect();
    assert!(
        held.iter()
            .enumerate()
            .all(|(k, &h)| h == (k == key_index(48)))
    );
}

#[test]
fn engine_goes_inactive_only_after_the_sound_has_decayed() {
    let mut e = string_engine(RATE);
    e.set_sympathetic_amount(0.0);
    let first = render(
        &mut e,
        samples(RATE, 0.1),
        &[(0, note_on(84, 90.0)), (samples(RATE, 0.05), note_off(84))],
    );
    assert!(e.is_active(), "inactive while still ringing");
    let mut chunks = 0;
    while e.is_active() && chunks < 60 {
        render(&mut e, samples(RATE, 0.5), &[]);
        chunks += 1;
    }
    assert!(!e.is_active(), "still active after 30 s");
    let tail = render(&mut e, 1024, &[]);
    assert!(peak(&tail) <= 1e-3 * peak(&first));
}

#[test]
fn reset_and_all_notes_off_clear_everything() {
    let events = [
        (0, note_on(48, 100.0)),
        (0, Event::Sustain(1.0)),
        (0, Event::Sostenuto(true)),
        (0, Event::Soft(1.0)),
        (0, note_on(91, 100.0)),
    ];
    for use_reset in [true, false] {
        let mut e = string_engine(RATE);
        render(&mut e, 4800, &events);
        assert_no_alloc(|| {
            if use_reset {
                e.reset();
            } else {
                e.event(Event::AllNotesOff);
            }
        });
        assert!(e.key_states().all(|s| !s.held && !s.sounding));
        assert_eq!(e.pedals(), Pedals::default());
        assert_eq!(e.active_keys(), 0);
        let silence = render(&mut e, 4800, &[]);
        assert!(
            peak(&silence) < 1e-7,
            "reset {use_reset}: {}",
            peak(&silence)
        );

        // No residue colours the next note.
        let next = [(0, note_on(60, 90.0))];
        let again = render(&mut e, 4800, &next);
        let fresh = render(&mut string_engine(RATE), 4800, &next);
        assert_close(&again, &fresh, 1e-4, "note after clearing");
    }
}

// ---------------------------------------------------------------------------------------------
// 8. Controls
// ---------------------------------------------------------------------------------------------

fn pitch_of(mut e: PianoEngine, key: u8, centre: f64) -> f64 {
    let out = render(&mut e, samples(RATE, 1.1), &[(0, note_on(key, 80.0))]);
    assert_finite(&out, "tuning");
    peak_hz(&window(&out, RATE, 0.1, 1.1)[0], RATE, centre, 50)
}

#[test]
fn reference_pitch_and_note_tune_move_the_fundamental() {
    let base = pitch_of(configured(RATE, |r| r.set_a4_hz(440.0)), 60, 261.63);

    let sharp = pitch_of(
        configured(RATE, |r| r.set_a4_hz(445.0)),
        60,
        base * 445.0 / 440.0,
    );
    let moved = cents(base, sharp);
    assert!(
        (moved - cents(440.0, 445.0)).abs() < 5.0,
        "a4: {moved} cents"
    );

    let mut edits = NoteEdits::default();
    assert!(edits.set(60, NoteField::Tune, 100.0));
    let semitone = base * 2f64.powf(1.0 / 12.0);
    let tuned = pitch_of(configured(RATE, |r| r.set_note_edits(&edits)), 60, semitone);
    let moved = cents(base, tuned);
    assert!((moved - 100.0).abs() < 5.0, "note tune: {moved} cents");
}

#[test]
fn stretched_tuning_raises_the_treble_with_more_stretch() {
    let at = |stretch| {
        let mut e = configured(RATE, |r| {
            r.set_tuning(Settings::TUNING_STRETCHED);
            r.set_stretch(stretch);
        });
        let out = render(&mut e, samples(RATE, 0.4), &[(0, note_on(96, 80.0))]);
        peak_hz(&window(&out, RATE, 0.02, 0.4)[0], RATE, 2093.0, 100)
    };
    let (none, double) = (at(0.0), at(200.0));
    assert!(cents(none, double) > 5.0, "{none} Hz -> {double} Hz");
}

#[test]
fn sustain_factor_slows_free_decay() {
    let ratio = |factor| {
        let mut e = configured(RATE, |r| r.set_sustain(factor));
        let out = render(&mut e, samples(RATE, 1.5), &[(0, note_on(60, 90.0))]);
        rms(&out, RATE, 1.1, 1.5) / rms(&out, RATE, 0.05, 0.25)
    };
    let (one, two) = (ratio(1.0), ratio(2.0));
    assert!(two > 1.1 * one, "{two} vs {one}");
}

#[test]
fn release_factor_slows_damped_decay() {
    let tail = |factor| {
        let mut e = configured(RATE, |r| r.set_release(factor));
        e.set_sympathetic_amount(0.0);
        let events = [(0, note_on(48, 90.0)), (samples(RATE, 0.2), note_off(48))];
        let out = render(&mut e, samples(RATE, 0.5), &events);
        rms(&out, RATE, 0.25, 0.4)
    };
    let (short, long) = (tail(0.5), tail(2.0));
    assert!(long > 1.1 * short, "{long} vs {short}");
}

fn onset_centroid(mut e: PianoEngine) -> f64 {
    let out = render(&mut e, samples(RATE, 0.15), &[(0, note_on(60, 90.0))]);
    centroid(&out, RATE, 0.0, 0.15)
}

#[test]
fn brightness_and_contact_shape_the_spectrum() {
    let bright = onset_centroid(configured(RATE, |r| r.set_brightness(4.0)));
    let dull = onset_centroid(configured(RATE, |r| r.set_brightness(-4.0)));
    assert!(bright > dull, "brightness: {bright} <= {dull}");

    let short = onset_centroid(configured(RATE, |r| r.set_contact(0.5)));
    let long = onset_centroid(configured(RATE, |r| r.set_contact(2.0)));
    assert!(long < short, "contact: {long} >= {short}");
}

#[test]
fn note_level_raises_only_its_own_key() {
    let mut edits = NoteEdits::default();
    assert!(edits.set(60, NoteField::Level, 6.0));
    let level = |mut e: PianoEngine, key| {
        let out = render(&mut e, samples(RATE, 0.2), &[(0, note_on(key, 80.0))]);
        rms(&out, RATE, 0.0, 0.2)
    };
    let louder = level(configured(RATE, |r| r.set_note_edits(&edits)), 60);
    let plain = level(configured(RATE, |_| {}), 60);
    assert!(louder > 1.25 * plain, "{louder} vs {plain}");
    let other = level(configured(RATE, |r| r.set_note_edits(&edits)), 67);
    let reference = level(configured(RATE, |_| {}), 67);
    assert!(
        (other / reference - 1.0).abs() < 0.05,
        "{other} vs {reference}"
    );
}

/// Changes a setting under a ringing note and waits for the worker's swap to become audible.
fn check_live_change(what: &str, change: impl FnOnce(&SettingsRequests)) {
    const BLOCK: usize = 96; // 2 ms
    let start = |requests: &Arc<SettingsRequests>| {
        let mut e = string_engine(RATE);
        e.activate(RATE, requests.clone()).expect("activate");
        render_with(&mut e, BLOCK, 4800, &[(0, note_on(60, 90.0))], true);
        e
    };
    let requests = Arc::new(SettingsRequests::default());
    let mut e = start(&requests);
    let mut reference = start(&Arc::new(SettingsRequests::default()));
    let before = render_with(&mut e, BLOCK, 960, &[], true);
    let same = render_with(&mut reference, BLOCK, 960, &[], true);
    assert_close(&before, &same, 1e-4, what);

    change(&requests);
    let began = Instant::now();
    let mut heard: Stereo = [before[0].clone(), before[1].clone()];
    loop {
        // The target is about 50 ms; the bound leaves room for loaded debug builds.
        assert!(
            began.elapsed() < Duration::from_secs(1),
            "{what}: never applied"
        );
        sleep(Duration::from_millis(2));
        let got = render_with(&mut e, BLOCK, BLOCK, &[], true);
        let old = render_with(&mut reference, BLOCK, BLOCK, &[], true);
        for c in 0..2 {
            heard[c].extend_from_slice(&got[c]);
        }
        if peak(&difference(&got, &old)) > 1e-4 * peak(&before) {
            break;
        }
    }
    let after = render_with(&mut e, BLOCK, 2400, &[], true);
    for c in 0..2 {
        heard[c].extend_from_slice(&after[c]);
    }
    assert_finite(&heard, what);
    assert!(max_step(&heard) <= 2.0 * max_step(&before), "{what}: click");
    assert!(peak(&after) > 0.0, "{what}: the ringing note was lost");
}

#[test]
fn live_reference_pitch_change_applies_while_ringing() {
    check_live_change("a4", |r| r.set_a4_hz(450.0));
}

#[test]
fn live_sustain_change_applies_while_ringing() {
    check_live_change("sustain", |r| r.set_sustain(0.25));
}

#[test]
fn live_note_edit_applies_while_ringing() {
    check_live_change("note edits", |r| {
        let mut edits = NoteEdits::default();
        assert!(edits.set(60, NoteField::Tune, 50.0));
        r.set_note_edits(&edits);
    });
}

// ---------------------------------------------------------------------------------------------
// 8. Noises
// ---------------------------------------------------------------------------------------------

#[test]
fn noise_and_resonance_amounts_are_clamped() {
    let mut e = engine(RATE);
    for (given, kept) in [(-1.0, 0.0), (0.0, 0.0), (1.5, 1.5), (5.0, 2.0)] {
        e.set_sympathetic_amount(given);
        e.set_release_noise_amount(given);
        e.set_pedal_noise_amount(given);
        assert_eq!(e.sympathetic_amount(), kept);
        assert_eq!(e.release_noise_amount(), kept);
        assert_eq!(e.pedal_noise_amount(), kept);
    }
}

#[test]
fn release_noise_amount_zero_silences_release_noise() {
    let events = [(0, note_on(60, 90.0)), (samples(RATE, 0.2), note_off(60))];
    let len = samples(RATE, 0.4);
    let run = |amount| {
        let mut e = engine(RATE);
        e.set_release_noise_amount(amount);
        render(&mut e, len, &events)
    };
    let (on, off) = (run(1.0), run(0.0));
    let mut m = PhysicalModelData::new(&model().0).expect("engine layout");
    m.noises = None;
    let mut e = PianoEngine::from_physical(m);
    e.prepare(RATE, 512);
    let without = render(&mut e, len, &events);
    assert_close(&off, &without, 1e-4, "release noise off");
    assert!(rel_error(&on, &off) > 1e-5, "no release noise at amount 1");
}

#[test]
fn pedal_noise_amount_zero_silences_the_pedal() {
    let events = [
        (0, Event::Sustain(1.0)),
        (samples(RATE, 0.2), Event::Sustain(0.0)),
    ];
    let run = |amount| {
        let mut e = engine(RATE);
        e.set_pedal_noise_amount(amount);
        render(&mut e, samples(RATE, 0.4), &events)
    };
    let (on, off) = (run(1.0), run(0.0));
    assert!(peak(&on) > 0.0, "no pedal noise at amount 1");
    assert!(
        peak(&off) <= 1e-6 * peak(&on),
        "pedal still audible: {}",
        peak(&off)
    );
}

// ---------------------------------------------------------------------------------------------
// 8. Malformed and boundary input
// ---------------------------------------------------------------------------------------------

fn raw_strike(velocity: f32) -> Stereo {
    render(
        &mut string_engine(RATE),
        4800,
        &[(0, Event::NoteOn { key: 60, velocity })],
    )
}

#[test]
fn out_of_range_velocities_are_safe() {
    for velocity in [0.0, -0.5] {
        assert_eq!(peak(&raw_strike(velocity)), 0.0, "velocity {velocity}");
    }
    assert_finite(&raw_strike(f32::NAN), "NaN velocity");
    let full = raw_strike(1.0);
    assert_close(&raw_strike(2.0), &full, 1e-4, "velocity 2 is clamped");
    let infinite = raw_strike(f32::INFINITY);
    assert_finite(&infinite, "infinite velocity");
    assert!(peak(&infinite) <= 1.001 * peak(&full));
}

#[test]
fn malformed_pedal_values_are_safe() {
    let mut e = string_engine(RATE);
    let events = [
        (0, note_on(60, 90.0)),
        (100, Event::Sustain(f32::NAN)),
        (200, Event::Soft(f32::NAN)),
        (300, note_on(64, 90.0)),
        (400, note_off(60)),
    ];
    let out = render(&mut e, 4800, &events);
    assert_finite(&out, "NaN pedals");
    assert!(e.pedals().sustain.is_finite() && e.pedals().soft.is_finite());

    for (given, kept) in [(-1.0, 0.0), (2.0, 1.0)] {
        let strike = |value| {
            let events = [(0, Event::Soft(value)), (0, note_on(60, 90.0))];
            render(&mut string_engine(RATE), 4800, &events)
        };
        assert_close(&strike(given), &strike(kept), 1e-4, "soft is clamped");
        e.event(Event::Soft(given));
        assert_eq!(e.pedals().soft, kept);
        e.event(Event::Sustain(given));
        assert_eq!(e.pedals().sustain, kept);
    }
}

#[test]
fn unknown_keys_and_empty_buffers_are_ignored() {
    let mut e = string_engine(RATE);
    assert_no_alloc(|| {
        for key in [0, 20, 109, 255] {
            e.event(note_on(key, 100.0));
            e.event(note_off(key));
            e.choke(key);
        }
        e.render(&mut [], &mut []);
        e.begin_block();
        e.render_segment(&mut [], &mut []);
    });
    assert!(!e.is_active());
    assert_eq!(peak(&render(&mut e, 1024, &[])), 0.0);

    // An empty render between a strike and its sound changes nothing.
    e.event(note_on(60, 90.0));
    assert_no_alloc(|| e.render(&mut [], &mut []));
    let got = render(&mut e, 2400, &[]);
    let want = render(&mut string_engine(RATE), 2400, &[(0, note_on(60, 90.0))]);
    assert_close(&got, &want, 1e-4, "empty buffer");
}

#[test]
fn clones_are_independent() {
    let mut original = string_engine(RATE);
    render(&mut original, 2400, &[(0, note_on(60, 90.0))]);
    let mut copy = original.clone();
    let mut disturbed = original.clone();
    render(
        &mut disturbed,
        2400,
        &[(0, note_off(60)), (0, note_on(72, 127.0))],
    );
    let a = render(&mut original, 4800, &[]);
    let b = render(&mut copy, 4800, &[]);
    assert_close(&b, &a, 1e-6, "clone");
    assert!(original.key_states().nth(key_index(60)).expect("key").held);
    assert!(
        !original
            .key_states()
            .nth(key_index(72))
            .expect("key")
            .sounding
    );
}

#[test]
fn choke_silences_one_key() {
    let events = [(0, note_on(60, 100.0)), (0, note_on(91, 40.0))];
    let mut e = string_engine(RATE);
    let mut reference = string_engine(RATE);
    render(&mut e, 4800, &events);
    render(&mut reference, 4800, &events);
    assert_no_alloc(|| e.choke(60));
    assert!(!e.key_states().nth(key_index(60)).expect("key").sounding);
    assert!(e.key_states().nth(key_index(91)).expect("key").sounding);
    let len = samples(RATE, 0.4);
    let choked = render(&mut e, len, &[]);
    let ringing = render(&mut reference, len, &[]);
    assert_finite(&choked, "choke");
    assert!(rms(&choked, RATE, 0.2, 0.4) < 0.5 * rms(&ringing, RATE, 0.2, 0.4));
}

// ---------------------------------------------------------------------------------------------
// 8. Coexistence
// ---------------------------------------------------------------------------------------------

#[test]
fn measured_modal_and_physical_models_coexist() {
    let modal = PianoModelV8::load(&repo_dir("models/piano/salamander-c5/2026-12-18"))
        .expect("measured-modal model loads");
    let mut a = PianoEngine::new(&modal).expect("measured-modal engine");
    a.prepare(RATE, 512);
    let mut b = engine(RATE);
    let events = [(0, note_on(60, 90.0))];
    for e in [&mut a, &mut b] {
        let out = render(e, 4800, &events);
        assert_finite(&out, "coexistence");
        assert!(peak(&out) > 0.0);
    }
}

mod variants {
    use super::*;
    use instruments_piano::dsp::{
        AttackChoice, EngineVariant, VariantError, variant::resolve_tool_variant,
    };

    fn configured(text: &str, rate: f64) -> PianoEngine {
        let variant = resolve_tool_variant(text).unwrap();
        let mut engine = PianoEngine::with_variant(&model().0, &variant).unwrap();
        assert_eq!(engine.variant(), &variant);
        engine.prepare(rate, 513);
        engine
    }

    fn assert_bits(got: &Stereo, want: &Stereo) {
        for (got, want) in got.iter().zip(want) {
            assert_eq!(got.len(), want.len());
            assert!(
                got.iter()
                    .zip(want)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
        }
    }

    #[test]
    fn rejects_incompatible_variants() {
        let measured = instruments_piano::model::model().unwrap();
        for text in [
            "board-ff",
            "board-conv",
            "no-attack",
            "attack-t063",
            "no-phantom",
        ] {
            let variant = resolve_tool_variant(text).unwrap();
            assert!(matches!(
                PianoEngine::with_variant(measured, &variant),
                Err(VariantError::MeasuredModal)
            ));
        }
        let convolution = "board-conv".parse().unwrap();
        assert!(matches!(
            PianoEngine::with_variant(&model().0, &convolution),
            Err(VariantError::MissingBoardResponse)
        ));
        let unresolved = "attack-t063".parse().unwrap();
        assert!(matches!(
            PianoEngine::with_variant(&model().0, &unresolved),
            Err(VariantError::UnresolvedAttack)
        ));
        let mut variant = resolve_tool_variant("attack-t063").unwrap();
        let AttackChoice::Table(table) = &mut variant.attack else {
            panic!("expected resolved attack table");
        };
        std::sync::Arc::make_mut(table).channels = 1;
        assert!(matches!(
            PianoEngine::with_variant(&model().0, &variant),
            Err(VariantError::AttackChannels { model: 2, table: 1 })
        ));
    }

    fn with_first_attack_knot(first_knot: Option<f32>) -> PianoModelV8 {
        use safetensors::{Dtype, SafeTensors, tensor::TensorView};

        let dir = model_dir();
        let mut manifest: toml::Table = std::fs::read_to_string(dir.join("manifest.toml"))
            .unwrap()
            .parse()
            .unwrap();
        let bytes = std::fs::read(dir.join("model.safetensors")).unwrap();
        let mut tensors = SafeTensors::deserialize(&bytes).unwrap().tensors();
        let mut knots;
        match first_knot {
            Some(first_knot) => {
                let (_, view) = tensors
                    .iter_mut()
                    .find(|(name, _)| name == "attack.velocities")
                    .unwrap();
                knots = view.data().to_vec();
                knots[..4].copy_from_slice(&first_knot.to_le_bytes());
                *view = TensorView::new(Dtype::F32, view.shape().to_vec(), &knots).unwrap();
            }
            None => {
                manifest.remove("attack").unwrap();
                let table = manifest.get_mut("tensors").unwrap().as_table_mut().unwrap();
                table.retain(|name, _| !name.starts_with("attack."));
                tensors.retain(|(name, _)| !name.starts_with("attack."));
            }
        }
        let bytes = safetensors::serialize(tensors, None).unwrap();
        PianoModelV8::from_bytes(&toml::to_string(&manifest).unwrap(), &bytes).unwrap()
    }

    #[test]
    fn rejects_attack_table_with_different_velocity_knots() {
        let model = with_first_attack_knot(Some(14.0));
        let variant = resolve_tool_variant("attack-t063").unwrap();
        assert!(matches!(
            PianoEngine::with_variant(&model, &variant),
            Err(VariantError::AttackVelocityKnots)
        ));
    }

    #[test]
    fn rejects_attack_table_when_physical_model_has_no_attack() {
        let model = with_first_attack_knot(None);
        assert!(model.attack().is_none());
        assert!(PianoEngine::new(&model).is_ok());
        let variant = resolve_tool_variant("attack-t063").unwrap();
        assert!(matches!(
            PianoEngine::with_variant(&model, &variant),
            Err(VariantError::MissingAttackGrid)
        ));
    }

    #[test]
    fn explicit_fitted_is_bit_identical_on_golden_events() {
        let events = golden_events();
        let len = golden_output()[0].len();
        for block in [1, 64, 513] {
            let want = render_with(&mut engine(RATE), block, len, &events, false);
            let got = render_with(&mut configured("fitted", RATE), block, len, &events, false);
            assert_bits(&got, &want);
        }
    }

    #[test]
    fn variants_are_block_independent_after_prepare_at_44100() {
        let rate = 44_100.0;
        let events = golden_events();
        let len = 9000;
        for text in [
            "board-ff",
            "no-attack",
            "attack-t063",
            "no-phantom",
            "board-ff+no-attack+no-phantom",
        ] {
            let reference = render_with(&mut configured(text, rate), 1, len, &events, false);
            assert_finite(&reference, text);
            for block in [64, 513] {
                let got = render_with(&mut configured(text, rate), block, len, &events, false);
                assert_close(&got, &reference, 1e-4, &format!("{text}, block {block}"));
            }
        }
    }

    #[test]
    fn feed_forward_board_rings_and_decays() {
        let events = [(0, note_on(48, 90.0)), (4800, note_off(48))];
        let mut e = configured("board-ff", RATE);
        let got = render(&mut e, 9600, &events);
        let fitted = render(&mut engine(RATE), 9600, &events);
        assert_finite(&got, "board-ff");
        assert!(rel_error(&got, &fitted) > 1e-4);
        assert!(peak(&window(&got, RATE, 0.05, 0.10)) > instruments_piano::dsp::ACTIVITY_THRESHOLD);
        for _ in 0..60 {
            if !e.is_active() {
                break;
            }
            assert_finite(&render(&mut e, 24_000, &[]), "board-ff decay");
        }
        assert!(!e.is_active());
        assert_eq!(peak(&render(&mut e, 1024, &[])), 0.0);
    }

    #[test]
    fn strike_knock_can_be_removed_or_replaced_without_muting_release() {
        let events = [(0, note_on(60, 90.0)), (4800, note_off(60))];
        let mut off = configured("no-attack", RATE);
        off.set_release_noise_amount(0.0);
        off.set_pedal_noise_amount(0.0);
        let muted = render(&mut off, 9600, &events);
        let mut data = PhysicalModelData::new(&model().0).unwrap();
        data.attack = None;
        data.noises = None;
        let without_knock = render(&mut PianoEngine::from_physical(data), 9600, &events);
        assert_bits(&muted, &without_knock);
        let with_release = render(&mut configured("no-attack", RATE), 9600, &events);
        assert!(peak(&difference(&muted, &with_release)) > 0.0);

        let onset = |variant| render(&mut configured(variant, RATE), 1440, &events[..1]);
        let (fitted, off, t063) = (onset("fitted"), onset("no-attack"), onset("attack-t063"));
        assert!(rel_error(&off, &fitted) > 1e-4);
        assert!(rel_error(&t063, &fitted) > 1e-4);
        assert!(rel_error(&t063, &off) > 1e-4);
    }

    #[test]
    fn shorter_attack_with_a_different_band_grid_preserves_mechanical_noises() {
        let template = resolve_tool_variant("attack-t063").unwrap();
        let AttackChoice::Table(template) = template.attack else {
            panic!("expected resolved attack table");
        };
        let mut table = (*template).clone();
        table.layers = 1;
        table.velocity_knots.truncate(table.layers);
        table.bands[0] = 32.0;
        table
            .power_db
            .truncate(table.keys.len() * table.channels * table.bands.len() * table.points);
        let variant = EngineVariant {
            attack: AttackChoice::Table(Arc::new(table)),
            ..EngineVariant::default()
        };
        let events = [(0, note_on(60, 127.0)), (4800, note_off(60))];
        let run = |release| {
            let mut e = PianoEngine::with_variant(&model().0, &variant).unwrap();
            e.set_release_noise_amount(release);
            render(&mut e, 9600, &events)
        };
        let (with_release, without_release) = (run(1.0), run(0.0));
        assert_finite(&with_release, "one-layer table");
        let off = render(&mut configured("no-attack", RATE), 9600, &events);
        assert!(rel_error(&with_release, &off) > 1e-4);
        assert!(rel_error(&with_release, &without_release) > 1e-5);

        let mut invalid = variant;
        if let AttackChoice::Table(table) = &mut invalid.attack {
            Arc::make_mut(table).layers = 0;
        }
        assert!(matches!(
            PianoEngine::with_variant(&model().0, &invalid),
            Err(VariantError::InvalidAttackTable)
        ));
    }

    #[test]
    fn no_phantom_locks_amount_to_zero() {
        let events = [(0, note_on(24, 115.0)), (4800, note_off(24))];
        let mut off = configured("no-phantom", RATE);
        off.set_phantom_amount(2.0);
        assert_eq!(off.phantom_amount(), 0.0);
        let mut fitted = engine(RATE);
        fitted.set_phantom_amount(0.0);
        assert_bits(
            &render(&mut off, 9600, &events),
            &render(&mut fitted, 9600, &events),
        );
    }

    #[test]
    fn default_variant_is_fitted() {
        assert_eq!(EngineVariant::default().to_string(), "fitted");
    }
}

mod convolution_board {
    use super::*;
    use instruments_piano::dsp::{VariantError, physical::feed_forward_board_ir};
    use safetensors::{Dtype, SafeTensors, tensor::TensorView};

    fn fitted_directory() -> PathBuf {
        repo_dir("models/piano/salamander-c5-physical-conv/2026-12-13")
    }

    #[test]
    #[ignore = "release timing probe"]
    fn convolution_prepare_and_rebuild_timing() {
        let fitted = PianoModelV8::load(&fitted_directory()).unwrap();
        for rate in RATES {
            let mut prepare = Vec::new();
            for _ in 0..5 {
                let mut e = PianoEngine::new(&fitted).unwrap();
                // Force a cold prepare even at the constructor's default rate.
                e.prepare(if rate == RATE { 44_100.0 } else { RATE }, 512);
                let start = Instant::now();
                e.prepare(rate, 512);
                prepare.push(start.elapsed());
            }
            let mut e = PianoEngine::new(&fitted).unwrap();
            let requests = Arc::new(SettingsRequests::default());
            e.activate(rate, requests.clone()).unwrap();
            let mut rebuild = Vec::new();
            for i in 0..5 {
                let start = Instant::now();
                requests.set_a4_hz(441.0 + i as f32);
                assert!(requests.set_offline_sync(false, Duration::from_secs(60)));
                rebuild.push(start.elapsed());
                assert_no_alloc(|| e.begin_block());
            }
            prepare.sort_unstable();
            rebuild.sort_unstable();
            eprintln!(
                "{rate} Hz: prepare {:?}, rebuild {:?}",
                prepare[2], rebuild[2]
            );
        }
    }

    #[test]
    fn convolution_tail_survives_a_same_rate_layout_swap_without_allocation() {
        use instruments_piano::dsp::{QualityLevel, QualityProfile};
        let fitted = PianoModelV8::load(&fitted_directory()).unwrap();
        let mut e = variant(&fitted, "board-conv+no-attack+no-phantom").unwrap();
        let requests = Arc::new(SettingsRequests::default());
        e.activate(RATE, requests.clone()).unwrap();
        e.set_room(false, 0.0);
        assert!(
            peak(&render_with(
                &mut e,
                128,
                4096,
                &[(0, note_on(60, 90.0))],
                false
            )) > 0.0
        );

        requests.set_quality_level(QualityLevel::High as usize);
        assert!(requests.set_offline_sync(false, Duration::from_secs(60)));
        let tail = render_with(&mut e, 128, 3072, &[], false);
        assert_eq!(e.effective_quality(), QualityProfile::HIGH);
        assert_eq!(e.engine_sample_rate(), RATE);
        assert!(peak(&[tail[0][2048..].to_vec(), tail[1][2048..].to_vec()]) > 0.0);

        assert_no_alloc(|| e.reset());
        assert!(!e.is_active());
        assert_eq!(peak(&render_with(&mut e, 128, 512, &[], false)), 0.0);
    }

    #[test]
    fn convolution_rate_swaps_and_revisits_are_allocation_free() {
        use instruments_piano::dsp::QualityLevel;

        let fitted = PianoModelV8::load(&fitted_directory()).unwrap();
        let mut e = variant(&fitted, "board-conv+no-attack+no-phantom").unwrap();
        let requests = Arc::new(SettingsRequests::default());
        let host_rate = 96_000.0;
        e.activate(host_rate, requests.clone()).unwrap();
        e.set_room(false, 0.0);
        let events = [(0, note_on(60, 90.0))];
        let first = render_with(&mut e, 128, 4096, &events, false);
        assert!(peak(&first) > 0.0);

        let mut reference_strike = None;
        for (quality, offline, rate) in [
            (QualityLevel::Medium, false, RATE),
            (QualityLevel::Ultra, false, host_rate),
            (QualityLevel::Ultra, true, 2.0 * host_rate),
            (QualityLevel::Ultra, false, host_rate),
            (QualityLevel::Ultra, true, 2.0 * host_rate),
        ] {
            requests.set_quality_level(quality as usize);
            assert!(requests.set_offline_sync(offline, Duration::from_secs(60)));
            let after_fade = render_with(&mut e, 128, 4096, &[], false);
            assert_eq!(e.engine_sample_rate(), rate);
            assert_eq!(e.oversample_factor(), if offline { 2 } else { 1 });
            assert_eq!(
                peak(&[
                    after_fade[0][3072..].to_vec(),
                    after_fade[1][3072..].to_vec()
                ]),
                0.0
            );
            let fresh_strike = render_with(&mut e, 128, 4096, &events, false);
            assert!(peak(&fresh_strike) > 0.0);
            if offline {
                if let Some(previous) = &reference_strike {
                    assert_eq!(&fresh_strike, previous);
                } else {
                    reference_strike = Some(fresh_strike);
                }
            } else if rate == host_rate {
                assert_eq!(fresh_strike, first);
            }
        }
    }

    #[test]
    fn zero_decay_board_impulse_is_bounded() {
        let mut board = PhysicalModelData::new(&model().0).unwrap().soundboard;
        board.n_coupled = 0;
        board.direct_gain = [0.0; 2];
        board.modes.truncate(1);
        board.modes[0].freq_hz = 123.0;
        board.modes[0].sigma = 0.0;
        board.modes[0].out = [1.0, 0.0, 0.5, 0.0];
        let rate = 1000.0;
        let ir = feed_forward_board_ir(&board, rate);
        assert_eq!(ir.len(), 10_000);
        assert!(ir.iter().flatten().all(|x| x.is_finite()));
        assert!(ir[9_999][0].abs() > 0.0);
    }

    fn oracle_model() -> &'static (PianoModelV8, PianoModelV8, usize) {
        static ORACLE: OnceLock<(PianoModelV8, PianoModelV8, usize)> = OnceLock::new();
        ORACLE.get_or_init(|| {
            let board = &PhysicalModelData::new(&model().0).unwrap().soundboard;
            let ir = feed_forward_board_ir(board, RATE);
            let dir = model_dir();
            let raw = std::fs::read(dir.join("model.safetensors")).unwrap();
            let mut tensors = SafeTensors::deserialize(&raw).unwrap().tensors();
            let taps: Vec<u8> = ir.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
            tensors.push((
                "board_response.ir".into(),
                TensorView::new(Dtype::F32, vec![ir.len(), 2], &taps).unwrap(),
            ));
            let mut manifest: toml::Table = std::fs::read_to_string(dir.join("manifest.toml"))
                .unwrap()
                .parse()
                .unwrap();
            manifest.insert("format_version".into(), 9.into());
            manifest.insert(
                "board_response".into(),
                toml::Table::from_iter([
                    ("rate_hz".into(), 48_000.into()),
                    ("seconds".into(), (ir.len() as f64 / RATE).into()),
                ])
                .into(),
            );
            manifest["tensors"].as_table_mut().unwrap().insert(
                "board_response.ir".into(),
                toml::Table::from_iter([
                    ("dtype".into(), "F32".into()),
                    ("shape".into(), vec![ir.len() as i64, 2].into()),
                ])
                .into(),
            );
            let bytes = safetensors::serialize(tensors, None).unwrap();
            let injected =
                PianoModelV8::from_bytes(&toml::to_string(&manifest).unwrap(), &bytes).unwrap();
            manifest["attack"]
                .as_table_mut()
                .unwrap()
                .insert("fitted_for_board".into(), "convolution".into());
            let oracle =
                PianoModelV8::from_bytes(&toml::to_string(&manifest).unwrap(), &bytes).unwrap();
            (injected, oracle, ir.len())
        })
    }

    fn variant(model: &PianoModelV8, text: &str) -> Result<PianoEngine, VariantError> {
        PianoEngine::with_variant(model, &text.parse().unwrap())
    }

    #[test]
    fn impulse_response_matches_feed_forward_at_golden_block_sizes() {
        let (injected, oracle, taps) = oracle_model();
        assert!(matches!(
            variant(injected, "board-conv"),
            Err(VariantError::AttackBoardMismatch)
        ));
        assert!(variant(injected, "board-conv+no-attack").is_ok());
        assert!(
            PianoEngine::with_variant(
                injected,
                &instruments_piano::dsp::variant::resolve_tool_variant("board-conv+attack-t063")
                    .unwrap()
            )
            .is_ok()
        );
        for (rate, tolerance) in [(RATE, 1e-4), (44_100.0, 5e-4)] {
            let events: Vec<_> = golden_events()
                .into_iter()
                .map(|(n, e)| ((n as f64 * rate / RATE).round() as usize, e))
                .collect();
            let mut ff = variant(&model().0, "board-ff+no-phantom").unwrap();
            ff.prepare(rate, 513);
            let expected = render_with(&mut ff, 64, samples(rate, 2.0), &events, false);
            let mut baseline = None;
            for block in [1, 64, 513] {
                let mut conv = variant(oracle, "board-conv+no-phantom").unwrap();
                conv.prepare(rate, 513);
                let actual = render_with(&mut conv, block, samples(rate, 2.0), &events, false);
                eprintln!(
                    "{taps} taps, {rate} Hz, block {block}: {:e}",
                    rel_error(&actual, &expected)
                );
                assert_close(&actual, &expected, tolerance, "feed-forward oracle");
                if let Some(first) = &baseline {
                    assert_close(&actual, first, 1e-6, "convolution block size");
                } else {
                    baseline = Some(actual);
                }
            }
        }
    }

    #[test]
    fn convolution_works_with_four_string_threads() {
        let mut serial = variant(&oracle_model().0, "board-conv+no-attack").unwrap();
        let mut threaded = serial.clone();
        threaded.set_threads(4).unwrap();
        threaded.set_parallel_min_work(1);
        let events: Vec<_> = (36..72).map(|key| (0, note_on(key, 85.0))).collect();
        let want = render_with(&mut serial, 64, 4096, &events, false);
        let got = render_with(&mut threaded, 64, 4096, &events, false);
        assert_close(&got, &want, 1e-4, "four string threads");
    }
    #[test]
    fn julia_v9_golden_and_default_model_directory() {
        use instruments_instrument::Instrument;
        use instruments_piano::Piano;

        let dir = fitted_directory();
        let model = PianoModelV8::load(&dir).expect("Julia v9 writer output must load in Rust");
        assert_eq!(model.manifest().format_version, 9);
        assert!(model.board_response().is_some());
        assert!(matches!(
            variant(&model, "board-ff"),
            Err(VariantError::AttackBoardMismatch)
        ));
        assert!(variant(&model, "board-ff+no-attack").is_ok());
        let golden = PianoGolden::load(&dir, &model).unwrap();
        let spec = golden.spec();
        let events = events_from_golden(&golden);
        let expected = stereo_from_golden(&golden);
        for &block in &spec.block_sizes {
            let mut fitted = PianoEngine::new(&model).unwrap();
            let got = render_with(&mut fitted, block, expected[0].len(), &events, false);
            eprintln!(
                "Julia v9 golden, block {block}: {:e}",
                rel_error(&got, &expected)
            );
            assert_close(
                &got,
                &expected,
                spec.max_abs_error_rel_peak as f32,
                "Julia v9 golden",
            );
            if block == 64 {
                let mut explicit = variant(&model, "board-conv").unwrap();
                assert_eq!(
                    got,
                    render_with(&mut explicit, block, expected[0].len(), &events, false)
                );
                let mut plugin = Piano::with_model_directory(&dir).unwrap().engine().unwrap();
                assert_eq!(
                    got,
                    render_with(&mut plugin, block, expected[0].len(), &events, false)
                );
            }
        }
    }
}

#[test]
fn pulse_golden_with_serial_and_parallel_strings() {
    let dir = repo_dir("models/piano/salamander-c5-physical-pulse/2026-12-14");
    let m = PianoModelV8::load(&dir).unwrap();
    assert_eq!(m.manifest().format_version, 11);
    let golden = PianoGolden::load(&dir, &m).unwrap();
    let expected = stereo_from_golden(&golden);
    let events = events_from_golden(&golden);
    let spec = golden.spec();
    for &block in &spec.block_sizes {
        let mut engine = PianoEngine::new(&m).unwrap();
        engine.prepare(f64::from(spec.rate_hz), block);
        if block == 64 {
            engine.set_threads(4).unwrap();
        }
        let got = render_with(&mut engine, block, expected[0].len(), &events, false);
        assert_close(
            &got,
            &expected,
            spec.max_abs_error_rel_peak as f32,
            "Julia pulse reference",
        );
    }
}
