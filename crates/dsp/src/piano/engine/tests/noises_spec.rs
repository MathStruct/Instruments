// Spec-driven tests for T-057 (mechanical noises, format v6), written from the specification
// alone, independently of the implementation.
//
// Fixtures: the committed v6 model with the attack removed. `Strings::Real` keeps the strings;
// `Strings::Muted` silences every strike (excite -400 dB) so that the output is the mechanical
// noise alone (release noise, pedal thumps).
#![allow(
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::similar_names,
    clippy::many_single_char_names
)]

use std::path::PathBuf;
use std::sync::OnceLock;

use super::*;
use crate::piano::model::PianoModel;
use assert_no_alloc::assert_no_alloc;
use instruments_model_format::piano::PianoModelV8;

const AUDIBLE: f32 = 1.0e-6;
const SILENT: f32 = 1.0e-9;

fn v6() -> &'static PianoModelV8 {
    static MODEL: OnceLock<PianoModelV8> = OnceLock::new();
    MODEL.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5/2026-12-09");
        PianoModelV8::load(&dir).expect("committed v6 model loads")
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Strings {
    Real,
    Muted,
}

fn fixture_at(strings: Strings, rate: f64) -> PianoEngine {
    let mut model = PianoModel::new(v6()).expect("v6 engine layout");
    model.attack = None;
    let layers = model.layers.len();
    match strings {
        Strings::Muted => {
            // Pure mechanical noise: strip modes so 30 s hold-time tests run in milliseconds.
            for key in &mut model.keys {
                key.modes.clear();
                key.excite_db.clear();
                key.tilt_db_per_velocity.clear();
                key.partial.clear();
                key.breath_excite_db.clear();
            }
        }
        Strings::Real => {
            // Keep partials 1–4 (all 146 pedal-breath modes and low fundamentals) so unit tests
            // stay fast under CI's parallel runner; full 60-partial integration lives in piano.rs.
            for key in &mut model.keys {
                let keep: Vec<usize> = key
                    .partial
                    .iter()
                    .enumerate()
                    .filter(|&(_, &p)| p <= 4)
                    .map(|(i, _)| i)
                    .collect();
                let old_n = key.modes.len();
                let new_n = keep.len();
                key.modes = keep.iter().map(|&i| key.modes[i]).collect();
                key.tilt_db_per_velocity =
                    keep.iter().map(|&i| key.tilt_db_per_velocity[i]).collect();
                key.partial = keep.iter().map(|&i| key.partial[i]).collect();
                key.breath_excite_db = keep.iter().map(|&i| key.breath_excite_db[i]).collect();
                let mut new_excite = Vec::with_capacity(layers * new_n);
                for v in 0..layers {
                    for &i in &keep {
                        new_excite.push(key.excite_db[v * old_n + i]);
                    }
                }
                key.excite_db = new_excite;
            }
        }
    }
    let mut e = PianoEngine::from_model(model);
    e.prepare(rate, 512);
    e.set_sympathetic_amount(0.0);
    e
}

fn fixture(strings: Strings) -> PianoEngine {
    fixture_at(strings, RATE)
}

fn at(seconds: f64) -> usize {
    (seconds * RATE).round() as usize
}

fn strike(key: u8, velocity: f32) -> Event {
    Event::NoteOn { key, velocity }
}

fn off(key: u8) -> Event {
    Event::NoteOff { key }
}

/// Renders `len` samples in blocks of `block`, applying `events` (sorted by sample) exactly at
/// their samples.
fn run(e: &mut PianoEngine, block: usize, len: usize, events: &[(usize, Event)]) -> [Vec<f32>; 2] {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let (mut next, mut pos) = (0, 0);
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        assert_no_alloc(|| {
            while next < events.len() && events[next].0 < end {
                let when = events[next].0.max(start);
                e.render(&mut left[start..when], &mut right[start..when]);
                e.event(events[next].1);
                start = when;
                next += 1;
            }
            e.render(&mut left[start..end], &mut right[start..end]);
        });
        pos = end;
    }
    [left, right]
}

fn advance(e: &mut PianoEngine, seconds: f64) -> [Vec<f32>; 2] {
    run(e, 64, at(seconds), &[])
}

fn slice(out: &[Vec<f32>; 2], from: f64, to: f64) -> [&[f32]; 2] {
    let a = at(from).min(out[0].len());
    let b = at(to).min(out[0].len());
    [&out[0][a..b], &out[1][a..b]]
}

fn peak_of(x: &[f32]) -> f32 {
    x.iter().fold(0.0_f32, |m, v| m.max(v.abs()))
}

fn peak_in(out: &[Vec<f32>; 2], from: f64, to: f64) -> f32 {
    slice(out, from, to)
        .iter()
        .fold(0.0, |m, c| m.max(peak_of(c)))
}

fn energy_in(out: &[Vec<f32>; 2], from: f64, to: f64) -> f64 {
    slice(out, from, to)
        .iter()
        .flat_map(|c| c.iter())
        .map(|v| f64::from(*v).powi(2))
        .sum()
}

fn max_diff(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]) -> f32 {
    assert_eq!(a[0].len(), b[0].len());
    (0..2)
        .flat_map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| (x - y).abs()))
        .fold(0.0, f32::max)
}

fn scaled(a: &[Vec<f32>; 2], k: f32) -> [Vec<f32>; 2] {
    [
        a[0].iter().map(|v| v * k).collect(),
        a[1].iter().map(|v| v * k).collect(),
    ]
}

fn all_finite(out: &[Vec<f32>; 2]) -> bool {
    out.iter().flatten().all(|v| v.is_finite())
}

/// A strike at 0 and its release at 0.1 s on the muted piano, key noise only.
fn muted_release(key: u8, release: Event, seconds: f64) -> [Vec<f32>; 2] {
    let mut e = fixture(Strings::Muted);
    e.set_pedal_noise_amount(0.0);
    run(
        &mut e,
        64,
        at(seconds),
        &[(0, strike(key, 0.8)), (at(0.1), release)],
    )
}

// ───────────────────────────── amounts ─────────────────────────────

#[test]
fn noise_amount_constants_and_defaults() {
    assert_eq!(PianoEngine::RELEASE_NOISE_MIN, 0.0);
    assert_eq!(PianoEngine::RELEASE_NOISE_MAX, 2.0);
    assert_eq!(PianoEngine::RELEASE_NOISE_DEFAULT, 1.0);
    assert_eq!(PianoEngine::PEDAL_NOISE_MIN, 0.0);
    assert_eq!(PianoEngine::PEDAL_NOISE_MAX, 2.0);
    assert_eq!(PianoEngine::PEDAL_NOISE_DEFAULT, 1.0);
    let e = fixture(Strings::Real);
    assert_eq!(e.release_noise_amount(), 1.0);
    assert_eq!(e.pedal_noise_amount(), 1.0);
}

#[test]
fn noise_amounts_clamp_and_treat_nan_as_zero() {
    let mut e = fixture(Strings::Real);
    for (input, want) in [
        (f32::NAN, 0.0),
        (-1.0, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (0.0, 0.0),
        (0.5, 0.5),
        (1.0, 1.0),
        (2.0, 2.0),
        (3.0, 2.0),
        (f32::INFINITY, 2.0),
    ] {
        e.set_release_noise_amount(input);
        assert_eq!(e.release_noise_amount(), want, "release {input}");
        e.set_pedal_noise_amount(input);
        assert_eq!(e.pedal_noise_amount(), want, "pedal {input}");
    }
}

#[test]
fn noise_amounts_survive_reset_all_notes_off_and_prepare() {
    let mut e = fixture(Strings::Real);
    e.set_release_noise_amount(1.5);
    e.set_pedal_noise_amount(0.25);
    e.reset();
    e.event(Event::AllNotesOff);
    assert_eq!(e.release_noise_amount(), 1.5);
    assert_eq!(e.pedal_noise_amount(), 0.25);
    e.prepare(48_000.0, 256);
    assert_eq!(e.release_noise_amount(), 1.5);
    assert_eq!(e.pedal_noise_amount(), 0.25);
}

// ───────────────────────────── key release noise ─────────────────────────────

#[test]
fn release_noise_fires_on_note_off_on_every_third_key_of_the_keyboard() {
    let mut e = fixture(Strings::Muted);
    e.set_pedal_noise_amount(0.0);
    for key in (FIRST_MIDI..=108).step_by(3) {
        e.event(strike(key, 0.8));
        let held = advance(&mut e, 0.1);
        assert!(
            peak_in(&held, 0.02, 0.1) < SILENT,
            "key {key}: silent while held"
        );
        e.event(off(key));
        let released = advance(&mut e, 0.15);
        assert!(peak_in(&released, 0.0, 0.15) > AUDIBLE, "key {key}");
        e.event(Event::AllNotesOff);
    }
}

#[test]
fn release_noise_fires_under_the_sustain_pedal_and_on_undamped_treble_keys() {
    for key in [60u8, 90, 108] {
        for pedal in [false, true] {
            let mut e = fixture(Strings::Muted);
            e.set_pedal_noise_amount(0.0);
            let mut events = Vec::new();
            if pedal {
                events.push((0, Event::Sustain(1.0)));
            }
            events.push((10, strike(key, 0.8)));
            events.push((at(0.1), off(key)));
            let out = run(&mut e, 64, at(0.5), &events);
            assert!(
                peak_in(&out, 0.03, 0.09) < SILENT,
                "key {key} pedal {pedal}: nothing before the release"
            );
            assert!(
                peak_in(&out, 0.1, 0.4) > AUDIBLE,
                "key {key} pedal {pedal}: release noise"
            );
        }
    }
}

#[test]
fn note_on_with_zero_velocity_releases_like_note_off() {
    let a = muted_release(60, off(60), 0.6);
    let b = muted_release(60, strike(60, 0.0), 0.6);
    assert!(peak_in(&a, 0.1, 0.4) > AUDIBLE);
    assert_eq!(max_diff(&a, &b), 0.0, "same release, same noise");
}

#[test]
fn release_noise_does_not_fire_without_a_held_key() {
    // a second NoteOff of an already released key, once the first release has finished
    let mut e = fixture(Strings::Muted);
    e.set_pedal_noise_amount(0.0);
    let out = run(
        &mut e,
        64,
        at(3.0),
        &[(0, strike(60, 0.8)), (at(0.1), off(60)), (at(2.0), off(60))],
    );
    assert!(
        peak_in(&out, 0.1, 0.5) > AUDIBLE,
        "the first release sounds"
    );
    assert!(peak_in(&out, 2.0, 3.0) < SILENT, "the duplicate is silent");
    assert!(!e.is_active());

    // never struck, out-of-range keys, zero-velocity note-ons of a key that is not held
    let mut e = fixture(Strings::Muted);
    let out = run(
        &mut e,
        64,
        at(0.5),
        &[
            (0, off(60)),
            (10, off(20)),
            (20, off(109)),
            (30, strike(60, 0.0)),
            (40, strike(100, 0.0)),
            (50, strike(20, 0.0)),
        ],
    );
    assert!(peak_in(&out, 0.0, 0.5) < SILENT);
    assert!(!e.is_active());
}

#[test]
fn release_noise_does_not_fire_after_choke_all_notes_off_or_reset() {
    for stop in 0..3 {
        let mut e = fixture(Strings::Muted);
        e.set_pedal_noise_amount(0.0);
        e.event(strike(60, 0.8));
        advance(&mut e, 0.05);
        match stop {
            0 => e.choke(60),
            1 => e.event(Event::AllNotesOff),
            _ => e.reset(),
        }
        advance(&mut e, 0.05);
        e.event(off(60));
        let out = advance(&mut e, 1.0);
        assert!(peak_in(&out, 0.0, 1.0) < SILENT, "stop {stop}");
    }
}

#[test]
fn choke_all_notes_off_and_reset_stop_a_running_release_at_once() {
    for stop in 0..3 {
        let mut e = fixture(Strings::Muted);
        e.set_pedal_noise_amount(0.0);
        e.event(strike(60, 0.8));
        advance(&mut e, 0.1);
        e.event(off(60));
        let before = advance(&mut e, 0.03);
        assert!(
            peak_in(&before, 0.0, 0.03) > AUDIBLE,
            "stop {stop}: running"
        );
        match stop {
            0 => e.choke(60),
            1 => e.event(Event::AllNotesOff),
            _ => e.reset(),
        }
        let after = advance(&mut e, 0.5);
        assert!(peak_in(&after, 0.0, 0.5) < SILENT, "stop {stop}: stopped");
        assert!(!e.is_active(), "stop {stop}");
    }
}

fn release_energy(key: u8, velocity: f32, hold: f64) -> f64 {
    let mut e = fixture(Strings::Muted);
    e.set_pedal_noise_amount(0.0);
    e.event(strike(key, velocity));
    advance(&mut e, hold);
    e.event(off(key));
    energy_in(&advance(&mut e, 1.0), 0.0, 1.0)
}

#[test]
fn release_noise_follows_the_strike_velocity() {
    let soft = release_energy(60, 0.25, 0.1);
    let loud = release_energy(60, 1.0, 0.1);
    assert!(soft > 0.0);
    assert!(loud > 1.5 * soft, "{loud} vs {soft}");
}

#[test]
fn release_noise_decays_with_the_hold_time_but_a_long_held_key_still_sounds() {
    let short = release_energy(60, 0.8, 0.1);
    let two = release_energy(60, 0.8, 2.0);
    let long = release_energy(60, 0.8, 30.0);
    assert!(two < short, "held 2 s is quieter: {two} vs {short}");
    assert!(long > 0.0, "held 30 s is not silent");
    assert!(
        long <= two * 1.0001,
        "never louder than held 2 s: {long} vs {two}"
    );
    // the manifest caps the decay at 60 dB (amplitude), i.e. 1e-6 in energy
    assert!(
        long >= short * 1.0e-6,
        "bounded by the maximum decay: {long} vs {short}"
    );
}

fn release_out(amount: f32) -> [Vec<f32>; 2] {
    let mut e = fixture(Strings::Muted);
    e.set_pedal_noise_amount(0.0);
    e.set_release_noise_amount(amount);
    run(
        &mut e,
        64,
        at(0.6),
        &[(0, strike(60, 0.8)), (at(0.1), off(60))],
    )
}

#[test]
fn release_noise_amount_scales_the_amplitude_linearly() {
    let one = release_out(1.0);
    assert!(peak_in(&one, 0.1, 0.5) > AUDIBLE);
    assert!(max_diff(&release_out(2.0), &scaled(&one, 2.0)) <= 1.0e-6);
    assert!(max_diff(&release_out(0.5), &scaled(&one, 0.5)) <= 1.0e-6);
    let zero = release_out(0.0);
    assert!(
        peak_in(&zero, 0.0, 0.6) < SILENT,
        "amount 0 silences it completely"
    );
}

#[test]
fn release_noise_keeps_the_piano_active_until_it_has_finished() {
    let mut e = fixture(Strings::Muted);
    e.set_pedal_noise_amount(0.0);
    e.event(strike(60, 0.8));
    advance(&mut e, 0.2);
    e.event(off(60));
    advance(&mut e, 0.02);
    assert!(e.is_active(), "the release noise is sounding");
    advance(&mut e, 3.0);
    assert!(!e.is_active(), "finished");
}

// ───────────────────────────── pedal noise ─────────────────────────────

fn pedal_run(events: &[(usize, Event)], seconds: f64) -> [Vec<f32>; 2] {
    let mut e = fixture(Strings::Real);
    run(&mut e, 64, at(seconds), events)
}

#[test]
fn pedal_down_sounds_and_breath_rings_without_lighting_any_key() {
    let mut e = fixture(Strings::Real);
    e.event(Event::Sustain(1.0));
    let mut all = vec![];
    for _ in 0..13 {
        all.push(advance(&mut e, 0.1));
        assert_eq!(e.active_keys(), 0);
        assert!(e.key_states().all(|k| !k.sounding && !k.held));
    }
    let out = [
        all.iter().flat_map(|o| o[0].clone()).collect::<Vec<_>>(),
        all.iter().flat_map(|o| o[1].clone()).collect::<Vec<_>>(),
    ];
    assert!(peak_in(&out, 0.0, 0.5) > AUDIBLE, "thump");
    assert!(
        peak_in(&out, 0.6, 1.2) > AUDIBLE,
        "string breath past the thump"
    );
    assert!(e.is_active(), "still breathing");
}

#[test]
fn pedal_up_makes_noise_and_damps_the_breath_faster_than_leaving_it_down() {
    let held = pedal_run(&[(0, Event::Sustain(1.0))], 3.0);
    let released = pedal_run(
        &[(0, Event::Sustain(1.0)), (at(1.0), Event::Sustain(0.0))],
        3.0,
    );
    assert!(peak_in(&released, 1.0, 1.5) > AUDIBLE, "pedal-up noise");
    let (a, b) = (energy_in(&released, 2.0, 3.0), energy_in(&held, 2.0, 3.0));
    assert!(b > 0.0);
    assert!(a < 0.5 * b, "damped breath: {a} vs {b}");
}

#[test]
fn a_quick_press_and_release_leaves_no_breath() {
    let down = pedal_run(&[(0, Event::Sustain(1.0))], 1.6);
    let quick = pedal_run(
        &[(0, Event::Sustain(1.0)), (at(0.05), Event::Sustain(0.0))],
        1.6,
    );
    let (a, b) = (energy_in(&quick, 1.0, 1.6), energy_in(&down, 1.0, 1.6));
    assert!(a < 0.5 * b, "{a} vs {b}");
}

#[test]
fn jitter_around_half_start_does_not_machine_gun_the_pedal_noise() {
    let single = pedal_run(&[(0, Event::Sustain(0.42))], 1.5);
    let reference = energy_in(&single, 0.0, 1.5);
    assert!(reference > 0.0);
    // Jitter within the hysteresis band (0.30..0.40 around half_start = 0.35) or around the
    // down edge (0.39..0.41) must not retrigger pedal noise.
    for (low, high, bound) in [(0.39, 0.41, 1.5), (0.31, 0.39, 1.5), (0.34, 0.36, 1.5)] {
        let mut events = vec![(0, Event::Sustain(0.42))];
        for i in 1..=50usize {
            let travel = if i % 2 == 1 { low } else { high };
            events.push((at(0.002 * i as f64), Event::Sustain(travel)));
        }
        let jitter = pedal_run(&events, 1.5);
        assert!(all_finite(&jitter));
        let energy = energy_in(&jitter, 0.0, 1.5);
        assert!(
            energy <= bound * reference,
            "{low}..{high}: {energy} vs {reference}"
        );
    }
}

#[test]
fn rapid_same_direction_crossings_are_debounced() {
    let cycle = pedal_run(
        &[(0, Event::Sustain(1.0)), (at(0.2), Event::Sustain(0.0))],
        1.5,
    );
    let mut events = Vec::new();
    for i in 0..11usize {
        events.push((
            at(0.004 * i as f64),
            Event::Sustain(if i % 2 == 0 { 1.0 } else { 0.0 }),
        ));
    }
    let toggled = pedal_run(&events, 1.5);
    assert!(all_finite(&toggled));
    let (a, b) = (peak_in(&toggled, 0.0, 1.5), peak_in(&cycle, 0.0, 1.5));
    assert!(a > 0.0);
    assert!(a <= 2.5 * b, "{a} vs {b}");
}

#[test]
fn a_slow_sweep_is_gentler_than_a_stomp() {
    let stomp = pedal_run(&[(0, Event::Sustain(1.0))], 2.0);
    let events: Vec<_> = (0..=100usize)
        .map(|i| (at(0.01 * i as f64), Event::Sustain(i as f32 / 100.0)))
        .collect();
    let sweep = pedal_run(&events, 2.0);
    let (slow, fast) = (peak_in(&sweep, 0.0, 2.0), peak_in(&stomp, 0.0, 2.0));
    assert!(slow > 0.0, "a sweep still sounds");
    assert!(slow < fast, "{slow} vs {fast}");
}

#[test]
fn pedal_noise_amount_zero_is_silent_and_two_doubles_the_amplitude() {
    let events = [(0, Event::Sustain(1.0)), (at(1.0), Event::Sustain(0.0))];
    let with = |amount: f32| {
        let mut e = fixture(Strings::Real);
        e.set_pedal_noise_amount(amount);
        run(&mut e, 64, at(2.5), &events)
    };
    let one = with(1.0);
    assert!(peak_in(&one, 0.0, 2.5) > AUDIBLE);
    assert!(
        peak_in(&with(0.0), 0.0, 2.5) < SILENT,
        "no notes: total silence"
    );
    // Active breath keys scale linearly; quiet damped breath tails can prune at ACTIVITY_THRESHOLD
    // (~3.2e-6 per key) slightly earlier at 1.0 than at 2.0.
    let tol = 1.0e-3 * peak_in(&one, 0.0, 2.5) + 10.0 * ACTIVITY_THRESHOLD;
    let diff = max_diff(&with(2.0), &scaled(&one, 2.0));
    assert!(
        diff <= tol,
        "diff={diff:.3e} tol={tol:.3e} peak={:.3e}",
        peak_in(&one, 0.0, 2.5)
    );
}

#[test]
fn the_two_amounts_are_independent() {
    let events = [(0, Event::Sustain(1.0)), (at(1.0), Event::Sustain(0.0))];
    let run_with = |release: f32| {
        let mut e = fixture(Strings::Real);
        e.set_release_noise_amount(release);
        run(&mut e, 64, at(1.5), &events)
    };
    assert!(
        peak_in(&run_with(0.0), 0.0, 1.5) > AUDIBLE,
        "pedal noise stays"
    );
    assert_eq!(
        max_diff(&run_with(0.0), &run_with(2.0)),
        0.0,
        "no key was released"
    );
}

#[test]
fn soft_and_sostenuto_pedals_make_no_noise() {
    let mut e = fixture(Strings::Real);
    let out = run(
        &mut e,
        64,
        at(0.6),
        &[
            (0, Event::Soft(1.0)),
            (at(0.1), Event::Sostenuto(true)),
            (at(0.2), Event::Soft(0.0)),
            (at(0.3), Event::Sostenuto(false)),
        ],
    );
    assert!(peak_in(&out, 0.0, 0.6) < SILENT);
    assert!(!e.is_active());
}

#[test]
fn pedal_noise_keeps_the_piano_active_until_it_has_finished() {
    let mut e = fixture(Strings::Real);
    e.event(Event::Sustain(1.0));
    advance(&mut e, 0.15);
    assert!(e.is_active());
    e.event(Event::Sustain(0.0));
    advance(&mut e, 5.0);
    assert!(!e.is_active());
}

// ───────────────────────────── determinism ─────────────────────────────

fn scenario() -> Vec<(usize, Event)> {
    let mut v = vec![
        (0, strike(60, 0.7)),
        (0, strike(90, 0.9)),
        (at(0.01), strike(40, 0.5)),
        (at(0.2), off(60)),
        (at(0.25), Event::Sustain(1.0)),
        (at(0.3), off(90)),
        (at(0.35), strike(40, 0.0)),
    ];
    for i in 1..=10usize {
        v.push((
            at(0.4 + 0.01 * i as f64),
            Event::Sustain(1.0 - i as f32 / 10.0),
        ));
    }
    v.push((at(0.6), Event::Sustain(1.0)));
    v.push((at(0.7), Event::Sustain(0.0)));
    v
}

#[test]
fn rendering_is_independent_of_the_block_size() {
    let events = scenario();
    let render_at = |block: usize| {
        let mut e = fixture(Strings::Real);
        run(&mut e, block, at(1.0), &events)
    };
    let reference = render_at(64);
    assert!(peak_in(&reference, 0.0, 1.0) > AUDIBLE);
    for block in [1, 513] {
        let d = max_diff(&render_at(block), &reference);
        assert!(d <= 1.0e-5, "block {block}: {d}");
    }
}

#[test]
fn reset_makes_the_second_render_bit_identical() {
    let events = scenario();
    let mut e = fixture(Strings::Real);
    let first = run(&mut e, 64, at(1.0), &events);
    e.reset();
    let second = run(&mut e, 64, at(1.0), &events);
    assert_eq!(first, second);
}

#[test]
fn stress_of_all_keys_released_and_a_pumped_pedal_stays_finite_at_every_rate() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let mut e = fixture_at(Strings::Real, rate);
        e.set_sympathetic_amount(1.0);
        e.set_release_noise_amount(2.0);
        e.set_pedal_noise_amount(2.0);
        let s = |seconds: f64| (seconds * rate).round() as usize;
        let mut events = Vec::new();
        for key in FIRST_MIDI..=108 {
            events.push((s(0.001), strike(key, 1.0)));
            events.push((s(0.1), off(key)));
        }
        for i in 0..12usize {
            let travel = if i % 2 == 0 { 1.0 } else { 0.0 };
            events.push((s(0.02 * i as f64), Event::Sustain(travel)));
        }
        events.sort_by_key(|e| e.0);
        let out = run(&mut e, 128, s(0.25), &events);
        assert!(all_finite(&out), "{rate} Hz");
        assert!(out.iter().flatten().all(|v| v.abs() < 100.0), "{rate} Hz");
    }
}
