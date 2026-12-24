//! T-130: equal strikes differ a little, by amount, repeatably, and not at all at amount 0.

use std::path::PathBuf;

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::model_file::PianoModelV8;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const RATE: f64 = 48_000.0;
/// 0.15 s: the window the recordings are measured in.
const LEN: usize = 7_200;

type Stereo = [Vec<f32>; 2];

/// The shipped measured model and the physical one: both cores vary.
fn engines() -> Vec<(&'static str, PianoEngine)> {
    ["salamander-c5/2026-12-18", "salamander-c5-physical"]
        .into_iter()
        .map(|name| {
            let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../models/piano")
                .join(name);
            if !dir.join("manifest.toml").exists() {
                let mut versions: Vec<_> = std::fs::read_dir(&dir)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .filter(|p| p.join("manifest.toml").exists())
                    .collect();
                versions.sort();
                dir = versions.pop().expect("a physical model is committed");
            }
            let model = PianoModelV8::load(&dir).unwrap();
            let mut engine = PianoEngine::new(&model).unwrap();
            engine.prepare(RATE, 64);
            (name, engine)
        })
        .collect()
}

fn note(engine: &mut PianoEngine, key: u8, velocity: f32) -> Stereo {
    let mut out = [vec![0.0; LEN], vec![0.0; LEN]];
    let [l, r] = &mut out;
    assert_no_alloc(|| {
        engine.event(Event::NoteOn { key, velocity });
        for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            engine.render(l, r);
        }
    });
    out
}

fn db(x: &Stereo) -> f64 {
    let e: f64 = x.iter().flatten().map(|&v| f64::from(v).powi(2)).sum();
    10.0 * e.log10()
}

fn difference_db(a: &Stereo, b: &Stereo) -> f64 {
    let e: f64 = a
        .iter()
        .flatten()
        .zip(b.iter().flatten())
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum();
    10.0 * (e.max(1e-300)).log10() - db(b)
}

#[test]
fn amount_zero_is_the_engine_without_variation() {
    for (name, mut engine) in engines() {
        assert_eq!(engine.strike_variation(), 0.0, "{name}: off by default");
        let plain = note(&mut engine, 60, 0.6);
        engine.reset();
        // after an excursion the exact path is back
        engine.set_strike_variation(1.0);
        note(&mut engine, 60, 0.6);
        engine.reset();
        engine.set_strike_variation(0.0);
        assert!(note(&mut engine, 60, 0.6) == plain, "{name}");
    }
}

#[test]
fn equal_strikes_differ_by_a_little_and_a_reset_repeats_them() {
    for (name, mut engine) in engines() {
        engine.set_strike_variation(1.0);
        let run = |engine: &mut PianoEngine| {
            engine.reset();
            // different keys: every strike starts from strings at rest
            let first = [48u8, 52, 55, 60, 64, 67].map(|key| note(engine, key, 0.6));
            (first, note(engine, 72, 0.6))
        };
        let a = run(&mut engine);
        let b = run(&mut engine);
        assert!(a == b, "{name}: a bounce must repeat");

        // the first strike after a reset against one with another number
        engine.reset();
        let one = note(&mut engine, 60, 0.6);
        engine.reset();
        engine.event(Event::NoteOn {
            key: 108,
            velocity: 0.01,
        });
        engine.event(Event::NoteOff { key: 108 });
        let two = note(&mut engine, 60, 0.6);
        let d = difference_db(&one, &two);
        assert!((-45.0..-6.0).contains(&d), "{name}: difference {d:.1} dB");
        assert!((db(&one) - db(&two)).abs() < 4.0, "{name}");
    }
}

#[test]
fn a_larger_amount_differs_more_and_bad_values_are_safe() {
    for (name, mut engine) in engines() {
        let plain = note(&mut engine, 57, 0.5);
        let d = [0.5, 1.0, 2.0].map(|amount| {
            engine.reset();
            engine.set_strike_variation(amount);
            difference_db(&note(&mut engine, 57, 0.5), &plain)
        });
        assert!(d[0] < d[1] && d[1] < d[2], "{name}: {d:?}");
        for (value, want) in [
            (f32::NAN, 0.0),
            (-1.0, 0.0),
            (9.0, PianoEngine::STRIKE_VARIATION_MAX),
        ] {
            engine.set_strike_variation(value);
            assert_eq!(engine.strike_variation(), want);
        }
        for velocity in [f32::MIN_POSITIVE, 1.0 / 127.0, 1.0] {
            engine.reset();
            assert!(
                note(&mut engine, 57, velocity)
                    .iter()
                    .flatten()
                    .all(|x| x.is_finite()),
                "{name}"
            );
        }
    }
}
