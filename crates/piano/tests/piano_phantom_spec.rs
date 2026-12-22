//! Spec-driven tests of T-060 (phantom partials in the bass): the longitudinal-mode physics
//! of the format-v8 physical engine (`instruments_dsp`), the `set_phantom_amount` API, and the
//! committed `salamander-c5-physical/2026-12-10` v8 model.
//!
//! Written from the specification and the public API only, before the implementation exists:
//! this file has not been compiled or executed. Numerical margins the specification does not
//! fix (loudness ratios, measurement windows, the worker's latency bound) are choices of this
//! file.

use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::physical::{
    HammerParams, PhysicalKeyModel, PhysicalMode, PhysicalModelData, SoundboardData, VelocitySpec,
};
use instruments_piano::dsp::{
    NoteEdits, NoteField, PhantomMode, PhantomModelData, PhantomParity, SettingsRequests,
    StringEdits, StringField,
};
use instruments_piano::model_file::{EventKind, FIRST_MIDI, KEYS, PianoGolden, PianoModelV8};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const RATE: f64 = 48_000.0;
const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];

type Stereo = [Vec<f32>; 2];

// ---------------------------------------------------------------------------------------------
// Models and engines
// ---------------------------------------------------------------------------------------------

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

/// The committed v8 physical model and its golden vectors.
fn v8_model() -> &'static (PianoModelV8, PianoGolden) {
    static M: OnceLock<(PianoModelV8, PianoGolden)> = OnceLock::new();
    M.get_or_init(|| {
        let dir = repo_dir("models/piano/salamander-c5-physical/2026-12-10");
        let m = PianoModelV8::load(&dir).expect("committed physical v8 model loads");
        let g = PianoGolden::load(&dir, &m).expect("v8 golden vectors load");
        (m, g)
    })
}

fn v8_engine(rate: f64) -> PianoEngine {
    let m = PhysicalModelData::new(&v8_model().0).expect("v8 engine layout");
    let mut e = PianoEngine::from_physical(m);
    e.prepare(rate, 512);
    e
}

/// The phantom config of the synthetic model: even- and odd-parity resonators on A0 only.
fn phantom_data(even_hz: &[f64], odd_hz: &[f64]) -> PhantomModelData {
    let mut keys: Vec<Vec<PhantomMode>> = vec![Vec::new(); KEYS];
    keys[0] = even_hz
        .iter()
        .map(|&f| PhantomMode {
            freq_hz: f,
            sigma: 1.0,
            gain: 1.0,
            parity: PhantomParity::Even,
        })
        .chain(odd_hz.iter().map(|&f| PhantomMode {
            freq_hz: f,
            sigma: 1.0,
            gain: 1.0,
            parity: PhantomParity::Odd,
        }))
        .collect();
    PhantomModelData {
        max_partial_hz: 8000.0,
        dc_block_hz: 20.0,
        keys,
    }
}

/// A synthetic rate-independent model: 88 one-string keys, `bridge_gamma = 0` (the transverse
/// bridge force is exactly zero and only the phantom force radiates through `direct_gain`),
/// no board modes, no attack, no noises. Key A0 (index 0) is tuned to `f0` with `n_partials`
/// partials (B = 0, so partial n is exactly n * f0); the other keys follow equal temperament.
fn synthetic(f0: f64, n_partials: u16, phantom: Option<PhantomModelData>) -> PhysicalModelData {
    let hammer = HammerParams {
        mass_kg: 0.008,
        felt_k: 1e9,
        felt_p: 3.0,
        felt_alpha: 0.0,
        strike_pos: 0.25, // sin(n pi / 4): partials 1..3 struck, 4 silent
        width_ratio: 0.001,
        pol_angle: 0.0, // vertical polarisation only
        uc_felt_scale: 0.75,
    };
    let keys = (0..KEYS)
        .map(|k| {
            let f0k = if k == 0 {
                f0
            } else {
                27.5 * 2f64.powf(k as f64 / 12.0)
            };
            let modes = (1..=n_partials)
                .flat_map(|p| {
                    (0..2u8).map(move |q| PhysicalMode {
                        string_idx: 0,
                        pol_idx: q,
                        partial: p,
                        freq_hz: f0k * f64::from(p),
                        sigma_int: 0.4,
                        sigma_damped: 0.8,
                        bridge_gamma: 0.0,
                    })
                })
                .collect();
            PhysicalKeyModel {
                n_strings: 1,
                has_damper: false,
                modal_mass_kg: 0.01,
                hammer,
                modes,
            }
        })
        .collect();
    PhysicalModelData {
        strings: instruments_piano::model_file::PhysicalStrings::Coupled,
        pulses: None,
        keys,
        log10_b: None,
        velocity: VelocitySpec {
            v_min: 0.4,
            v_max: 6.0,
            gamma: 2.5,
        },
        soundboard: SoundboardData {
            y0: 0.0,
            n_coupled: 0,
            direct_gain: [1.0, 1.0],
            modes: Vec::new(),
        },
        attack: None,
        attack_layers: Vec::new(),
        attack_below_first_db: 0.0,
        noises: None,
        phantom,
    }
}

fn synthetic_engine(rate: f64, phantom: Option<PhantomModelData>) -> PianoEngine {
    let mut e = PianoEngine::from_physical(synthetic(100.0, 4, phantom));
    e.prepare(rate, 512);
    e
}

/// An engine activated with the settings `setup` requests (applied during `activate`).
fn configured(
    rate: f64,
    phantom: Option<PhantomModelData>,
    setup: impl FnOnce(&SettingsRequests),
) -> PianoEngine {
    let requests = Arc::new(SettingsRequests::default());
    setup(&requests);
    let mut e = PianoEngine::from_physical(synthetic(100.0, 4, phantom));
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

/// Renders `len` samples in blocks of `block`, applying events exactly at their samples;
/// everything on the "audio thread" runs with allocation forbidden.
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

/// Goertzel magnitude of channel 0 over a time window.
fn mag_at(x: &Stereo, rate: f64, from_s: f64, to_s: f64, hz: f64) -> f64 {
    magnitude(&hann(&window(x, rate, from_s, to_s)[0]), rate, hz)
}

// ---------------------------------------------------------------------------------------------
// 1. The phantom amount API
// ---------------------------------------------------------------------------------------------

#[test]
fn phantom_amount_constants_and_clamping() {
    assert_eq!(PianoEngine::PHANTOM_MIN, 0.0);
    assert_eq!(PianoEngine::PHANTOM_MAX, 2.0);
    assert_eq!(PianoEngine::PHANTOM_DEFAULT, 1.0);
    let mut e = synthetic_engine(RATE, Some(phantom_data(&[200.0], &[300.0])));
    assert_eq!(e.phantom_amount(), 1.0, "default is 1.0");
    for (given, kept) in [
        (f32::NAN, 0.0),
        (-1.0, 0.0),
        (0.0, 0.0),
        (0.5, 0.5),
        (1.0, 1.0),
        (2.0, 2.0),
        (5.0, 2.0),
        (f32::INFINITY, 2.0),
    ] {
        e.set_phantom_amount(given);
        assert_eq!(e.phantom_amount(), kept, "amount {given}");
    }
}

#[test]
fn phantom_amount_survives_reset_all_notes_off_and_prepare() {
    let mut e = synthetic_engine(RATE, Some(phantom_data(&[200.0], &[300.0])));
    e.set_phantom_amount(1.5);
    assert_no_alloc(|| {
        e.reset();
    });
    assert_eq!(e.phantom_amount(), 1.5, "reset");
    assert_no_alloc(|| {
        e.event(Event::AllNotesOff);
    });
    assert_eq!(e.phantom_amount(), 1.5, "AllNotesOff");
    e.prepare(RATE, 256);
    assert_eq!(e.phantom_amount(), 1.5, "prepare");
}

#[test]
fn amount_zero_is_bit_identical_to_no_phantom() {
    let events = [(0, note_on(21, 100.0))];
    let len = samples(RATE, 0.3);
    // amount 0 on a phantom model
    let mut e = synthetic_engine(RATE, Some(phantom_data(&[200.0, 400.0], &[100.0, 300.0])));
    e.set_phantom_amount(0.0);
    let at_zero = render(&mut e, len, &events);
    // no phantom at all
    let none = render(&mut synthetic_engine(RATE, None), len, &events);
    assert_eq!(
        at_zero, none,
        "amount 0.0 must be bit-identical to phantom: None"
    );
}

#[test]
fn amount_two_doubles_the_phantom_residual() {
    let len = samples(RATE, 0.3);
    let events = [(0, note_on(21, 100.0))];
    let render = |amount: f32| {
        let mut e = synthetic_engine(RATE, Some(phantom_data(&[200.0, 400.0], &[100.0, 300.0])));
        e.set_phantom_amount(amount);
        render(&mut e, len, &events)
    };
    let y0 = render(0.0);
    let y1 = render(1.0);
    let y2 = render(2.0);
    let d1 = difference(&y1, &y0);
    let d2 = difference(&y2, &y0);
    let pk = peak(&d1);
    assert!(pk > 0.0, "no phantom residual at amount 1");
    let err = peak(&difference(
        &d2,
        &[0, 1].map(|c| d1[c].iter().map(|&v| 2.0 * v).collect()),
    )) / pk;
    assert!(err < 1e-4, "y(2) - y(0) != 2 (y(1) - y(0)): {err:e}");
}

// ---------------------------------------------------------------------------------------------
// 2. Parity isolation and exact phantom frequencies
// ---------------------------------------------------------------------------------------------

#[test]
fn even_resonators_ring_at_twice_and_odd_at_sum_and_difference() {
    // A0 of the synthetic model: f1 = 100, f2 = 200, f3 = 300, f4 = 400 (B = 0).
    // Even drive e_k = S_even^2 + S_odd^2: 2f1 = 200, 2f2 = 400, 2f3 = 600, f1+f3 = 400, f3-f1 = 200.
    // Odd drive o_k = 2 S_even S_odd: f1+f2 = 300, f2-f1 = 100, f2+f3 = 500, f3-f2 = 100.
    let events = [(0, note_on(21, 127.0))];
    let len = samples(RATE, 0.6);

    let even = render(
        &mut synthetic_engine(RATE, Some(phantom_data(&[200.0, 400.0, 600.0], &[]))),
        len,
        &events,
    );
    assert_finite(&even, "even phantom");
    let (m200, m400, m600) = (
        mag_at(&even, RATE, 0.05, 0.55, 200.0),
        mag_at(&even, RATE, 0.05, 0.55, 400.0),
        mag_at(&even, RATE, 0.05, 0.55, 600.0),
    );
    let (m100, m300) = (
        mag_at(&even, RATE, 0.05, 0.55, 100.0),
        mag_at(&even, RATE, 0.05, 0.55, 300.0),
    );
    assert!(m200 > 0.0 && m400 > 0.0 && m600 > 0.0, "even peaks missing");
    assert!(
        m100 < 1e-3 * m200.max(m400) && m300 < 1e-3 * m200.max(m400),
        "even resonator leaked odd frequencies: {m100} {m300} vs {m200} {m400}"
    );
    // the peaks sit exactly at the quadratic frequencies
    let w = window(&even, RATE, 0.05, 0.55);
    assert!(cents(200.0, peak_hz(&w[0], RATE, 200.0, 30)).abs() < 5.0);
    assert!(cents(400.0, peak_hz(&w[0], RATE, 400.0, 30)).abs() < 5.0);

    let odd = render(
        &mut synthetic_engine(RATE, Some(phantom_data(&[], &[100.0, 300.0, 500.0]))),
        len,
        &events,
    );
    assert_finite(&odd, "odd phantom");
    let (m100, m300, m500) = (
        mag_at(&odd, RATE, 0.05, 0.55, 100.0),
        mag_at(&odd, RATE, 0.05, 0.55, 300.0),
        mag_at(&odd, RATE, 0.05, 0.55, 500.0),
    );
    let (m200, m400, m600) = (
        mag_at(&odd, RATE, 0.05, 0.55, 200.0),
        mag_at(&odd, RATE, 0.05, 0.55, 400.0),
        mag_at(&odd, RATE, 0.05, 0.55, 600.0),
    );
    assert!(m100 > 0.0 && m300 > 0.0 && m500 > 0.0, "odd peaks missing");
    assert!(
        m200 < 1e-3 * m100.max(m300)
            && m400 < 1e-3 * m100.max(m300)
            && m600 < 1e-3 * m100.max(m300),
        "odd resonator leaked even frequencies: {m200} {m400} {m600} vs {m100} {m300}"
    );
    let w = window(&odd, RATE, 0.05, 0.55);
    assert!(cents(300.0, peak_hz(&w[0], RATE, 300.0, 30)).abs() < 5.0);
    assert!(cents(100.0, peak_hz(&w[0], RATE, 100.0, 30)).abs() < 5.0);
}

#[test]
fn quadratic_velocity_scaling_scales_phantom_by_r_squared() {
    // Note Level +6 dB doubles the strike amplitude (r = 2), so the phantom-only residual
    // (render(1) - render(0)) must scale by r^2 = 4 (+12.04 dB).
    let mut edits = NoteEdits::default();
    assert!(edits.set(21, NoteField::Level, 6.0));
    let render_residual = |edits: Option<&NoteEdits>| {
        let render = |amount: f32| {
            let mut e = configured(
                RATE,
                Some(phantom_data(&[200.0, 400.0], &[100.0, 300.0])),
                |r| {
                    if let Some(ed) = edits {
                        r.set_note_edits(ed);
                    }
                },
            );
            e.set_phantom_amount(amount);
            render(&mut e, samples(RATE, 0.3), &[(0, note_on(21, 100.0))])
        };
        difference(&render(1.0), &render(0.0))
    };
    let plain = render_residual(None);
    let loud = render_residual(Some(&edits));
    let (p_plain, p_loud) = (peak(&plain), peak(&loud));
    assert!(p_plain > 0.0, "no phantom residual");
    let ratio = p_loud / p_plain;
    let db = 20.0 * ratio.log10();
    assert!(
        (ratio - 4.0).abs() < 0.2,
        "phantom residual ratio {ratio} (expected 4): {db} dB"
    );
    assert!((db - 12.04).abs() < 0.5, "{db} dB");
}

#[test]
fn zero_dc_offset_on_even_and_odd_channels() {
    let mut e = synthetic_engine(RATE, Some(phantom_data(&[200.0, 400.0], &[100.0, 300.0])));
    let y = render(&mut e, samples(RATE, 2.0), &[(0, note_on(21, 110.0))]);
    assert_finite(&y, "dc test");
    for c in 0..2 {
        let w = window(&y, RATE, 1.5, 2.0)[c].clone();
        let mean = w.iter().map(|&v| f64::from(v)).sum::<f64>() / w.len() as f64;
        let r = (w.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / w.len() as f64).sqrt();
        assert!(
            mean.abs() < 0.05 * r,
            "channel {c}: mean {mean:e} vs rms {r:e}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 3. Alias freedom
// ---------------------------------------------------------------------------------------------

#[test]
fn alias_freedom_at_44_1_48_and_96_khz() {
    for rate in RATES {
        // a transverse mode at 0.3 fs (kept: below 0.49 fs; excluded: at or above 0.24 fs)
        // contributes exactly zero phantom output
        let events = [(0, note_on(21, 127.0))];
        let len = samples(rate, 0.2);
        let mut e = PianoEngine::from_physical(synthetic(
            0.3 * rate,
            1,
            Some(phantom_data(&[200.0], &[300.0])),
        ));
        e.prepare(rate, 512);
        let y1 = render(&mut e, len, &events);
        let mut e0 = PianoEngine::from_physical(synthetic(
            0.3 * rate,
            1,
            Some(phantom_data(&[200.0], &[300.0])),
        ));
        e0.prepare(rate, 512);
        e0.set_phantom_amount(0.0);
        let y0 = render(&mut e0, len, &events);
        let res = difference(&y1, &y0);
        assert!(
            res.iter().flatten().all(|&v| v == 0.0),
            "{rate} Hz: mode at 0.3 fs leaked into the phantom path"
        );

        // a mode below 0.24 fs but above max_partial_hz contributes nothing either:
        // a single 6 kHz mode (6000 < 0.24 * 44100 = 10584) with max_partial_hz = 5000
        let above_max = PhantomModelData {
            max_partial_hz: 5000.0,
            dc_block_hz: 20.0,
            keys: {
                let mut keys: Vec<Vec<PhantomMode>> = vec![Vec::new(); KEYS];
                keys[0] = vec![PhantomMode {
                    freq_hz: 200.0,
                    sigma: 1.0,
                    gain: 1.0,
                    parity: PhantomParity::Even,
                }];
                keys
            },
        };
        let y1 = {
            let mut e = PianoEngine::from_physical(synthetic(6000.0, 1, Some(above_max.clone())));
            e.prepare(rate, 512);
            render(&mut e, len, &events)
        };
        let mut e0 = PianoEngine::from_physical(synthetic(6000.0, 1, Some(above_max)));
        e0.prepare(rate, 512);
        e0.set_phantom_amount(0.0);
        let y0 = render(&mut e0, len, &events);
        let res = difference(&y1, &y0);
        assert!(
            res.iter().flatten().all(|&v| v == 0.0),
            "{rate} Hz: mode above max_partial_hz leaked into the phantom path"
        );

        // a longitudinal mode at or above 0.49 fs is cleanly culled
        let culled = PhantomModelData {
            max_partial_hz: 8000.0,
            dc_block_hz: 20.0,
            keys: {
                let mut keys: Vec<Vec<PhantomMode>> = vec![Vec::new(); KEYS];
                keys[0] = vec![PhantomMode {
                    freq_hz: 0.6 * rate,
                    sigma: 1.0,
                    gain: 1.0,
                    parity: PhantomParity::Even,
                }];
                keys
            },
        };
        let mut e = PianoEngine::from_physical(synthetic(100.0, 4, Some(culled)));
        e.prepare(rate, 512);
        let y1 = render(&mut e, len, &events);
        let mut e0 =
            PianoEngine::from_physical(synthetic(100.0, 4, Some(phantom_data(&[200.0], &[300.0]))));
        e0.prepare(rate, 512);
        e0.set_phantom_amount(0.0);
        let y0 = render(&mut e0, len, &events);
        let res = difference(&y1, &y0);
        assert!(
            res.iter().flatten().all(|&v| v == 0.0),
            "{rate} Hz: longitudinal mode at 0.6 fs was not culled"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 4. Tuning and live string edits
// ---------------------------------------------------------------------------------------------

#[test]
fn note_tune_shifts_the_phantom_peaks() {
    // A0 f1 = 100 Hz; the even phantom peak at 2f1 = 200 Hz must move by +100 cents under
    // Note Tune +100 cents (2^(100/1200)).
    let strike = |tune_cents: Option<f32>| {
        let mut e = configured(RATE, Some(phantom_data(&[200.0, 400.0], &[])), |r| {
            if let Some(c) = tune_cents {
                let mut edits = NoteEdits::default();
                assert!(edits.set(21, NoteField::Tune, c));
                r.set_note_edits(&edits);
            }
        });
        render(&mut e, samples(RATE, 1.0), &[(0, note_on(21, 110.0))])
    };
    let base = strike(None);
    let tuned = strike(Some(100.0));
    let wb = window(&base, RATE, 0.1, 1.0);
    let wt = window(&tuned, RATE, 0.1, 1.0);
    let fb = peak_hz(&wb[0], RATE, 200.0, 50);
    let ft = peak_hz(&wt[0], RATE, 200.0 * 2f64.powf(100.0 / 1200.0), 50);
    let moved = cents(fb, ft);
    assert!(
        (moved - 100.0).abs() < 5.0,
        "phantom peak moved {moved} cents ({fb} -> {ft} Hz)"
    );
}

#[test]
fn live_string_edits_swap_is_alloc_free_and_finite() {
    const BLOCK: usize = 96; // 2 ms
    let phantom = || phantom_data(&[200.0, 400.0], &[100.0, 300.0]);
    let requests = Arc::new(SettingsRequests::default());
    let mut e = PianoEngine::from_physical(synthetic(100.0, 4, Some(phantom())));
    e.activate(RATE, requests.clone()).expect("activate");
    render_with(&mut e, BLOCK, 4800, &[(0, note_on(21, 110.0))], true);

    let mut reference = PianoEngine::from_physical(synthetic(100.0, 4, Some(phantom())));
    reference
        .activate(RATE, Arc::new(SettingsRequests::default()))
        .expect("activate");
    render_with(
        &mut reference,
        BLOCK,
        4800,
        &[(0, note_on(21, 110.0))],
        true,
    );
    let before = render_with(&mut reference, BLOCK, 960, &[], true);
    let pk_before = peak(&before);

    let mut edits = StringEdits::default();
    assert!(edits.set(21, 0, StringField::Detune, 100.0));
    assert!(edits.set(21, 0, StringField::Inharmonicity, 2.0));
    requests.set_string_edits(&edits);

    let began = Instant::now();
    let mut heard: Stereo = [Vec::new(), Vec::new()];
    loop {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "string edits never applied"
        );
        sleep(Duration::from_millis(2));
        let got = render_with(&mut e, BLOCK, BLOCK, &[], true);
        let old = render_with(&mut reference, BLOCK, BLOCK, &[], true);
        for c in 0..2 {
            heard[c].extend_from_slice(&got[c]);
        }
        if peak(&difference(&got, &old)) > 1e-4 * pk_before {
            break;
        }
    }
    let after = render_with(&mut e, BLOCK, 2400, &[], true);
    for c in 0..2 {
        heard[c].extend_from_slice(&after[c]);
    }
    assert_finite(&heard, "live string edits");
    assert!(peak(&after) > 0.0, "the ringing note was lost");
    assert!(
        max_step(&heard) <= 2.0 * max_step(&before),
        "click at the swap"
    );
}

// ---------------------------------------------------------------------------------------------
// 5. Block-size independence and the 88-key stress test
// ---------------------------------------------------------------------------------------------

#[test]
fn block_sizes_1_64_and_513_agree() {
    let events = [
        (0, note_on(21, 110.0)),
        (samples(RATE, 0.1), note_on(24, 90.0)),
    ];
    let len = samples(RATE, 0.4);
    let mut outs = Vec::new();
    for block in [1usize, 64, 513] {
        let mut e = synthetic_engine(RATE, Some(phantom_data(&[200.0, 400.0], &[100.0, 300.0])));
        outs.push(render_with(&mut e, block, len, &events, false));
    }
    for (i, j) in [(0, 1), (1, 2), (0, 2)] {
        assert_close(&outs[i], &outs[j], 1e-4, "block-size independence");
    }
}

#[test]
fn all_88_keys_vel_127_stays_finite_and_bounded() {
    for rate in RATES {
        let mut e = synthetic_engine(rate, Some(phantom_data(&[200.0, 400.0], &[100.0, 300.0])));
        let events: Vec<(usize, Event)> = (0..KEYS)
            .map(|k| (0, note_on(FIRST_MIDI + k as u8, 127.0)))
            .collect();
        let y = render(&mut e, samples(rate, 0.5), &events);
        assert_finite(&y, &format!("88-key stress at {rate} Hz"));
        let pk = peak(&y);
        assert!(pk < 10.0, "{rate} Hz: unbounded output {pk}");
    }
}

// ---------------------------------------------------------------------------------------------
// 6. The committed v8 model
// ---------------------------------------------------------------------------------------------

fn golden_events() -> Vec<(usize, Event)> {
    v8_model()
        .1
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
    let out = v8_model().1.output();
    assert_eq!(out.shape()[1], 2);
    let n = out.shape()[0];
    [0, 1].map(|ch| (0..n).map(|t| out.at(&[t, ch])).collect())
}

#[test]
fn committed_v8_golden_matches_at_block_sizes_1_64_513() {
    use instruments_piano::dsp::{QualityLevel, QualityProfile, QualitySettings, Settings};

    let spec = v8_model().1.spec();
    let rate = f64::from(spec.rate_hz);
    let want = golden_output();
    let events = golden_events();
    let no_cull = Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                disable_culling: true,
                ..QualityProfile::ULTRA
            },
        },
        ..Settings::default()
    };
    let m = PhysicalModelData::new(&v8_model().0).expect("v8 engine layout");
    for block in [1usize, 64, 513] {
        let mut e = PianoEngine::from_physical(m.clone());
        e.prepare_with_settings(rate, no_cull);
        assert!(e.effective_quality().disable_culling);
        assert_eq!(e.oversample_factor(), 1);
        assert_eq!(e.phantom_amount(), 1.0);
        let got = render_with(&mut e, block, want[0].len(), &events, false);
        assert_close(
            &got,
            &want,
            spec.max_abs_error_rel_peak as f32,
            &format!("golden block {block}"),
        );
    }
}

#[test]
fn committed_v8_bass_has_phantom_and_treble_is_bit_identical() {
    let m = PhysicalModelData::new(&v8_model().0).expect("v8 layout");
    let phantom = m
        .phantom
        .as_ref()
        .expect("the committed v8 model has phantom");
    assert!(!phantom.keys[0].is_empty(), "A0 has phantom modes");
    assert!(
        phantom.keys[84 - usize::from(FIRST_MIDI)].is_empty(),
        "C6 has n_modes == 0"
    );
    let render_key = |key: u8, amount: f32| {
        let mut e = PianoEngine::from_physical(m.clone());
        e.prepare(RATE, 512);
        e.set_phantom_amount(amount);
        render(&mut e, samples(RATE, 0.5), &[(0, note_on(key, 127.0))])
    };
    // A0 vel 127: a measurable phantom difference between amount 1 and 0
    let a0_on = render_key(21, 1.0);
    let a0_off = render_key(21, 0.0);
    let res = difference(&a0_on, &a0_off);
    assert!(
        peak(&res) > 1e-6 * peak(&a0_on),
        "A0 phantom residual too small: {}",
        peak(&res)
    );
    // C6 vel 127: bit-identical (n_modes == 0)
    let c6_on = render_key(84, 1.0);
    let c6_off = render_key(84, 0.0);
    assert_eq!(
        c6_on, c6_off,
        "C6 must be bit-identical at any phantom amount"
    );
}

#[test]
fn committed_v8_realtime_safety() {
    let mut e = v8_engine(RATE);
    let len = samples(RATE, 1.0);
    let mut events: Vec<(usize, Event)> = Vec::new();
    // bass ff notes and chords
    for (at, key) in [
        (0, 21),
        (0, 24),
        (0, 28),
        (samples(RATE, 0.1), 21),
        (samples(RATE, 0.1), 25),
        (samples(RATE, 0.1), 28),
    ] {
        events.push((at, note_on(key, 127.0)));
    }
    // pedals
    events.push((samples(RATE, 0.2), Event::Sustain(1.0)));
    events.push((samples(RATE, 0.3), Event::Soft(1.0)));
    events.push((samples(RATE, 0.4), note_on(33, 110.0)));
    events.push((samples(RATE, 0.5), Event::Sustain(0.0)));
    events.push((samples(RATE, 0.6), Event::Sostenuto(true)));
    let (mut left, mut right) = (vec![0.0f32; len], vec![0.0f32; len]);
    let mut next = 0usize;
    let mut pos = 0usize;
    assert_no_alloc(|| {
        e.set_phantom_amount(1.5);
        while pos < len {
            let end = (pos + 64).min(len);
            let mut start = pos;
            while next < events.len() && events[next].0 < end {
                let at = events[next].0.max(start);
                e.render(&mut left[start..at], &mut right[start..at]);
                e.event(events[next].1);
                start = at;
                next += 1;
            }
            e.render(&mut left[start..end], &mut right[start..end]);
            pos = end;
        }
        e.set_phantom_amount(f32::NAN);
        e.set_phantom_amount(2.0);
        e.event(Event::AllNotesOff);
        e.render(&mut left[..4800], &mut right[..4800]);
    });
    assert_finite(&[left, right], "realtime safety");
}
