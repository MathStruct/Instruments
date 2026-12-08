use super::*;
use crate::piano::coeffs::CoeffSet;
use crate::piano::resonator::delta_coeff;
use instruments_model_format::piano::PianoModelV5;
use instruments_tuning::NoteTuning;
use std::path::Path;

fn salamander() -> PianoModel {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5/2026-12-07-r4");
    PianoModel::new(&PianoModelV5::load(&path).unwrap()).unwrap()
}

fn equal_frequency(key: usize) -> f64 {
    440.0 * 2.0_f64.powf((key as f64 - 48.0) / 12.0)
}

#[test]
fn recorded_equal_keeps_legacy_coefficients_bit_for_bit() {
    let model = salamander();
    let rate = 48_000.0;
    for a4_hz in [440.0, 466.0] {
        let settings = Settings {
            a4_hz,
            ..Settings::default()
        };
        let coeffs = CoeffSet::new(&model, rate, &settings);
        for (k, key) in model.keys.iter().enumerate() {
            for (index, j) in coeffs.indexed_modes(k, key, rate) {
                let mode = &key.modes[j];
                let frequency = mode.freq * (f64::from(a4_hz) / 440.0);
                assert_eq!(coeffs.muted[index], frequency >= rate / 2.0);
                if frequency < rate / 2.0 {
                    let (cr, ci) = delta_coeff(mode.decay, frequency, rate);
                    assert_eq!(coeffs.bank.cr[index].to_bits(), (cr as f32).to_bits());
                    assert_eq!(coeffs.bank.ci[index].to_bits(), (ci as f32).to_bits());
                }
            }
        }
    }
}

#[test]
fn stretch_anchors_a4_and_is_linear_with_pure_octaves_at_full_stretch() {
    let mut model = salamander();
    let settings = Settings {
        tuning: 1,
        stretch: 0.0,
        ..Settings::default()
    };
    assert_eq!(key_cents(&model, &settings), [0.0; KEYS]);
    let full = key_cents(
        &model,
        &Settings {
            stretch: 100.0,
            ..settings
        },
    );
    let half = key_cents(
        &model,
        &Settings {
            stretch: 50.0,
            ..settings
        },
    );
    let double = key_cents(
        &model,
        &Settings {
            stretch: 200.0,
            ..settings
        },
    );
    assert_eq!(full[48], 0.0);
    for (i, &cents) in full.iter().enumerate() {
        assert_eq!(half[i], 0.5 * cents);
        assert_eq!(double[i], 2.0 * cents);
    }
    for i in 36..48 {
        assert!((full[i] - full[36] * (48 - i) as f64 / 12.0).abs() < 1e-10);
    }
    let log10_b = model.log10_b.unwrap();
    for i in 0..KEYS - 12 {
        let first = |k| equal_frequency(k) * 2.0_f64.powf(full[k] / 1200.0);
        let b = 10.0_f64.powf(log10_b[i]);
        let second = first(i) * 2.0 * ((1.0 + 4.0 * b) / (1.0 + b)).sqrt();
        assert!(
            (1200.0 * (first(i + 12) / second).log2()).abs() < 0.01,
            "key {i}"
        );
        let modes = &model.keys[i].modes;
        let measured_second = first(i) * modes[1].freq / modes[0].freq;
        assert!(
            (1200.0 * (first(i + 12) / measured_second).log2()).abs() < 0.01,
            "recorded partials at key {i}"
        );
    }
    model.log10_b = None;
    assert_eq!(
        key_cents(
            &model,
            &Settings {
                stretch: 100.0,
                ..settings
            }
        ),
        [0.0; KEYS]
    );
}

#[test]
fn temperaments_match_published_intervals_shift_root_and_preserve_a() {
    // Intervals above C from the Yamaha HD-200 manual and the Vallotti/Young fifths.
    let intervals = [
        [
            0., 100., 200., 300., 400., 500., 600., 700., 800., 900., 1000., 1100.,
        ],
        [
            0., 113.7, 203.9, 294.1, 407.8, 498., 611.7, 702., 815.6, 905.9, 996.1, 1109.8,
        ],
        [
            0., 76., 193.2, 310.3, 386.3, 503.4, 579.5, 696.6, 772.6, 889.7, 1006.8, 1082.9,
        ],
        [
            0., 90.2, 192.2, 294.1, 390.2, 498., 588.3, 696.1, 792.2, 888.3, 996.1, 1092.2,
        ],
        [
            0., 90.2, 193.2, 294.1, 386.3, 498., 590.2, 696.6, 792.2, 889.7, 996.1, 1088.3,
        ],
        [
            0., 94.1, 196.1, 298., 392.2, 502., 592.2, 698., 796.1, 894.1, 1000., 1090.2,
        ],
        [
            0., 90.2, 196.1, 294.1, 392.2, 498., 588.3, 698., 792.2, 894.1, 996.1, 1090.2,
        ],
    ];
    let model = salamander();
    for (temperament, scale) in intervals.into_iter().enumerate() {
        for root in 0..12 {
            let cents = key_cents(
                &model,
                &Settings {
                    tuning: 1,
                    stretch: 0.0,
                    temperament,
                    root,
                    ..Settings::default()
                },
            );
            assert_eq!(cents[48], 0.0);
            let offset = |pc| scale[pc] - 100.0 * pc as f64;
            for (key, actual) in cents.into_iter().enumerate() {
                let pc = (21 + key + 12 - root) % 12;
                let a = (9 + 12 - root) % 12;
                let expected = offset(pc) - offset(a);
                assert!(
                    (actual - expected).abs() <= 0.1,
                    "table {temperament}, root {root}, key {key}"
                );
            }
        }
    }
}

#[test]
fn stretched_coefficients_scale_a4_and_mute_modes_crossing_nyquist() {
    let mut model = salamander();
    let rate = 48_000.0;
    let key = 48;
    model.keys[key].modes[1].freq = 23_950.0;
    let settings = Settings {
        tuning: 1,
        stretch: 0.0,
        a4_hz: 466.0,
        ..Settings::default()
    };
    let coeffs = CoeffSet::new(&model, rate, &settings);
    let mut modes = coeffs.indexed_modes(key, &model.keys[key], rate);
    let index = modes.find(|&(_, j)| j == 0).unwrap().0;
    let muted = coeffs
        .indexed_modes(key, &model.keys[key], rate)
        .find(|&(_, j)| j == 1)
        .unwrap()
        .0;
    let (cr, ci) = delta_coeff(model.keys[key].modes[0].decay, 466.0, rate);
    assert_eq!(coeffs.bank.cr[index], cr as f32);
    assert_eq!(coeffs.bank.ci[index], ci as f32);
    assert!(coeffs.muted[muted]);
    assert_eq!(coeffs.gain_abs[muted], 0.0);
}

/// T-049: the frequencies a coefficient set gives each mode, back from its delta-form pole.
fn mode_hz(coeffs: &CoeffSet, index: usize, rate: f64) -> f64 {
    let (re, im) = (
        1.0 + f64::from(coeffs.bank.cr[index]),
        f64::from(coeffs.bank.ci[index]),
    );
    im.atan2(re) * rate / std::f64::consts::TAU
}

#[test]
fn targets_equal_to_the_recorded_tuning_keep_the_coefficients_bit_for_bit() {
    let model = salamander();
    let rate = 48_000.0;
    let settings = Settings::default();
    let targets = KeyTargets {
        hz: std::array::from_fn(|key| recorded_hz(&model, key)),
        follows_a4: false,
    };
    let plain = CoeffSet::new(&model, rate, &settings);
    let targeted = CoeffSet::with_targets(&model, rate, &settings, Some(&targets));
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    for (a, b) in [
        (&plain.bank.cr, &targeted.bank.cr),
        (&plain.bank.ci, &targeted.bank.ci),
        (&plain.bank.dr, &targeted.bank.dr),
        (&plain.bank.di, &targeted.bank.di),
    ] {
        assert_eq!(bits(a), bits(b));
    }
    assert_eq!(plain.muted, targeted.muted);
}

#[test]
fn targets_move_each_first_partial_and_scale_the_rest_of_its_key() {
    let model = salamander();
    let rate = 48_000.0;
    // A 19-EDO keyboard around A4 = 440, absolute; every fifth key keeps its own tuning.
    let mut targets = KeyTargets {
        hz: std::array::from_fn(|key| 440.0 * ((key as f64 - 48.0) / 19.0).exp2()),
        follows_a4: false,
    };
    for key in (0..KEYS).step_by(5) {
        targets.hz[key] = [f64::NAN, 0.0, -1.0, f64::INFINITY][key % 4];
    }
    for a4_hz in [440.0, 415.0] {
        let settings = Settings {
            a4_hz,
            temperament: 3,
            ..Settings::default()
        };
        let own = CoeffSet::new(&model, rate, &settings);
        let coeffs = CoeffSet::with_targets(&model, rate, &settings, Some(&targets));
        for (key, key_model) in model.keys.iter().enumerate() {
            if key % 5 == 0 {
                for span in [
                    coeffs.symp_ranges[key].clone(),
                    coeffs.rest_spans[key].range(),
                ] {
                    assert_eq!(coeffs.bank.cr[span.clone()], own.bank.cr[span.clone()]);
                    assert_eq!(coeffs.bank.ci[span.clone()], own.bank.ci[span]);
                }
                continue;
            }
            let ratio = targets.hz[key] / key_model.modes[0].freq;
            for (b, j) in coeffs.indexed_modes(key, key_model, rate) {
                if coeffs.muted[b] {
                    continue;
                }
                let expected = key_model.modes[j].freq * ratio;
                let cents = 1200.0 * (mode_hz(&coeffs, b, rate) / expected).log2();
                assert!(cents.abs() < 0.01, "key {key} mode {j}: {cents} cents");
            }
        }
    }

    // Scala without a mapping: the targets are for A4 = 440 and follow A4.
    let follows = KeyTargets {
        follows_a4: true,
        ..targets
    };
    let settings = Settings {
        a4_hz: 466.0,
        ..Settings::default()
    };
    let coeffs = CoeffSet::with_targets(&model, rate, &settings, Some(&follows));
    let index = coeffs
        .indexed_modes(48, &model.keys[48], rate)
        .find(|&(_, j)| j == 0)
        .unwrap()
        .0;
    let first = mode_hz(&coeffs, index, rate);
    assert!((1200.0 * (first / 466.0).log2()).abs() < 0.01);
}

#[test]
fn scala_without_a_target_plays_as_recorded_without_the_temperament() {
    let model = salamander();
    let scala = Settings {
        tuning: Settings::TUNING_SCALA,
        temperament: 3,
        root: 2,
        ..Settings::default()
    };
    let recorded: [f64; KEYS] = std::array::from_fn(|key| recorded_cents(&model, key));
    assert_eq!(key_cents(&model, &scala), recorded);
}

#[test]
fn targets_from_mts_and_scala_tables_and_their_tolerance() {
    let notes: [f64; NOTES] = std::array::from_fn(|n| n as f64 + 1.0);
    let mts = KeyTargets::from_notes(&notes);
    assert_eq!(mts.hz[0], 22.0); // A0 = MIDI 21
    assert_eq!(mts.hz[KEYS - 1], 109.0); // C8 = MIDI 108
    assert!(!mts.follows_a4);

    let mut scala = [NoteTuning::Hz(100.0); NOTES];
    scala[21] = NoteTuning::Unmapped;
    scala[22] = NoteTuning::Untuned;
    let targets = KeyTargets::from_scala(&scala, true);
    assert!(targets.hz[0].is_nan() && targets.hz[1].is_nan());
    assert_eq!(targets.hz[2], 100.0);
    assert!(targets.follows_a4);

    let mut moved = mts;
    moved.hz[40] *= (0.009_f64 / 1200.0).exp2();
    assert!(!moved.differs(&mts, 0.01));
    moved.hz[40] *= (0.002_f64 / 1200.0).exp2();
    assert!(moved.differs(&mts, 0.01));
    let mut lost = mts;
    lost.hz[3] = f64::NAN;
    assert!(lost.differs(&mts, 0.01));
    assert!(!lost.differs(&lost, 0.01));
}
