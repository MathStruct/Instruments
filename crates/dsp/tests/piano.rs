//! The piano engine (T-008) against the committed model's golden vectors, and its behaviour.

use std::path::PathBuf;
use std::sync::OnceLock;

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_dsp::piano::PianoModel;
use instruments_dsp::{Event, PianoEngine, Processor};
use instruments_model_format::piano::{EventKind, PianoGolden, PianoModelV5};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

fn model_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../models/piano/salamander-c5/2026-12-07-r4")
}

fn model() -> &'static (PianoModelV5, PianoGolden) {
    static M: OnceLock<(PianoModelV5, PianoGolden)> = OnceLock::new();
    M.get_or_init(|| {
        let m = PianoModelV5::load(&model_dir()).expect("committed model loads");
        let g = PianoGolden::load(&model_dir(), &m).expect("golden vectors load");
        (m, g)
    })
}

fn engine(rate: f64) -> PianoEngine {
    let mut e = PianoEngine::new(&model().0).expect("engine");
    e.prepare(rate, 512);
    e
}

/// The engine without the parametric attack (T-063), for what the modes alone must satisfy:
/// linearity, the contact's onset, the soft pedal's depth.
fn modal_engine(rate: f64) -> PianoEngine {
    let mut m = PianoModel::new(&model().0).expect("engine layout");
    m.attack = None;
    let mut e = PianoEngine::from_model(m);
    e.prepare(rate, 512);
    e
}

fn note_on(key: u8, midi_velocity: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: midi_velocity / 127.0,
    }
}

/// Renders `len` samples in blocks of `block`, applying `events` (sample, event) exactly at their
/// samples, the way the plugin does; `event` and `render` run with allocation forbidden.
fn render(
    e: &mut PianoEngine,
    block: usize,
    len: usize,
    events: &[(usize, Event)],
) -> [Vec<f32>; 2] {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let mut next = 0;
    let mut pos = 0;
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        assert_no_alloc(|| {
            while next < events.len() && events[next].0 < end {
                let at = events[next].0.max(start);
                e.render(&mut left[start..at], &mut right[start..at]);
                e.event(events[next].1);
                start = at;
                next += 1;
            }
            e.render(&mut left[start..end], &mut right[start..end]);
        });
        pos = end;
    }
    [left, right]
}

fn golden_events() -> Vec<(usize, Event)> {
    model()
        .1
        .events()
        .iter()
        .map(|g| {
            let ev = match g.kind {
                EventKind::NoteOn => note_on(g.key, g.velocity),
                EventKind::NoteOff => Event::NoteOff { key: g.key },
                EventKind::PedalDown => Event::Sustain(1.0),
                EventKind::PedalUp => Event::Sustain(0.0),
            };
            (g.sample as usize, ev)
        })
        .collect()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn matches_the_golden_vectors_at_every_block_size() {
    let (_, golden) = model();
    let spec = golden.spec();
    let out = golden.output();
    let (n, c) = (out.shape()[0], out.shape()[1]);
    assert_eq!(c, 2);
    let want: [Vec<f32>; 2] = [0, 1].map(|ch| (0..n).map(|t| out.at(&[t, ch])).collect());
    let pk = peak(&want[0]).max(peak(&want[1]));
    let tol = spec.max_abs_error_rel_peak as f32 * pk;
    let events = golden_events();
    for &block in &spec.block_sizes {
        let mut e = engine(f64::from(spec.rate_hz));
        let got = render(&mut e, block, n, &events);
        for ch in 0..2 {
            let (worst, at) = got[ch]
                .iter()
                .zip(&want[ch])
                .enumerate()
                .map(|(t, (g, w))| ((g - w).abs(), t))
                .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
            eprintln!(
                "block {block}, channel {ch}: max error {:.2e} of the peak",
                worst / pk
            );
            assert!(
                worst <= tol,
                "block {block}, channel {ch}: error {worst:.3e} at sample {at} > {tol:.3e} \
                 ({:.2e} of the peak)",
                worst / pk
            );
        }
    }
}

/// Energy of a signal in a window.
fn energy(x: &[f32]) -> f64 {
    x.iter().map(|v| f64::from(*v).powi(2)).sum()
}

#[test]
fn a_restrike_adds_to_the_ringing_state() {
    let rate = 48_000.0;
    let strike = 4_800;
    let len = 9_600;
    // the same note struck twice equals the sum of the two strikes alone (linear modes; the
    // attack's noise is not linear in its voices)
    let both = render(
        &mut modal_engine(rate),
        64,
        len,
        &[(0, note_on(60, 80.0)), (strike, note_on(60, 80.0))],
    );
    let first = render(&mut modal_engine(rate), 64, len, &[(0, note_on(60, 80.0))]);
    let second = render(
        &mut modal_engine(rate),
        64,
        len,
        &[(strike, note_on(60, 80.0))],
    );
    for t in 0..len {
        let sum = first[0][t] + second[0][t];
        assert!(
            (both[0][t] - sum).abs() <= 1e-5 * peak(&both[0]),
            "sample {t}"
        );
    }
}

/// Energy of key `key` in the last 0.1 s of a 1 s render after a note-on at 0 and the given
/// events at 0.2 s.
fn tail_energy(key: u8, release: &[Event]) -> f64 {
    let rate = 48_000.0;
    let mut events = vec![(0, note_on(key, 100.0))];
    events.extend(release.iter().map(|&e| (9_600, e)));
    // 3 s, the last 0.2 s: 2.6 s after the release, a damped C4 (T60 about 1.5 s, T-039) has
    // fallen by about 100 dB
    let y = render(&mut engine(rate), 64, 144_000, &events);
    energy(&y[0][134_400..])
}

#[test]
fn dampers_follow_key_and_pedal() {
    let held = tail_energy(60, &[]);
    let released = tail_energy(60, &[Event::NoteOff { key: 60 }]);
    let pedalled = tail_energy(60, &[Event::Sustain(1.0), Event::NoteOff { key: 60 }]);
    assert!(
        released < 1e-6 * held,
        "released {released:e} vs held {held:e}"
    );
    assert!(
        (pedalled / held - 1.0).abs() < 1e-6,
        "pedal holds the dampers off"
    );
    // E7 (MIDI 100) has no damper: releasing it changes nothing
    let e7_held = tail_energy(100, &[]);
    let e7_released = tail_energy(100, &[Event::NoteOff { key: 100 }]);
    assert!((e7_released / e7_held - 1.0).abs() < 1e-6);
}

/// T-010 D4: on the shipped model a strike with the soft pedal down is the pedal's depth (3 dB)
/// quieter, within 0.5 dB, over its first 0.1 s; at half travel half as much.
#[test]
fn the_soft_pedal_lowers_the_modes_by_its_depth() {
    // The depth is the modes' level (T-010 D4); the attack keeps T-050's slope below the first
    // layer, which since T-064's soft layers falls faster than the modes there (C6 at velocity
    // 30: 5.8 dB for the modes' 3), so it is measured on the modes alone.
    let rate = 48_000.0;
    for key in [33, 60, 84] {
        for vel in [30.0, 70.0, 110.0] {
            let level = |soft: f32| {
                let y = render(
                    &mut modal_engine(rate),
                    64,
                    4_800,
                    &[(0, Event::Soft(soft)), (0, note_on(key, vel))],
                );
                10.0 * (energy(&y[0]) + energy(&y[1])).log10()
            };
            let (up, half, down) = (level(0.0), level(0.5), level(1.0));
            eprintln!(
                "key {key} velocity {vel}: −{:.2} dB, half −{:.2} dB",
                up - down,
                up - half
            );
            assert!((up - down - 3.0).abs() < 0.5);
            assert!((up - half - 1.5).abs() < 0.5);
        }
    }
}

#[test]
fn a_released_key_goes_inactive() {
    let mut e = engine(48_000.0);
    assert!(!e.is_active());
    render(
        &mut e,
        64,
        4_800,
        &[(0, note_on(60, 100.0)), (2_400, Event::NoteOff { key: 60 })],
    );
    assert_eq!(e.active_keys(), 1);
    // the fitted damper (T-039, C4: T60 about 1.5 s) reaches −110 dBFS well within 4 s
    render(&mut e, 512, 192_000, &[]);
    assert!(!e.is_active(), "still {} keys active", e.active_keys());
}

#[test]
fn partials_above_nyquist_are_culled_at_lower_rates() {
    let at_48 = engine(48_000.0).modes();
    let at_44 = engine(44_100.0).modes();
    let at_96 = engine(96_000.0).modes();
    assert!(at_44 <= at_48 && at_48 <= at_96);
    // the model has partials between 22.05 and 24 kHz in the treble
    let max_f = model()
        .0
        .freq_hz()
        .data()
        .iter()
        .fold(0.0f32, |m, &f| m.max(f));
    if max_f >= 22_050.0 {
        assert!(
            at_44 < at_48,
            "no mode culled at 44.1 kHz although f_max = {max_f}"
        );
    }
    // and the engine renders at every rate without non-finite output
    for rate in [44_100.0, 96_000.0] {
        let y = render(
            &mut engine(rate),
            64,
            4_800,
            &[(0, note_on(108, 127.0)), (0, note_on(21, 127.0))],
        );
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) > 1e-3);
    }
}

#[test]
fn keys_off_the_keyboard_and_all_notes_off() {
    let mut e = engine(48_000.0);
    let y = render(
        &mut e,
        64,
        256,
        &[(0, note_on(20, 100.0)), (0, note_on(109, 100.0))],
    );
    assert_eq!(peak(&y[0]), 0.0);
    assert!(!e.is_active());
    render(
        &mut e,
        64,
        256,
        &[(0, note_on(60, 100.0)), (0, Event::Sustain(1.0))],
    );
    let y = render(&mut e, 64, 256, &[(0, Event::AllNotesOff)]);
    assert_eq!(peak(&y[0]), 0.0);
    assert!(!e.is_active());
    // a note-on with velocity 0 is a note-off
    let quiet = tail_energy(60, &[note_on(60, 0.0)]);
    let released = tail_energy(60, &[Event::NoteOff { key: 60 }]);
    assert_eq!(quiet, released);
}

#[test]
fn cloned_engine_renders_without_allocating() {
    let mut cloned = engine(48_000.0).clone();
    let mut left = [0.0; 64];
    let mut right = [0.0; 64];
    assert_no_alloc(|| {
        cloned.event(Event::NoteOn {
            key: 60,
            velocity: 0.8,
        });
        cloned.render(&mut left, &mut right);
    });
    assert!(left.iter().any(|sample| *sample != 0.0));
}

/// Largest sample-to-sample step of either channel over `range` (steps into each sample of it).
fn max_step(y: &[Vec<f32>; 2], range: std::ops::Range<usize>) -> f32 {
    y.iter()
        .flat_map(|ch| range.clone().map(move |t| (ch[t] - ch[t - 1]).abs()))
        .fold(0.0, f32::max)
}

/// The largest step from silence to the end of the hammer contact, relative to the largest step
/// after it (to 300 ms), may reach this. Not 1: the contact ends at the attack's peak, where
/// the steps are largest, and the rise adds its own slope, so a smooth onset lands near 1 —
/// at most 1.11 here (C4 at full velocity; the Julia reference gives the same, 5 of T-042's
/// 119 samples above 1). The impulse of format v1 gave 1.7–11 below C7.
const MAX_ONSET_STEP_RATIO: f32 = 1.25;

/// T-042 *Done when*: no click at the onset. Across the keyboard and at three velocities, the
/// first sample after a note-on is below 1 % of the note's peak (format v1's impulse: 44–99 %),
/// and the steps up to the end of the hammer contact stay within [`MAX_ONSET_STEP_RATIO`] of
/// the largest step after it.
/// The attack's largest sample over the hammer contact's first quarter, relative to its largest
/// over the following contact length (T-065).
const MAX_EARLY_ATTACK: f32 = 0.2;

#[test]
fn notes_start_without_a_click() {
    let rate = 48_000.0;
    let (t0, len) = (64, 14_464);
    let (j, _) = model();
    for key in [21u8, 48, 60, 69, 72, 96, 108] {
        let k = usize::from(key - 21);
        for velocity in [0.3f32, 0.6, 1.0] {
            // the modes' onset (T-042); the attack's noise starts at the strike by design (T-063)
            let y = render(
                &mut modal_engine(rate),
                64,
                len,
                &[(t0, Event::NoteOn { key, velocity })],
            );
            let pk = peak(&y[0]).max(peak(&y[1]));
            assert!(pk > 1e-4, "key {key}, velocity {velocity}: silent");
            assert!(y.iter().all(|ch| ch[..=t0].iter().all(|&v| v == 0.0)));
            let first = y[0][t0 + 1].abs().max(y[1][t0 + 1].abs());
            assert!(
                first < 0.01 * pk,
                "key {key}, velocity {velocity}: first sample {:.2} % of the peak",
                100.0 * first / pk
            );
            // the contact time of this note, from the layers (as the engine interpolates)
            let layers = j.velocity_layers().data();
            let vel = f64::from(velocity) * 127.0;
            let tc = |l: usize| f64::from(j.contact_s().at(&[l, k]));
            let i = layers.iter().rposition(|&l| f64::from(l) <= vel);
            let contact = match i {
                None => tc(0),
                Some(i) if i + 1 == layers.len() => tc(i),
                Some(i) => {
                    let (lo, hi) = (f64::from(layers[i]), f64::from(layers[i + 1]));
                    let w = (vel - lo) / (hi - lo);
                    (1.0 - w) * tc(i) + w * tc(i + 1)
                }
            };
            let end = t0 + (contact * rate).ceil() as usize;
            let onset = max_step(&y, t0 + 1..end + 1);
            let after = max_step(&y, end + 1..t0 + (0.3 * rate) as usize);
            assert!(
                onset <= MAX_ONSET_STEP_RATIO * after,
                "key {key}, velocity {velocity}: onset step {onset:.3e} > later step {after:.3e} \
                 (contact {:.2} ms)",
                1e3 * contact
            );
            // T-065: the attack's noise rises with the contact, it does not sound before the
            // modes: the whole note's first sample is silent too, and over the contact's first
            // quarter the noise stays within [`MAX_EARLY_ATTACK`] of its level over the next
            // contact length (C(1/4) = 0.09; an attack from the strike on gave 0.3–1.1)
            let full = render(
                &mut engine(rate),
                64,
                len,
                &[(t0, Event::NoteOn { key, velocity })],
            );
            let first = full[0][t0].abs().max(full[1][t0].abs());
            assert!(
                first == 0.0,
                "key {key}, velocity {velocity}: first sample with the attack {first:.2e}"
            );
            let attack: Vec<Vec<f32>> = (0..2)
                .map(|c| full[c].iter().zip(&y[c]).map(|(a, b)| a - b).collect())
                .collect();
            let quarter = ((contact * rate) / 4.0).floor() as usize;
            let level = |r: std::ops::Range<usize>| {
                attack
                    .iter()
                    .flat_map(|ch| ch[r.clone()].iter())
                    .fold(0.0f32, |m, v| m.max(v.abs()))
            };
            let early = level(t0..t0 + quarter + 1);
            let later = level(end..end + (end - t0));
            assert!(
                early <= MAX_EARLY_ATTACK * later,
                "key {key}, velocity {velocity}: attack {early:.2e} in the contact's first \
                 quarter, {later:.2e} after it (contact {:.2} ms)",
                1e3 * contact
            );
        }
    }
}
