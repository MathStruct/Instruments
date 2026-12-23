//! T-047: per-note edits and the *Voicing* settings in the coefficients, on the committed model.

use std::path::Path;

use crate::model_file::PianoModelV8;

use super::*;
use crate::dsp::edits::{NoteEdits, NoteField};
use crate::dsp::resonator::delta_coeff;

const RATE: f64 = 48_000.0;
const C4: u8 = 60;
const K: usize = 39; // C4's key index

fn salamander() -> PianoModel {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano/salamander-c5/2026-12-18");
    PianoModel::new(&PianoModelV8::load(&path).unwrap()).unwrap()
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// Every table of the set, as bits, restricted to the bank range `r`.
fn tables(c: &CoeffSet, r: std::ops::Range<usize>) -> Vec<Vec<u32>> {
    let b = &c.bank;
    let layers = c.excite_db.len() / b.len();
    let mut t = vec![
        bits(&b.cr[r.clone()]),
        bits(&b.ci[r.clone()]),
        bits(&b.dr[r.clone()]),
        bits(&b.di[r.clone()]),
        bits(&b.g0r[r.clone()]),
        bits(&b.g1r[r.clone()]),
        bits(&c.below_db[r.clone()]),
    ];
    for v in 0..layers {
        t.push(bits(
            &c.excite_db[v * b.len() + r.start..v * b.len() + r.end],
        ));
    }
    let symp_lo = r.start.min(c.symp_total);
    let symp_hi = r.end.min(c.symp_total);
    t.push(bits(&c.alpha_base[symp_lo..symp_hi]));
    t
}

fn all(c: &CoeffSet) -> Vec<Vec<u32>> {
    tables(c, 0..c.bank.len())
}

fn key_tables(c: &CoeffSet, k: usize) -> [Vec<Vec<u32>>; 2] {
    [
        tables(c, c.symp_ranges[k].clone()),
        tables(c, c.rest_spans[k].range()),
    ]
}

fn edited(field: NoteField, value: f32) -> NoteEdits {
    let mut e = NoteEdits::default();
    e.set(C4, field, value);
    e
}

#[test]
fn no_edits_and_neutral_overrides_are_bit_identical() {
    let model = salamander();
    let settings = Settings::default();
    let plain = CoeffSet::with_targets(&model, RATE, &settings, None);
    let empty = CoeffSet::build(&model, RATE, &settings, None, Some(&NoteEdits::default()));
    let mut neutral = NoteEdits::default();
    for midi in 21..=108 {
        for field in NoteField::ALL {
            neutral.set(midi, field, field.neutral());
        }
    }
    let neutral = CoeffSet::build(&model, RATE, &settings, None, Some(&neutral));
    assert_eq!(all(&plain), all(&empty));
    assert_eq!(all(&plain), all(&neutral));
    assert_eq!(plain.contact, vec![1.0; 88]);
    assert_eq!(neutral.contact, plain.contact);
}

#[test]
fn each_field_changes_only_its_key_as_documented() {
    let model = salamander();
    let settings = Settings::default();
    let plain = CoeffSet::with_targets(&model, RATE, &settings, None);
    let key = &model.keys[K];
    let n = key.modes.len();
    let layers = model.layers.len();
    let total = plain.bank.len();
    let close = |a: f32, b: f64| (f64::from(a) - b).abs() <= 1e-6 * b.abs().max(1e-3);
    let mut seen_partials = std::collections::BTreeSet::new();
    for (field, value) in [
        (NoteField::Tune, 100.0),
        (NoteField::Level, -6.0),
        (NoteField::Brightness, 2.0),
        (NoteField::Sustain, 2.0),
        (NoteField::Release, 0.5),
        (NoteField::Contact, 1.5),
    ] {
        let set = CoeffSet::build(&model, RATE, &settings, None, Some(&edited(field, value)));
        // every other key keeps its tables bit for bit
        for k in (0..88).filter(|&k| k != K) {
            assert_eq!(
                key_tables(&set, k),
                key_tables(&plain, k),
                "{field:?} changed key {k}"
            );
            assert_eq!(set.contact[k], 1.0);
        }
        for (b, j) in plain.indexed_modes(K, key, RATE) {
            let m = &key.modes[j];
            let (freq, free, damped) = match field {
                NoteField::Tune => (m.freq * 2f64.powf(1.0 / 12.0), m.decay, m.damped),
                NoteField::Sustain => (m.freq, m.decay / 2.0, m.damped),
                NoteField::Release => (m.freq, m.decay, m.damped / 0.5),
                _ => (m.freq, m.decay, m.damped),
            };
            if freq >= RATE / 2.0 {
                assert!(set.muted[b]);
                continue;
            }
            let (cr, ci) = delta_coeff(free, freq, RATE);
            let (dr, di) = delta_coeff(damped.max(free), freq, RATE);
            assert!(
                close(set.bank.cr[b], cr) && close(set.bank.ci[b], ci),
                "{field:?} mode {j}"
            );
            assert!(
                close(set.bank.dr[b], dr) && close(set.bank.di[b], di),
                "{field:?} mode {j}"
            );
            if b < set.symp_total {
                let sustain = if field == NoteField::Sustain {
                    2.0
                } else {
                    1.0
                };
                let want_alpha =
                    (2.0 * SYMP_DEFAULT_ETA * (m.bridge_decay / sustain).min(free)).sqrt();
                assert!(
                    close(set.alpha_base[b], want_alpha),
                    "{field:?} mode {j}: alpha {} vs {want_alpha}",
                    set.alpha_base[b]
                );
            }
            let p = f64::from(key.partial[j]);
            seen_partials.insert(key.partial[j]);
            let offset = match field {
                NoteField::Level => -6.0,
                NoteField::Brightness => 2.0 * p.log2(),
                _ => 0.0,
            };
            for v in 0..layers {
                let want = f64::from(key.excite_db[v * n + j]) + offset;
                assert!(
                    close(set.excite_db[v * total + b], want),
                    "{field:?} mode {j} layer {v}"
                );
                if field == NoteField::Brightness && p == 1.0 {
                    assert_eq!(set.excite_db[v * total + b], plain.excite_db[v * total + b]);
                }
            }
        }
        assert_eq!(
            set.contact[K],
            if field == NoteField::Contact {
                1.5
            } else {
                1.0
            }
        );
    }
    assert!(seen_partials.contains(&1) && seen_partials.len() > 4);
}

/// D2: a note's edit composes with the instrument-wide value of its quantity.
#[test]
fn note_edits_compose_with_the_instrument_values() {
    let model = salamander();
    // String sustain 2 and the note's 0.5 give the unedited key exactly
    let doubled = Settings {
        sustain: 2.0,
        ..Settings::default()
    };
    let halved = CoeffSet::build(
        &model,
        RATE,
        &doubled,
        None,
        Some(&edited(NoteField::Sustain, 0.5)),
    );
    let plain = CoeffSet::with_targets(&model, RATE, &Settings::default(), None);
    assert_eq!(key_tables(&halved, K), key_tables(&plain, K));
    // instrument brightness 1 plus the note's 1 equals instrument brightness 2 on that key
    let b1 = Settings {
        brightness: 1.0,
        ..Settings::default()
    };
    let b2 = Settings {
        brightness: 2.0,
        ..Settings::default()
    };
    let sum = CoeffSet::build(
        &model,
        RATE,
        &b1,
        None,
        Some(&edited(NoteField::Brightness, 1.0)),
    );
    let two = CoeffSet::with_targets(&model, RATE, &b2, None);
    assert_eq!(key_tables(&sum, K), key_tables(&two, K));
    // release and contact multiply
    let s = Settings {
        release: 2.0,
        contact: 2.0,
        ..Settings::default()
    };
    let mut e = edited(NoteField::Release, 0.5);
    e.set(C4, NoteField::Contact, 0.75);
    let set = CoeffSet::build(&model, RATE, &s, None, Some(&e));
    assert_eq!(key_tables(&set, K), key_tables(&plain, K));
    assert_eq!(set.contact[K], 1.5);
    assert_eq!(set.contact[K + 1], 2.0);
    // tune stacks on A4: +100 cents at A4 = 440 · 2^(-1/12) gives the unedited frequencies
    let low = Settings {
        a4_hz: (440.0 * 2f64.powf(-1.0 / 12.0)) as f32,
        ..Settings::default()
    };
    let tuned = CoeffSet::build(
        &model,
        RATE,
        &low,
        None,
        Some(&edited(NoteField::Tune, 100.0)),
    );
    for b in tuned.key_modes(K) {
        let close = |a: f32, b: f32| (a - b).abs() <= 2e-5 * b.abs().max(1e-6);
        assert!(close(tuned.bank.ci[b], plain.bank.ci[b]), "mode {b}");
    }
}

/// D1: tune applies on top of an external (Scala or MTS-ESP) target too.
#[test]
fn tune_applies_on_top_of_key_targets() {
    use crate::dsp::tuning::KeyTargets;
    let model = salamander();
    let settings = Settings::default();
    let mut notes = [0.0; 128];
    for (n, hz) in notes.iter_mut().enumerate() {
        *hz = 440.0 * 2f64.powf((n as f64 - 69.0) / 12.0);
    }
    let targets = KeyTargets::from_notes(&notes);
    let up = CoeffSet::build(
        &model,
        RATE,
        &settings,
        Some(&targets),
        Some(&edited(NoteField::Tune, 100.0)),
    );
    let mut shifted = notes;
    shifted[60] *= 2f64.powf(1.0 / 12.0);
    let moved = CoeffSet::with_targets(
        &model,
        RATE,
        &settings,
        Some(&KeyTargets::from_notes(&shifted)),
    );
    for b in up.key_modes(K) {
        let close = |a: f32, b: f32| (a - b).abs() <= 2e-5 * b.abs().max(1e-6);
        assert!(close(up.bank.ci[b], moved.bank.ci[b]), "mode {b}");
    }
}

#[test]
fn sympathetic_layout_is_compact_and_tuning_invariant() {
    let model = salamander();
    let settings = Settings::default();
    let plain = CoeffSet::new(&model, RATE, &settings);
    assert_eq!(plain.symp_total, 848);
    let mut end = 0;
    for range in &plain.symp_ranges {
        assert_eq!(range.start, end);
        end = range.end;
    }
    assert_eq!(end, 847);
    assert!(plain.alpha_base[end..].iter().all(|&a| a == 0.0));
    let mut targets = KeyTargets {
        hz: [0.0; 88],
        follows_a4: false,
    };
    targets.hz[K] = 25_000.0;
    let revised = CoeffSet::build(
        &model,
        RATE,
        &Settings {
            a4_hz: 466.0,
            stretch: 1.0,
            temperament: 3,
            sustain: 2.0,
            ..settings
        },
        Some(&targets),
        Some(&edited(NoteField::Tune, 100.0)),
    );
    assert_eq!(revised.bank.len(), plain.bank.len());
    assert_eq!(revised.symp_total, plain.symp_total);
    assert_eq!(revised.symp_ranges, plain.symp_ranges);
    assert_eq!(revised.rest_spans, plain.rest_spans);
    assert_eq!(revised.rest_modes, plain.rest_modes);
    for i in revised.symp_ranges[K].clone() {
        assert!(revised.muted[i]);
        assert_eq!(revised.alpha_base[i], 0.0);
    }
    for i in plain.symp_ranges[0].clone() {
        assert!((revised.alpha_base[i] / plain.alpha_base[i] - 0.5_f32.sqrt()).abs() < 1e-6);
    }
}

#[test]
fn downward_cutoff_matches_in_band_control() {
    let mut model = salamander();
    let key = &mut model.keys[K];
    key.excite_db = key
        .excite_db
        .chunks_exact(key.modes.len())
        .map(|layer| layer[0])
        .collect();
    key.modes.truncate(1);
    model.keys[K].partial.truncate(1);
    let fs = 48_000.0;
    let mut settings = Settings::default();
    settings.quality.level = crate::dsp::QualityLevel::Low;
    let cap = settings.quality.resolve(false).cutoff(fs / 2.0);
    model.keys[K].modes[0].freq = cap * 0.99;
    let control = CoeffSet::new(&model, fs, &settings);
    model.keys[K].modes[0].freq = cap * 1.01;
    let lowered = Settings {
        a4_hz: (440.0 * 0.99 / 1.01) as f32,
        ..settings
    };
    let tuned = CoeffSet::new(&model, fs, &lowered);
    let audible = |set: &CoeffSet| set.key_modes(K).filter(|&i| !set.muted[i]).count();
    assert_eq!(audible(&control), 1);
    assert_eq!(audible(&tuned), audible(&control));
}

#[test]
fn breath_rest_len_packs_and_bounds_all_breath_modes() {
    use crate::dsp::QualityLevel;
    let model = salamander();
    for level in [
        QualityLevel::Low,
        QualityLevel::Medium,
        QualityLevel::High,
        QualityLevel::Ultra,
    ] {
        let mut settings = Settings::default();
        settings.quality.level = level;
        let set = CoeffSet::new(&model, RATE, &settings);
        let mut total_breath_rest = 0usize;
        for k in 0..KEYS {
            let bl = set.breath_rest_len[k];
            let span = set.rest_spans[k];
            assert_eq!(bl % PAD, 0, "{level:?} key {k}: breath_rest_len={bl}");
            assert!(bl <= span.len, "{level:?} key {k}: {bl} > {}", span.len);
            // No non-zero breath_amp may sit past breath_rest_len in the rest span.
            assert!(
                set.breath_amp[span.start + bl..span.start + span.len]
                    .iter()
                    .all(|&a| a == 0.0),
                "{level:?} key {k}: breath_amp outside breath_rest_len"
            );
            let any_in_prefix = set.symp_ranges[k].clone().any(|b| set.breath_amp[b] > 0.0);
            let any_in_rest = (span.start..span.start + bl).any(|b| set.breath_amp[b] > 0.0);
            assert_eq!(set.breath_has_any[k], any_in_prefix || any_in_rest);
            assert_eq!(bl > 0, any_in_rest);
            assert!(
                bl <= PAD,
                "{level:?} key {k}: breath modes should pack into first PAD chunk, got {bl}"
            );
            total_breath_rest += bl;
        }
        assert!(
            total_breath_rest > 0 && total_breath_rest <= 51 * PAD,
            "{level:?} total breath_rest_len={total_breath_rest}"
        );
    }
}

#[test]
fn measured_coefficients_ignore_physical_note_edits() {
    let model = salamander();
    let settings = Settings::default();
    let plain = CoeffSet::build(&model, RATE, &settings, None, None);
    let mut edits = NoteEdits::default();
    for field in [
        NoteField::HammerMass,
        NoteField::FeltStiffness,
        NoteField::FeltExponent,
        NoteField::StrikePosition,
        NoteField::HammerWidth,
    ] {
        assert!(edits.set(C4, field, 0.5));
    }
    let edited = CoeffSet::build(&model, RATE, &settings, None, Some(&edits));
    assert_eq!(all(&edited), all(&plain));
    assert_eq!(edited.contact, plain.contact);
}

#[test]
fn strike_level_sums_partial_components_coherently_over_attack_window() {
    use crate::dsp::model::Mode;

    let synth = |modes: Vec<Mode>, excite_db: Vec<f32>, partial: Vec<u16>| {
        let n = modes.len();
        let mut keys = vec![KeyModel::default(); KEYS];
        keys[K] = KeyModel {
            has_damper: true,
            modes,
            excite_db,
            tilt_db_per_velocity: Vec::new(),
            contact_s: vec![0.0, 0.0],
            partial,
            component: (0..n).map(|i| i as u8).collect(),
            polarisation: vec![0; n],
            breath_excite_db: Vec::new(),
        };
        let model = PianoModel {
            keys,
            layers: vec![40.0, 100.0],
            below_first_db_per_velocity: 0.36,
            attack: None,
            noises: None,
            log10_b: None,
        };
        CoeffSet::new(&model, RATE, &Settings::default())
    };

    let m = |freq, decay, gain| Mode {
        freq,
        decay,
        bridge_decay: 0.0,
        damped: decay * 2.0,
        gain,
    };

    // 1. Constructive interference: two identical in-phase modes on partial 1 add +6.02 dB
    //    over a single mode (4x power, not 2x / +3.01 dB).
    let single = synth(
        vec![m(440.0, 2.0, [1.0, 0.0, 0.0, 0.0])],
        vec![0.0, 0.0],
        vec![1],
    );
    let in_phase = synth(
        vec![
            m(440.0, 2.0, [1.0, 0.0, 0.0, 0.0]),
            m(440.0, 2.0, [1.0, 0.0, 0.0, 0.0]),
        ],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![1, 1],
    );
    let diff = in_phase.level_at(K, 100.0) - single.level_at(K, 100.0);
    assert!(
        (diff - 20.0 * 2.0_f64.log10()).abs() < 1e-4,
        "in-phase coherent gain should be +6.02 dB, got {diff:.4} dB"
    );

    // 2. Destructive cancellation: two identical opposite-phase modes on partial 1 cancel to -inf.
    let cancelled = synth(
        vec![
            m(440.0, 2.0, [1.0, 0.0, 0.0, 0.0]),
            m(440.0, 2.0, [-1.0, 0.0, 0.0, 0.0]),
        ],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![1, 1],
    );
    assert!(
        cancelled.level_at(K, 100.0) == f64::NEG_INFINITY,
        "exact cancellation should yield -inf, got {}",
        cancelled.level_at(K, 100.0)
    );

    // 3. Fast decay weighting: a fast mode (sigma=50/s) in phase with prompt (sigma=2/s)
    //    must weight by its 0.1 s energy integral, not its t=0 power.
    let fast_in_phase = synth(
        vec![
            m(2000.0, 2.0, [1.0, 0.0, 0.0, 0.0]),
            m(2000.0, 50.0, [1.0, 0.0, 0.0, 0.0]),
        ],
        vec![0.0, 0.0, 0.0, 20.0], // fast is 1x at v40, 10x at v100
        vec![1, 1],
    );
    let t = 0.1_f64;
    let exact_e = |a_fast: f64| {
        let k_pp = (1.0 - (-4.0 * t).exp()) / 4.0;
        let k_ff = (1.0 - (-100.0 * t).exp()) / 100.0;
        let k_pf = (1.0 - (-52.0 * t).exp()) / 52.0;
        0.5 * (k_pp + 2.0 * a_fast * k_pf + a_fast * a_fast * k_ff)
    };
    let want_drop = 10.0 * (exact_e(10.0) / exact_e(1.0)).log10();
    let got_drop = fast_in_phase.level_at(K, 100.0) - fast_in_phase.level_at(K, 40.0);
    assert!(
        (got_drop - want_drop).abs() < 1e-4,
        "fast-decay 0.1 s ratio: got {got_drop:.4} dB, want {want_drop:.4} dB"
    );

    // 4. Beating quadrature pair: G_a = 1, G_b = i, df = 2.5 Hz, sigma = 0 (exercises
    //    imaginary cross-term sign and zero-decay diagonal limit without NaN).
    let beating = synth(
        vec![
            m(1002.5, 0.0, [1.0, 0.0, 0.0, 0.0]),
            m(1000.0, 0.0, [0.0, 1.0, 0.0, 0.0]),
        ],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![1, 1],
    );
    let dw = 2.0 * core::f64::consts::PI * 2.5;
    // Carrier-averaged energy over [0, T]:
    // int_0^T (cos((w+dw)t) - sin(wt))^2 dt ≈ T + (1 - cos(dw*T)) / dw
    let want_beat_e = t + (1.0 - (dw * t).cos()) / dw;
    let got_beat_db = beating.level_at(K, 100.0);
    let want_beat_db = 10.0 * want_beat_e.log10();
    assert!(
        (got_beat_db - want_beat_db).abs() < 1e-4,
        "beating quadrature pair: got {got_beat_db:.4} dB, want {want_beat_db:.4} dB"
    );

    // 5. Distinct partials stay incoherent: same gains on partial 1 and partial 2 add +3.01 dB.
    let two_partials = synth(
        vec![
            m(440.0, 2.0, [1.0, 0.0, 0.0, 0.0]),
            m(440.0, 2.0, [1.0, 0.0, 0.0, 0.0]),
        ],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![1, 2],
    );
    let diff2 = two_partials.level_at(K, 100.0) - single.level_at(K, 100.0);
    assert!(
        (diff2 - 10.0 * 2.0_f64.log10()).abs() < 1e-4,
        "distinct partials should sum incoherently (+3.01 dB), got {diff2:.4} dB"
    );

    // 6. Detuned pair with non-zero decay on the right channel (exercises right-channel
    //    cross-term and non-zero (alpha, delta) kernel together).
    let right_detuned = synth(
        vec![
            m(502.0, 3.0, [0.0, 0.0, 1.0, 0.0]),
            m(500.0, 7.0, [0.0, 0.0, 0.0, 1.0]),
        ],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![1, 1],
    );
    let alpha = 10.0_f64;
    let delta = 2.0 * core::f64::consts::PI * 2.0;
    let k_aa = (1.0 - (-6.0 * t).exp()) / 6.0;
    let k_bb = (1.0 - (-14.0 * t).exp()) / 14.0;
    // G_a * conj(G_b) = 1 * (-i) = -i => Re(-i * K) = Im(K)
    let e_a = (-alpha * t).exp();
    let (s_d, c_d) = (delta * t).sin_cos();
    let nr = 1.0 - e_a * c_d;
    let ni = -e_a * s_d;
    let k_im = (ni * alpha + nr * delta) / (alpha * alpha + delta * delta);
    let want_right_e = 0.5 * (k_aa + k_bb) + k_im;
    assert!(
        (right_detuned.level_at(K, 100.0) - 10.0 * want_right_e.log10()).abs() < 1e-4,
        "right-channel detuned pair mismatch: got {:.5} vs {:.5}",
        right_detuned.level_at(K, 100.0),
        10.0 * want_right_e.log10()
    );

    // 7. Taylor branch continuity across norm2 = 1e-8 and w = 1e-4 switchovers.
    let (d_lo, d_hi) = (
        coherent_kernel_diag(0.99e-3, t),
        coherent_kernel_diag(1.01e-3, t),
    );
    assert!(
        (d_lo - d_hi).abs() < 1e-6,
        "diag switchover: {d_lo} vs {d_hi}"
    );
    let (kr_lo, ki_lo) = coherent_kernel(0.6e-3, 0.79e-3, t);
    let (kr_hi, ki_hi) = coherent_kernel(0.6e-3, 0.81e-3, t);
    assert!(
        (kr_lo - kr_hi).abs() < 1e-6 && (ki_lo - ki_hi).abs() < 1e-6,
        "complex switchover: ({kr_lo}, {ki_lo}) vs ({kr_hi}, {ki_hi})"
    );
}

#[test]
fn level_at_and_softer_handle_silent_cancellation_endpoints_without_nan() {
    use crate::dsp::model::Mode;

    // Two opposite-phase modes on partial 1 that cancel exactly at layer 40 (both 0 dB)
    // and separate at layer 100 (0 dB vs +20 dB): table has -inf at v=40 and finite above.
    let mut keys = vec![KeyModel::default(); KEYS];
    keys[K] = KeyModel {
        has_damper: true,
        modes: vec![
            Mode {
                freq: 440.0,
                decay: 2.0,
                bridge_decay: 0.0,
                damped: 4.0,
                gain: [1.0, 0.0, 0.0, 0.0],
            },
            Mode {
                freq: 440.0,
                decay: 2.0,
                bridge_decay: 0.0,
                damped: 4.0,
                gain: [-1.0, 0.0, 0.0, 0.0],
            },
        ],
        excite_db: vec![0.0, 0.0, 0.0, 20.0],
        tilt_db_per_velocity: Vec::new(),
        contact_s: vec![0.0, 0.0],
        partial: vec![1, 1],
        component: vec![0, 1],
        polarisation: vec![0, 0],
        breath_excite_db: Vec::new(),
    };
    let model = PianoModel {
        keys,
        layers: vec![40.0, 100.0],
        below_first_db_per_velocity: 0.36,
        attack: None,
        noises: None,
        log10_b: None,
    };
    let set = CoeffSet::new(&model, RATE, &Settings::default());
    assert_eq!(set.level_at(K, 40.0), f64::NEG_INFINITY);
    // Velocity strictly between the silent knot (40) and the next finite knot must be finite,
    // accurately track the exact coherent energy (mixed-endpoint refinement), never produce NaN,
    // and softer() must invert level_at() cleanly without NaN.
    let k_diag = (1.0 - (-4.0 * 0.1_f64).exp()) / 4.0;
    for vel in [41.0, 55.0, 80.0, 100.0] {
        let top = set.level_at(K, vel);
        assert!(top.is_finite(), "vel {vel}: level_at was {top}");
        // Independent exact energy: modes have amplitudes 1 and 10^((vel - 40) / 60) with
        // opposite gains, so coherent energy is 0.5 * k_diag * (a2 - 1)^2.
        let a2 = 10f64.powf((vel - 40.0) / 60.0);
        let exact_db = 10.0 * (0.5 * k_diag * (a2 - 1.0).powi(2)).log10();
        let tol = if vel >= 45.0 { 0.1 } else { 0.6 };
        assert!(
            (top - exact_db).abs() < tol,
            "vel {vel}: level_at {top:.3} dB vs exact {exact_db:.3} dB"
        );
        let v_soft = set.softer(K, vel, 3.0);
        assert!(
            v_soft.is_finite() && (0.0..=vel).contains(&v_soft),
            "vel {vel}: softer returned {v_soft}"
        );
        let dropped = set.level_at(K, v_soft);
        assert!(
            (top - dropped - 3.0).abs() < 1e-6,
            "vel {vel}: drop was {:.6} dB (v_soft={v_soft})",
            top - dropped
        );
    }
    // Below v=40 both modes follow the same below_first slope so every knot <= 40 is -inf.
    assert_eq!(set.level_at(K, 20.0), f64::NEG_INFINITY);
    assert_eq!(set.softer(K, 20.0, 3.0), 20.0);
}

#[test]
fn softer_returns_highest_crossing_on_non_monotonic_table_and_respects_edits() {
    use crate::dsp::model::Mode;

    // Non-monotonic level table: layer 40 is +6 dB, layer 70 dips to 0 dB, layer 100 rises to +9 dB.
    let mut keys = vec![KeyModel::default(); KEYS];
    keys[K] = KeyModel {
        has_damper: true,
        modes: vec![Mode {
            freq: 440.0,
            decay: 2.0,
            bridge_decay: 0.0,
            damped: 4.0,
            gain: [1.0, 0.0, 1.0, 0.0],
        }],
        excite_db: vec![6.0, 0.0, 9.0],
        tilt_db_per_velocity: Vec::new(),
        contact_s: vec![0.0, 0.0, 0.0],
        partial: vec![1],
        component: vec![0],
        polarisation: vec![0],
        breath_excite_db: Vec::new(),
    };
    let model = PianoModel {
        keys,
        layers: vec![40.0, 70.0, 100.0],
        below_first_db_per_velocity: 0.36,
        attack: None,
        noises: None,
        log10_b: None,
    };
    let set = CoeffSet::new(&model, RATE, &Settings::default());
    // From vel=100 (+9 dB), a 3 dB drop targets +6 dB: the highest crossing lies at vel=90
    // (between 70 and 100), not at vel=40.
    let v = set.softer(K, 100.0, 3.0);
    assert!(
        (v - 90.0).abs() < 1e-6,
        "expected highest crossing 90, got {v}"
    );

    // Sustain edit lengthens free decay -> raises 0.1 s coherent energy; upward mute drops it to -inf.
    let longer = CoeffSet::build(
        &model,
        RATE,
        &Settings {
            sustain: 4.0,
            ..Settings::default()
        },
        None,
        None,
    );
    assert!(longer.level_at(K, 100.0) > set.level_at(K, 100.0));
    let mut targets = KeyTargets {
        hz: [0.0; KEYS],
        follows_a4: false,
    };
    targets.hz[K] = 25_000.0;
    let muted = CoeffSet::build(&model, RATE, &Settings::default(), Some(&targets), None);
    assert_eq!(muted.level_at(K, 100.0), f64::NEG_INFINITY);
}
