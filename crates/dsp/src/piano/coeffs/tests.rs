//! T-047: per-note edits and the *Voicing* settings in the coefficients, on the committed model.

use std::path::Path;

use instruments_model_format::piano::PianoModelV5;

use super::*;
use crate::piano::edits::{NoteEdits, NoteField};
use crate::piano::resonator::delta_coeff;

const RATE: f64 = 48_000.0;
const C4: u8 = 60;
const K: usize = 39; // C4's key index

fn salamander() -> PianoModel {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5/2026-12-07-r4");
    PianoModel::new(&PianoModelV5::load(&path).unwrap()).unwrap()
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
    t
}

fn all(c: &CoeffSet) -> Vec<Vec<u32>> {
    tables(c, 0..c.bank.len())
}

fn span(c: &CoeffSet, k: usize) -> std::ops::Range<usize> {
    c.spans[k].start..c.spans[k].start + c.modes[k]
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
    let r = span(&plain, K);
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
                tables(&set, span(&set, k)),
                tables(&plain, span(&plain, k)),
                "{field:?} changed key {k}"
            );
            assert_eq!(set.contact[k], 1.0);
        }
        for (j, b) in r.clone().enumerate() {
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
    let r = span(
        &CoeffSet::with_targets(&model, RATE, &Settings::default(), None),
        K,
    );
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
    assert_eq!(tables(&halved, r.clone()), tables(&plain, r.clone()));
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
    assert_eq!(tables(&sum, r.clone()), tables(&two, r.clone()));
    // release and contact multiply
    let s = Settings {
        release: 2.0,
        contact: 2.0,
        ..Settings::default()
    };
    let mut e = edited(NoteField::Release, 0.5);
    e.set(C4, NoteField::Contact, 0.75);
    let set = CoeffSet::build(&model, RATE, &s, None, Some(&e));
    assert_eq!(tables(&set, r.clone()), tables(&plain, r.clone()));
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
    for b in r {
        let close = |a: f32, b: f32| (a - b).abs() <= 2e-5 * b.abs().max(1e-6);
        assert!(close(tuned.bank.ci[b], plain.bank.ci[b]), "mode {b}");
    }
}

/// D1: tune applies on top of an external (Scala or MTS-ESP) target too.
#[test]
fn tune_applies_on_top_of_key_targets() {
    use crate::piano::tuning::KeyTargets;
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
    for b in span(&up, K) {
        let close = |a: f32, b: f32| (a - b).abs() <= 2e-5 * b.abs().max(1e-6);
        assert!(close(up.bank.ci[b], moved.bank.ci[b]), "mode {b}");
    }
}
