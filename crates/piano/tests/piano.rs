//! The piano engine (T-008) against the committed model's golden vectors, and its behaviour.

use std::path::PathBuf;
use std::sync::OnceLock;

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{PianoModel, QualityLevel, QualityProfile, QualitySettings, Settings};
use instruments_piano::model_file::{EventKind, PianoGolden, PianoModelV8};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

fn model_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../models/piano/salamander-c5/2026-12-18")
}

fn model() -> &'static (PianoModelV8, PianoGolden) {
    static M: OnceLock<(PianoModelV8, PianoGolden)> = OnceLock::new();
    M.get_or_init(|| {
        let m = PianoModelV8::load(&model_dir()).expect("committed model loads");
        let g = PianoGolden::load(&model_dir(), &m).expect("golden vectors load");
        (m, g)
    })
}

fn engine(rate: f64) -> PianoEngine {
    let mut e = PianoEngine::new(&model().0).expect("engine");
    e.prepare(rate, 512);
    e
}

/// The engine with only modal excitation, for linearity, contact onset and soft pedal depth.
fn modal_engine(rate: f64) -> PianoEngine {
    let mut m = PianoModel::new(&model().0).expect("engine layout");
    m.attack = None;
    m.noises = None;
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
                EventKind::SustainTravel => Event::Sustain(g.velocity),
                EventKind::SoftTravel => Event::Soft(g.velocity),
                EventKind::Sostenuto => Event::Sostenuto(g.velocity >= 0.5),
            };
            (g.sample as usize, ev)
        })
        .collect()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn student_model_matches_the_golden_vectors_at_every_block_size() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-student/2026-12-14");
    let m = PianoModelV8::load(&dir).expect("T-094 student model loads");
    let g = PianoGolden::load(&dir, &m).expect("T-094 student golden vectors load");
    let man = m.manifest();
    assert_eq!(man.format_version, 8);
    assert_eq!(man.model, "measured-modal");
    assert_eq!(man.license, "CC-BY-4.0");
    assert!(man.fit.tasks.iter().any(|t| t == "T-094"));
    assert!(
        man.sources.iter().any(|s| {
            s.author
                .as_deref()
                .is_some_and(|a| a.contains("quality=reference"))
                && s.sha256.as_deref().is_some_and(|h| h.len() == 64)
        }),
        "student manifest must carry teacher provenance with sha256 and quality=reference"
    );
    assert_matches_golden(&m, &g, "student");
}

fn no_cull_settings() -> Settings {
    Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                disable_culling: true,
                ..QualityProfile::ULTRA
            },
        },
        ..Settings::default()
    }
}

/// Plays the golden events of `g` with `m` at every block size and compares the output.
fn assert_matches_golden(m: &PianoModelV8, g: &PianoGolden, label: &str) {
    let spec = g.spec();
    let out = g.output();
    let (n, c) = (out.shape()[0], out.shape()[1]);
    assert_eq!(c, 2);
    let want: [Vec<f32>; 2] = [0, 1].map(|ch| (0..n).map(|t| out.at(&[t, ch])).collect());
    let pk = peak(&want[0]).max(peak(&want[1]));
    let tol = spec.max_abs_error_rel_peak as f32 * pk;
    let events: Vec<(usize, Event)> = g
        .events()
        .iter()
        .map(|ev| {
            let e = match ev.kind {
                EventKind::NoteOn => note_on(ev.key, ev.velocity),
                EventKind::NoteOff => Event::NoteOff { key: ev.key },
                EventKind::PedalDown => Event::Sustain(1.0),
                EventKind::PedalUp => Event::Sustain(0.0),
                EventKind::SustainTravel => Event::Sustain(ev.velocity),
                EventKind::SoftTravel => Event::Soft(ev.velocity),
                EventKind::Sostenuto => Event::Sostenuto(ev.velocity >= 0.5),
            };
            (ev.sample as usize, e)
        })
        .collect();
    let no_cull = no_cull_settings();
    for &block in &spec.block_sizes {
        let mut e = PianoEngine::new(m).expect("engine");
        e.prepare_with_settings(f64::from(spec.rate_hz), no_cull);
        assert!(e.effective_quality().disable_culling);
        assert_eq!(e.oversample_factor(), 1);
        e.set_sympathetic_amount(0.0);
        let got = render(&mut e, block, n, &events);
        for ch in 0..2 {
            assert!(
                got[ch].iter().all(|s| s.is_finite()),
                "{label} block {block}, channel {ch}: non-finite sample"
            );
            let (worst, at) = got[ch]
                .iter()
                .zip(&want[ch])
                .enumerate()
                .map(|(t, (gv, wv))| ((gv - wv).abs(), t))
                .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
            assert!(
                worst <= tol,
                "{label} block {block}, channel {ch}: error {worst:.3e} at sample {at} > {tol:.3e}"
            );
        }
    }
}

#[test]
fn matches_the_golden_vectors_at_every_block_size() {
    let (m, golden) = model();
    let spec = golden.spec();
    let out = golden.output();
    let (n, c) = (out.shape()[0], out.shape()[1]);
    assert_eq!(c, 2);
    let want: [Vec<f32>; 2] = [0, 1].map(|ch| (0..n).map(|t| out.at(&[t, ch])).collect());
    let pk = peak(&want[0]).max(peak(&want[1]));
    let tol = spec.max_abs_error_rel_peak as f32 * pk;
    let events = golden_events();
    let no_cull = no_cull_settings();
    for &block in &spec.block_sizes {
        let mut e = PianoEngine::new(m).expect("engine");
        e.prepare_with_settings(f64::from(spec.rate_hz), no_cull);
        assert!(e.effective_quality().disable_culling);
        assert_eq!(e.oversample_factor(), 1);
        e.set_sympathetic_amount(0.0);
        let got = render(&mut e, block, n, &events);
        for ch in 0..2 {
            assert!(
                got[ch].iter().all(|s| s.is_finite()),
                "block {block}, channel {ch}: non-finite sample"
            );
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
    // Keep the bridge topology fixed so activity pruning on other keys cannot affect the sum.
    let mut e = modal_engine(rate);
    e.set_sympathetic_amount(0.0);
    let both = render(
        &mut e.clone(),
        64,
        len,
        &[(0, note_on(60, 80.0)), (strike, note_on(60, 80.0))],
    );
    let first = render(&mut e.clone(), 64, len, &[(0, note_on(60, 80.0))]);
    let second = render(&mut e, 64, len, &[(strike, note_on(60, 80.0))]);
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
fn tail_energy(key: u8, release: &[Event], sympathetic: f32) -> f64 {
    let rate = 48_000.0;
    let mut events = vec![(0, note_on(key, 100.0))];
    events.extend(release.iter().map(|&e| (9_600, e)));
    // 3 s, the last 0.2 s: 2.6 s after the release, a damped C4 (T60 about 1.5 s, T-039) has
    // fallen by about 100 dB
    let mut e = engine(rate);
    e.set_sympathetic_amount(sympathetic);
    e.set_pedal_noise_amount(0.0);
    e.set_release_noise_amount(0.0);
    let y = render(&mut e, 64, 144_000, &events);
    energy(&y[0][134_400..])
}

#[test]
fn dampers_follow_key_and_pedal() {
    let release = Event::NoteOff { key: 60 };
    let pedal = [Event::Sustain(1.0), release];
    let held = tail_energy(60, &[], 0.0);
    let released = tail_energy(60, &[release], 0.0);
    let pedalled = tail_energy(60, &pedal, 0.0);
    assert!(
        released < 1e-6 * held,
        "released {released:e} vs held {held:e}"
    );
    assert_eq!(pedalled / held, 1.0, "pedal holds the dampers off");
    let held = tail_energy(60, &[], 1.0);
    let pedalled = tail_energy(60, &pedal, 1.0);
    assert!(
        pedalled > held,
        "sympathetic tail {pedalled:e} vs held {held:e}"
    );
    // E7 (MIDI 100) has no damper: releasing it changes nothing.
    let e7_held = tail_energy(100, &[], 0.0);
    let e7_released = tail_energy(100, &[Event::NoteOff { key: 100 }], 0.0);
    assert!((e7_released / e7_held - 1.0).abs() < 1e-6);
}

/// T-010 D4: on the shipped model a strike with the soft pedal down is the pedal's depth (3 dB)
/// quieter, within 0.5 dB, over its first 0.1 s; at half travel half as much.
#[test]
fn the_soft_pedal_lowers_the_modes_by_its_depth() {
    // The depth is the modes' level (T-010 D4); the attack keeps T-050's slope below the first
    // layer, which since T-064's soft layers falls faster than the modes there (C6 at velocity
    // 30: 5.8 dB for the modes' 3), so it is measured on the modes alone. The strike level the
    // depth is read from sums the modes' powers, while T-109's fast partial 1 sounds in phase with
    // the prompt and its share changes between the soft layers (C6: none at v1, −13 dB at v2): at
    // velocity 30 the top keys' depth is off by up to 1 dB (C6 3.50, C7 3.98 dB), as T-062 found for C4.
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
            let tol = if key == 84 { 1.0 } else { 0.5 };
            assert!((up - down - 3.0).abs() < tol);
            assert!((up - half - 1.5).abs() < tol);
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
    let quiet = tail_energy(60, &[note_on(60, 0.0)], 1.0);
    let released = tail_energy(60, &[Event::NoteOff { key: 60 }], 1.0);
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
            let jm = j.measured().unwrap();
            let layers = jm.velocity_layers().data();
            let vel = f64::from(velocity) * 127.0;
            let tc = |l: usize| f64::from(jm.contact_s().at(&[l, k]));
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

mod sympathetic_spec {
    use super::*;

    const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];

    fn engine(rate: f64) -> PianoEngine {
        let mut engine = super::engine(rate);
        engine.set_release_noise_amount(0.0);
        engine.set_pedal_noise_amount(0.0);
        engine
    }

    fn span_energy(out: &[Vec<f32>; 2], from: usize, to: usize) -> f64 {
        energy(&out[0][from..to]) + energy(&out[1][from..to])
    }
    fn finite(out: &[Vec<f32>; 2]) -> bool {
        out.iter().all(|c| c.iter().all(|v| v.is_finite()))
    }
    fn max_diff(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]) -> f32 {
        (0..2)
            .flat_map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| (x - y).abs()))
            .fold(0.0, f32::max)
    }
    fn peak2(out: &[Vec<f32>; 2], from: usize, to: usize) -> f32 {
        peak(&out[0][from..to]).max(peak(&out[1][from..to]))
    }

    #[test]
    fn amount_default_clamp_and_nan_on_the_shipped_engine() {
        let mut e = engine(44_100.0);
        assert_eq!(e.sympathetic_amount(), 1.0);
        assert_eq!(PianoEngine::SYMPATHETIC_MIN, 0.0);
        assert_eq!(PianoEngine::SYMPATHETIC_MAX, 2.0);
        assert_eq!(PianoEngine::SYMPATHETIC_DEFAULT, 1.0);
        for (input, expected) in [
            (f32::NAN, 0.0),
            (-1.0, 0.0),
            (0.0, 0.0),
            (1.5, 1.5),
            (2.0, 2.0),
            (100.0, 2.0),
            (f32::INFINITY, 2.0),
            (f32::NEG_INFINITY, 0.0),
        ] {
            e.set_sympathetic_amount(input);
            assert_eq!(e.sympathetic_amount(), expected, "input {input:?}");
        }
    }

    #[test]
    fn non_finite_amounts_match_their_clamped_values_in_audio() {
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(60, 100.0)),
            (0, note_on(64, 100.0)),
        ];
        let run = |amount: f32| {
            let mut e = engine(44_100.0);
            e.set_sympathetic_amount(amount);
            render(&mut e, 512, 512 * 60, &events)
        };
        let zero = run(0.0);
        let scale = peak2(&zero, 0, 512 * 60);
        assert!(scale > 0.0);
        assert!(max_diff(&zero, &run(f32::NAN)) <= 1e-6 * scale);
        assert!(max_diff(&zero, &run(f32::NEG_INFINITY)) <= 1e-6 * scale);
        let two = run(2.0);
        assert!(max_diff(&two, &run(f32::INFINITY)) <= 1e-6 * scale);
        assert!(max_diff(&two, &run(100.0)) <= 1e-6 * scale);
        assert!(finite(&two));
    }

    #[test]
    fn rendering_is_block_size_independent_with_sympathetic_coupling() {
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(60, 100.0)),
            (0, note_on(64, 80.0)),
            (0, note_on(67, 60.0)),
        ];
        let len = 22_050;
        for amount in [1.0_f32, 2.0] {
            let run = |block: usize| {
                let mut e = engine(44_100.0);
                e.set_sympathetic_amount(amount);
                render(&mut e, block, len, &events)
            };
            let reference = run(1);
            let scale = peak2(&reference, 0, len);
            assert!(scale > 0.0);
            for block in [7, 64, 513] {
                let other = run(block);
                assert!(
                    max_diff(&reference, &other) <= 1e-4 * scale,
                    "block {block}, amount {amount}, diff {:.3e} (scale {scale:.3e})",
                    max_diff(&reference, &other)
                );
            }
        }
    }

    #[test]
    fn silently_held_octave_key_rings_on_after_the_exciter_is_released() {
        // C5 is pressed softly before C4 is struck so C4's second partial excites C5 without
        // phase-cancelling a simultaneous t = 0 attack on C5.
        let r = 44_100;
        let events = [
            (0, note_on(72, 1.0)),
            (2_048, note_on(60, 100.0)),
            (22_016, Event::NoteOff { key: 60 }),
        ];
        let len = 512 * 300;
        let run = |amount: f32| {
            let mut e = engine(44_100.0);
            e.set_sympathetic_amount(amount);
            let out = render(&mut e, 512, len, &events);
            (out, e)
        };
        let (off_, _) = run(0.0);
        let (on, mut e) = run(1.0);
        let (from, to) = (2 * r, len);
        let late_off = span_energy(&off_, from, to);
        let late_on = span_energy(&on, from, to);
        assert!(late_on > 1.5 * late_off, "late {late_on} vs {late_off}");
        assert!(e.is_active(), "held, ringing key keeps the engine active");
        let mut blocks = 0;
        let release = [(0, Event::NoteOff { key: 72 })];
        while e.is_active() && blocks < 120 {
            let out = render(
                &mut e,
                512,
                44_032,
                if blocks == 0 { &release } else { &[] },
            );
            assert!(finite(&out));
            blocks += 1;
        }
        assert!(
            !e.is_active(),
            "engine did not go inactive after releasing the held key"
        );
    }

    #[test]
    fn sostenuto_caught_key_resonates_on_the_shipped_model() {
        let run = |amount: f32| {
            let mut e = engine(44_100.0);
            e.set_sympathetic_amount(amount);
            let events = [
                (0, note_on(72, 1.0)),
                (512, Event::Sostenuto(true)),
                (1_024, Event::NoteOff { key: 72 }),
                (2_048, note_on(60, 100.0)),
                (22_016, Event::NoteOff { key: 60 }),
            ];
            let len = 512 * 300;
            let out = render(&mut e, 512, len, &events);
            span_energy(&out, 2 * 44_100, len)
        };
        let on = run(1.0);
        let off_ = run(0.0);
        assert!(on > 1.5 * off_, "{on} vs {off_}");
    }

    #[test]
    fn pedal_up_half_and_down_order_the_sustained_energy() {
        let run = |travel: f32| {
            let mut e = engine(44_100.0);
            let events = [
                (0, Event::Sustain(travel)),
                (0, note_on(60, 100.0)),
                (0, note_on(64, 100.0)),
                (0, note_on(67, 100.0)),
                (11_264, Event::NoteOff { key: 60 }),
                (11_264, Event::NoteOff { key: 64 }),
                (11_264, Event::NoteOff { key: 67 }),
            ];
            let len = 512 * 200;
            let out = render(&mut e, 512, len, &events);
            span_energy(&out, 44_100, len)
        };
        let up = run(0.0);
        let half = run(0.5);
        let down = run(1.0);
        assert!(up < half && half < down, "{up} < {half} < {down}");
    }

    #[test]
    fn releasing_the_pedal_damps_the_ringing_chord_and_goes_inactive() {
        let mut e = engine(44_100.0);
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(60, 100.0)),
            (0, note_on(72, 100.0)),
            (5_120, Event::NoteOff { key: 60 }),
            (5_120, Event::NoteOff { key: 72 }),
        ];
        let _ = render(&mut e, 512, 512 * 50, &events);
        let held = render(&mut e, 512, 512 * 40, &[]);
        let mut e2 = engine(44_100.0);
        let _ = render(&mut e2, 512, 512 * 50, &events);
        let released = render(&mut e2, 512, 512 * 40, &[(0, Event::Sustain(0.0))]);
        assert!(span_energy(&released, 0, 512 * 40) < 0.5 * span_energy(&held, 0, 512 * 40));
        let mut blocks = 0;
        while e2.is_active() && blocks < 120 {
            assert!(finite(&render(&mut e2, 512, 44_032, &[])));
            blocks += 1;
        }
        assert!(!e2.is_active());
    }

    #[test]
    fn all_88_keys_at_maximum_amount_stay_finite_and_decay_at_every_rate() {
        for rate in RATES {
            let mut e = engine(rate);
            e.set_sympathetic_amount(2.0);
            let mut events = vec![(0, Event::Sustain(1.0))];
            events.extend((21..=108_u8).map(|k| (0, note_on(k, 127.0))));
            let len = (rate * 3.0) as usize;
            let out = render(&mut e, 512, len, &events);
            assert!(finite(&out), "non-finite at {rate}");
            let half = (rate * 0.5) as usize;
            let early = peak2(&out, 0, half);
            let late = peak2(&out, len - half, len);
            assert!(early > 0.0);
            assert!(
                late < early,
                "no decay at {rate}: early {early}, late {late}"
            );
            let first = span_energy(&out, 0, rate as usize);
            let last = span_energy(&out, len - rate as usize, len);
            assert!(last < first, "energy grew at {rate}");
        }
    }

    #[test]
    fn dense_chromatic_cluster_with_pedal_is_bounded_at_every_rate() {
        for rate in RATES {
            let mut e = engine(rate);
            e.set_sympathetic_amount(2.0);
            let mut events = vec![(0, Event::Sustain(1.0))];
            events.extend((48..=72_u8).map(|k| (0, note_on(k, 127.0))));
            let len = (rate * 2.0) as usize;
            let out = render(&mut e, 512, len, &events);
            assert!(finite(&out));
            let quarter = len / 4;
            assert!(peak2(&out, len - quarter, len) < peak2(&out, 0, quarter));
        }
    }

    #[test]
    fn modal_engine_with_coupling_is_also_finite() {
        let mut e = modal_engine(48_000.0);
        e.set_sympathetic_amount(2.0);
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(60, 100.0)),
            (0, note_on(72, 100.0)),
        ];
        let out = render(&mut e, 512, 48_000, &events);
        assert!(finite(&out));
        assert!(peak2(&out, 0, 48_000) > 0.0);
    }

    #[test]
    fn reset_clears_sympathetic_state_and_keeps_amount() {
        let mut e = engine(44_100.0);
        e.set_sympathetic_amount(1.5);
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(60, 100.0)),
            (0, note_on(72, 20.0)),
        ];
        let _ = render(&mut e, 512, 512 * 40, &events);
        e.reset();
        assert_eq!(e.sympathetic_amount(), 1.5);
        assert!(!e.is_active());
        let silent = render(&mut e, 512, 512 * 8, &[]);
        assert_eq!(peak2(&silent, 0, 512 * 8), 0.0);
    }

    #[test]
    fn all_notes_off_keeps_amount_and_everything_dies_out() {
        let mut e = engine(44_100.0);
        e.set_sympathetic_amount(0.25);
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(60, 100.0)),
            (0, note_on(72, 20.0)),
        ];
        let _ = render(&mut e, 512, 512 * 40, &events);
        let _ = render(
            &mut e,
            512,
            512,
            &[(0, Event::AllNotesOff), (0, Event::Sustain(0.0))],
        );
        assert_eq!(e.sympathetic_amount(), 0.25);
        let mut blocks = 0;
        while e.is_active() && blocks < 120 {
            assert!(finite(&render(&mut e, 512, 44_032, &[])));
            blocks += 1;
        }
        assert!(!e.is_active());
    }

    #[test]
    fn shipped_model_bridge_decay_values_are_sane() {
        let m = PianoModel::new(&model().0).unwrap();
        let mut coupled = 0;
        let mut keys_with_coupling = 0;
        for key in &m.keys {
            let mut any = false;
            for mode in &key.modes {
                assert!(mode.bridge_decay.is_finite() && mode.bridge_decay >= 0.0);
                assert!(mode.bridge_decay <= mode.decay + 1e-9);
                if mode.bridge_decay > 0.0 {
                    coupled += 1;
                    any = true;
                }
            }
            keys_with_coupling += usize::from(any);
        }
        assert!(
            coupled > 0,
            "no mode has a bridge_decay: coupling can never act"
        );
        assert!(
            keys_with_coupling >= 20,
            "only {keys_with_coupling} keys have coupled modes"
        );
    }
}

#[test]
fn pedal_noise_rings_without_showing_struck_keys() {
    let mut e = engine(48_000.0);
    e.event(Event::Sustain(1.0));
    assert!(e.is_active());
    assert_eq!(e.active_keys(), 0);
    assert!(!e.key_states().any(|key| key.sounding));
    let out = render(&mut e, 64, 4096, &[(64, Event::Sustain(0.0))]);
    assert!(peak(&out[0][..64]) > 0.0);
    assert!(peak(&out[0][64..]) > 0.0);
    e.event(Event::AllNotesOff);
    assert!(!e.is_active());
    e.set_pedal_noise_amount(0.0);
    e.event(Event::Sustain(1.0));
    assert!(!e.is_active());
    assert_eq!(peak(&render(&mut e, 64, 512, &[])[0]), 0.0);
}

mod noises_spec {
    use super::*;

    fn noise_engine(rate: f64) -> PianoEngine {
        let mut e = PianoEngine::new(&model().0).expect("engine");
        e.prepare(rate, 512);
        e
    }

    fn noise_energy(out: &[Vec<f32>; 2], rate: f64, from: f64, to: f64) -> f64 {
        let (a, b) = (
            (from * rate) as usize,
            ((to * rate) as usize).min(out[0].len()),
        );
        out.iter()
            .flat_map(|c| c[a..b].iter())
            .map(|v| f64::from(*v).powi(2))
            .sum()
    }

    fn noise_peak(out: &[Vec<f32>; 2], rate: f64, from: f64, to: f64) -> f32 {
        let (a, b) = (
            (from * rate) as usize,
            ((to * rate) as usize).min(out[0].len()),
        );
        out.iter().fold(0.0, |m, c| m.max(peak(&c[a..b])))
    }

    fn channel_diff(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]) -> [Vec<f32>; 2] {
        [0, 1].map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| x - y).collect())
    }

    fn max_channel_diff(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]) -> f32 {
        (0..2)
            .flat_map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| (x - y).abs()))
            .fold(0.0, f32::max)
    }

    #[test]
    fn release_noise_is_audible_on_damped_and_undamped_keys_with_and_without_sustain() {
        for key in [30u8, 60, 90, 108] {
            for pedal in [false, true] {
                let mut events = Vec::new();
                if pedal {
                    events.push((0, Event::Sustain(1.0)));
                }
                events.push((10, note_on(key, 100.0)));
                events.push((4_800, Event::NoteOff { key }));
                let render_with = |amount: f32| {
                    let mut e = noise_engine(48_000.0);
                    e.set_sympathetic_amount(0.0);
                    e.set_pedal_noise_amount(0.0);
                    e.set_release_noise_amount(amount);
                    render(&mut e, 64, 48_000, &events)
                };
                let noise = channel_diff(&render_with(1.0), &render_with(0.0));
                assert!(
                    noise_peak(&noise, 48_000.0, 0.0, 0.099) < 1e-9,
                    "key {key} pedal {pedal}: nothing before the release"
                );
                assert!(
                    noise_peak(&noise, 48_000.0, 0.1, 0.4) > 1e-6,
                    "key {key} pedal {pedal}: release noise"
                );
            }
        }
    }

    #[test]
    fn pedal_down_breath_rings_past_the_thump_and_damps_on_pedal_up_with_no_key_active() {
        let rate = 48_000.0;
        let mut e = noise_engine(rate);
        let first = render(&mut e, 64, 33_600, &[(0, Event::Sustain(1.0))]); // 0.7 s
        assert!(e.is_active(), "breathing at 0.7 s");
        assert_eq!(e.active_keys(), 0, "the editor keyboard stays dark");
        assert!(e.key_states().all(|k| !k.sounding));
        assert!(noise_peak(&first, rate, 0.0, 0.5) > 1e-6, "thump");
        let second = render(&mut e, 64, 28_800, &[]); // 0.7–1.3 s
        assert!(
            peak(&second[0]).max(peak(&second[1])) > 1e-6,
            "breath past 0.6 s"
        );
        assert_eq!(e.active_keys(), 0);

        let held = render(
            &mut noise_engine(rate),
            64,
            144_000,
            &[(0, Event::Sustain(1.0))],
        );
        let released = render(
            &mut noise_engine(rate),
            64,
            144_000,
            &[(0, Event::Sustain(1.0)), (48_000, Event::Sustain(0.0))],
        );
        assert!(
            noise_peak(&released, rate, 1.0, 1.5) > 1e-6,
            "pedal-up noise"
        );
        let (a, b) = (
            noise_energy(&released, rate, 2.0, 3.0),
            noise_energy(&held, rate, 2.0, 3.0),
        );
        assert!(b > 0.0);
        assert!(a < 0.5 * b, "pedal-up damps the breath: {a} vs {b}");
    }

    fn noise_scenario() -> Vec<(usize, Event)> {
        let s = |t: f64| (t * 48_000.0).round() as usize;
        let mut v = vec![
            (0, note_on(60, 90.0)),
            (0, note_on(90, 110.0)),
            (s(0.01), note_on(40, 60.0)),
            (s(0.2), Event::NoteOff { key: 60 }),
            (s(0.25), Event::Sustain(1.0)),
            (s(0.3), Event::NoteOff { key: 90 }),
            (s(0.35), note_on(40, 0.0)),
        ];
        for i in 1..=10usize {
            v.push((
                s(0.4 + 0.01 * i as f64),
                Event::Sustain(1.0 - i as f32 / 10.0),
            ));
        }
        v.push((s(0.6), Event::Sustain(1.0)));
        v.push((s(0.7), Event::Sustain(0.0)));
        v
    }

    #[test]
    fn noises_and_sympathetic_resonance_are_independent_of_the_block_size() {
        let events = noise_scenario();
        let render_at = |block: usize| {
            let mut e = noise_engine(48_000.0);
            render(&mut e, block, 38_400, &events)
        };
        let reference = render_at(64);
        assert!(noise_peak(&reference, 48_000.0, 0.0, 0.8) > 1e-6);
        for block in [1, 513] {
            let d = max_channel_diff(&render_at(block), &reference);
            assert!(d <= 1e-5, "block {block}: {d}");
        }
    }

    #[test]
    fn reset_makes_the_noise_render_bit_exact() {
        let events = noise_scenario();
        let mut e = noise_engine(48_000.0);
        let first = render(&mut e, 64, 38_400, &events);
        e.reset();
        let second = render(&mut e, 64, 38_400, &events);
        assert_eq!(first, second);
    }

    #[test]
    fn noise_levels_do_not_change_the_strings() {
        let events = [
            (0, note_on(60, 100.0)),
            (0, note_on(64, 80.0)),
            (10, note_on(67, 70.0)),
        ];
        let render_with = |amount: f32| {
            let mut e = noise_engine(48_000.0);
            e.set_release_noise_amount(amount);
            e.set_pedal_noise_amount(amount);
            render(&mut e, 64, 24_000, &events)
        };
        assert_eq!(render_with(0.0), render_with(2.0));
    }

    #[test]
    fn releases_and_continuous_pedal_sweeps_never_allocate() {
        let mut e = noise_engine(48_000.0);
        let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        assert_no_alloc(|| {
            e.set_release_noise_amount(1.5);
            e.set_pedal_noise_amount(0.5);
            for key in [21u8, 60, 90, 108] {
                e.event(note_on(key, 90.0));
            }
            for block in 0..450 {
                match block {
                    50 => {
                        for key in [21u8, 60, 90, 108] {
                            e.event(Event::NoteOff { key });
                        }
                    }
                    100..=199 => e.event(Event::Sustain((block - 100) as f32 / 100.0)),
                    200..=299 => e.event(Event::Sustain(1.0 - (block - 200) as f32 / 100.0)),
                    300 => e.set_release_noise_amount(0.0),
                    350 => e.set_pedal_noise_amount(2.0),
                    _ => {}
                }
                e.render(&mut l, &mut r);
                assert!(l.iter().chain(&r).all(|v| v.is_finite()));
            }
        });
    }

    #[test]
    fn all_keys_released_with_a_pumped_pedal_stay_finite_at_every_rate() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let mut e = noise_engine(rate);
            e.set_release_noise_amount(2.0);
            e.set_pedal_noise_amount(2.0);
            let s = |t: f64| (t * rate).round() as usize;
            let mut events = Vec::new();
            for key in 21u8..=108 {
                events.push((s(0.001), note_on(key, 127.0)));
                events.push((s(0.1), Event::NoteOff { key }));
            }
            for i in 0..12usize {
                events.push((
                    s(0.02 * i as f64),
                    Event::Sustain(if i % 2 == 0 { 1.0 } else { 0.0 }),
                ));
            }
            events.sort_by_key(|e| e.0);
            let out = render(&mut e, 128, s(0.25), &events);
            assert!(
                out.iter()
                    .flatten()
                    .all(|v| v.is_finite() && v.abs() < 100.0),
                "{rate} Hz"
            );
        }
    }
}
