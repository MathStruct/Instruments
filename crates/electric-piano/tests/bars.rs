//! The struck bars' engine against the Julia reference, and the physics Spec 006 asks for.

use std::f64::consts::TAU;
use std::path::Path;

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_dsp::{Event, Processor};
use instruments_electric_piano::bars::{BarEngine, Quality};
use instruments_electric_piano::model_file::{Bar, BarModel, Mode, Stage, StageKind};
use instruments_model_format::{EventKind, GoldenVectors};

#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const PIANOS: [&str; 3] = ["tine-piano", "reed-piano", "fitted-tine-piano"];

fn load(name: &str) -> (BarModel, GoldenVectors) {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/electric-piano");
    let directory = match name {
        "fitted-tine-piano" => "tine-piano-fitted/2026-12-27".to_owned(),
        _ => format!("{name}-published/2026-12-26"),
    };
    let (model, golden) = BarModel::load(&models.join(directory)).unwrap();
    (model, golden.unwrap())
}

fn engine(model: BarModel, rate: f64) -> BarEngine {
    let mut e = BarEngine::new(model);
    e.prepare(rate, 4096);
    e
}

/// `n` samples in blocks of `block`, with events at their samples. Nothing may allocate.
fn play(e: &mut BarEngine, n: usize, events: &[(usize, Event)], block: usize) -> Vec<f32> {
    let (mut left, mut right) = (vec![0.0; n], vec![0.0; n]);
    let mut at = 0;
    let mut events = events.iter().peekable();
    assert_no_alloc(|| {
        while at < n {
            let end = (at + block).min(n);
            while at < end {
                while let Some((_, event)) = events.next_if(|(s, _)| *s <= at) {
                    e.event(*event);
                }
                let to = events.peek().map_or(end, |(s, _)| end.min(*s));
                e.render(&mut left[at..to], &mut right[at..to]);
                at = to;
            }
        }
    });
    assert_eq!(left, right);
    assert!(left.iter().all(|x| x.is_finite()));
    left
}

fn on(key: u8, velocity: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: velocity / 127.0,
    }
}

fn off(key: u8) -> Event {
    Event::NoteOff { key }
}

fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |p, y| p.max(f64::from(y.abs())))
}

/// Level of the line at `hz`, by correlation under a Hann window.
fn line(x: &[f32], hz: f64, rate: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &y) in x.iter().enumerate() {
        let window = 1.0 - (TAU * i as f64 / x.len() as f64).cos();
        let (sin, cos) = (TAU * hz * i as f64 / rate).sin_cos();
        re += window * f64::from(y) * cos;
        im += window * f64::from(y) * sin;
    }
    2.0 * re.hypot(im) / x.len() as f64
}

fn db(a: f64, b: f64) -> f64 {
    20.0 * (a / b).log10()
}

/// One bar mode per key, all keys alike but in pitch.
fn simple(change: impl Fn(&mut Bar)) -> BarModel {
    let mut model = load("tine-piano").0;
    model.manifest.stages.clear();
    for bar in &mut model.bars {
        bar.modes.truncate(1);
        bar.gain = 1e-3;
        change(bar);
    }
    model
}

#[test]
fn all_pianos_follow_the_reference() {
    for name in PIANOS {
        let (model, golden) = load(name);
        let events: Vec<_> = golden
            .events()
            .iter()
            .map(|e| {
                let event = match e.kind {
                    EventKind::NoteOn => on(e.key, e.velocity),
                    EventKind::NoteOff => off(e.key),
                    EventKind::PedalDown => Event::Sustain(1.0),
                    EventKind::PedalUp => Event::Sustain(0.0),
                    other => panic!("{other:?}"),
                };
                (e.sample as usize, event)
            })
            .collect();
        let expected = golden.output().data();
        let mut first: Option<Vec<f32>> = None;
        for &block in &golden.spec().block_sizes {
            let mut e = engine(model.clone(), 48_000.0);
            let late = e.latency_samples() as usize;
            let got = play(&mut e, expected.len() + late, &events, block);
            let off = got[late..]
                .iter()
                .zip(expected)
                .fold(0.0_f64, |m, (a, b)| m.max(f64::from((a - b).abs())));
            let rel = off / peak(expected);
            println!("{name}, blocks of {block}: {rel:.2e} of the peak");
            // What the files allow. Measured: under 1e-4.
            assert!(rel < 2e-4, "{name}: {rel:.2e}");
            // Blocks change nothing at all.
            assert!(
                first.get_or_insert_with(|| got.clone()) == &got,
                "{name}, blocks of {block}"
            );
        }
    }
}

/// The first versions of the published pianos (2026-12-24) had contacts so long in the top octaves
/// that some soft strikes nearly vanished and still softer ones were louder.
#[test]
fn no_softer_strike_is_louder_in_the_top_octaves() {
    for name in PIANOS {
        let (model, _) = load(name);
        let keys = model.manifest.keys;
        let top = keys.first_midi + u8::try_from(keys.count).unwrap() - 1;
        for key in [72, 84, 90, top] {
            let mut last = 0.0;
            for velocity in [1, 4, 8, 12, 16, 20, 24, 28, 34, 40, 60, 90, 127] {
                let mut e = engine(model.clone(), 48_000.0);
                let x = play(&mut e, 9600, &[(0, on(key, velocity as f32))], 256);
                let rms = x.iter().map(|y| f64::from(*y).powi(2)).sum::<f64>().sqrt();
                assert!(rms > last, "{name}, key {key}, velocity {velocity}");
                last = rms;
            }
        }
    }
}

#[test]
fn every_rate_gives_the_same_harmonics() {
    for name in PIANOS {
        let lines = |rate: f64| -> Vec<f64> {
            let mut out = vec![];
            for key in [40u8, 64, 88] {
                let mut e = engine(load(name).0, rate);
                let n = (0.6 * rate) as usize;
                let x = play(&mut e, n, &[(0, on(key, 110.0))], 256);
                let from = (0.1 * rate) as usize + e.latency_samples() as usize;
                let f = 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2();
                out.extend(
                    (1..5)
                        .map(|k| f * f64::from(k))
                        .filter(|f| *f < 8000.0)
                        .map(|f| line(&x[from..from + (0.4 * rate) as usize], f, rate)),
                );
            }
            out
        };
        let expected = lines(48_000.0);
        for rate in [44_100.0, 88_200.0, 96_000.0, 192_000.0] {
            for (i, (a, b)) in lines(rate).iter().zip(&expected).enumerate() {
                let d = db(*a, *b);
                assert!(d.abs() < 0.1, "{name}, {rate} Hz, line {i}: {d:.3} dB");
            }
        }
    }
}

/// Brings key 57 of the Tine Piano from its hardest swing, 1.45 widths, to 0.05.
const SMALL: f64 = 0.05 / 1.45;

#[test]
fn harmonics_of_a_small_swing_fade_in_proportion() {
    // Spec 006: at most 0.05 widths around a rest position of 0.3.
    let model = simple(|b| {
        b.rest = 0.3;
        b.modes[0].t60_s = 2.0;
        b.impulse *= SMALL;
    });
    let mut e = engine(model, 48_000.0);
    let x = play(&mut e, 72_000, &[(0, on(57, 127.0))], 512);
    let fall = |k: f64| {
        let level = |at: usize| line(&x[at..at + 9600], 220.0 * k, 48_000.0);
        db(level(4800), level(24_000))
    };
    let first = fall(1.0);
    // 60 dB in 2 s, 0.4 s apart.
    assert!((first - 12.0).abs() < 0.1, "{first}");
    assert!(
        (fall(2.0) / first - 2.0).abs() < 0.02,
        "{}",
        fall(2.0) / first
    );
    assert!(
        (fall(3.0) / first - 3.0).abs() < 0.05,
        "{}",
        fall(3.0) / first
    );
}

#[test]
fn the_rest_position_voices_the_note() {
    let second = |rest: f64| {
        let model = simple(|b| {
            b.rest = rest;
            b.impulse *= SMALL;
        });
        let mut e = engine(model, 48_000.0);
        let x = play(&mut e, 24_000, &[(0, on(57, 127.0))], 512);
        db(
            line(&x[4800..], 440.0, 48_000.0),
            line(&x[4800..], 220.0, 48_000.0),
        )
    };
    assert!(second(0.0) > 20.0, "centred: the octave, {}", second(0.0));
    assert!(
        second(0.5) < -20.0,
        "aside: the fundamental, {}",
        second(0.5)
    );
}

#[test]
fn keys_do_not_modulate_each_other() {
    let (model, _) = load("tine-piano");
    let one =
        |events: &[(usize, Event)]| play(&mut engine(model.clone(), 48_000.0), 24_000, events, 256);
    let [a, b] = [(0, on(40, 120.0)), (500, on(47, 120.0))];
    let (x, y, both) = (one(&[a]), one(&[b]), one(&[a, b]));
    let off = both
        .iter()
        .zip(x.iter().zip(&y))
        .map(|(s, (x, y))| s - (x + y))
        .collect::<Vec<_>>();
    assert!(
        peak(&off) < 1e-6 * peak(&both),
        "{:.1e}",
        peak(&off) / peak(&both)
    );
}

#[test]
fn dampers_follow_key_and_pedals() {
    let (model, _) = load("tine-piano");
    let left = |events: &[(usize, Event)]| {
        let x = play(&mut engine(model.clone(), 48_000.0), 48_000, events, 100);
        peak(&x[43_000..])
    };
    let strike = (0, on(52, 100.0));
    let up = (9600, off(52));
    let held = left(&[strike]);
    let damped = left(&[strike, up]);
    assert!(damped < 1e-3 * held, "{damped} {held}");
    let pedal = |travel: f32| left(&[strike, (4800, Event::Sustain(travel)), up]);
    assert_eq!(pedal(1.0), held);
    assert_eq!(pedal(0.2), damped);
    let half = pedal(0.6);
    assert!(
        half > 10.0 * damped && half < 0.9 * held,
        "{damped} {half} {held}"
    );
    // The pedal catches a note that is being damped; letting it go damps it.
    let late = left(&[strike, up, (10_000, Event::Sustain(1.0))]);
    assert!(late > 10.0 * damped && late < held);
    assert!(
        left(&[
            strike,
            (4800, Event::Sustain(1.0)),
            up,
            (12_000, Event::Sustain(0.0))
        ]) < 0.01 * held
    );
    // The sostenuto pedal holds the keys that were down, and no others.
    assert_eq!(left(&[strike, (4800, Event::Sostenuto(true)), up]), held);
    let other = left(&[(0, Event::Sostenuto(true)), strike, up]);
    assert!(other < 1e-3 * held);
}

#[test]
fn a_key_up_during_the_contact_waits_for_the_hammer() {
    let (model, _) = load("tine-piano");
    let mut e = engine(model, 48_000.0);
    let x = play(&mut e, 48_000, &[(0, on(52, 100.0)), (5, off(52))], 64);
    assert!(peak(&x[..4800]) > 1e-3 && peak(&x[24_000..]) < 1e-4 * peak(&x));

    // Exactly as if the key were held, until the hammer leaves after 20 ms (960 samples).
    let model = simple(|b| {
        b.contact_s = 0.02;
        b.damper_rate = 100.0;
    });
    let play_it = |events: &[(usize, Event)]| {
        let mut e = engine(model.clone(), 48_000.0);
        play(&mut e, 2_400, events, 64)
    };
    let held = play_it(&[(0, on(52, 127.0))]);
    let released = play_it(&[(0, on(52, 127.0)), (5, off(52))]);
    assert!(peak(&held[..960]) > 0.0);
    assert_eq!(held[..960], released[..960]);
    assert!(peak(&released[1_900..]) < 0.5 * peak(&held[1_900..]));
}

#[test]
fn a_new_strike_adds_to_the_motion() {
    // Half a period later the bar moves against the hammer: the strike takes motion away.
    let model = simple(|b| {
        b.impulse *= 1e-3;
        b.contact_s = 1e-4;
        b.modes[0].t60_s = 100.0;
    });
    let level = |gap: f64| {
        let period = 48_000.0 / 220.0;
        let events = [
            (0, on(57, 127.0)),
            ((gap * period).round() as usize, on(57, 127.0)),
        ];
        let x = play(&mut engine(model.clone(), 48_000.0), 24_000, &events, 64);
        line(&x[12_000..], 220.0, 48_000.0)
    };
    let ratio = level(10.5) / level(10.0);
    assert!(ratio < 0.05, "{ratio}");
}

#[test]
fn tuning_moves_a_key_even_while_it_sounds() {
    let mut e = engine(load("tine-piano").0, 48_000.0);
    let before = play(&mut e, 24_000, &[(0, on(69, 90.0))], 64);
    e.tune(69, 100.0);
    let after = play(&mut e, 24_000, &[], 64);
    let up = 440.0 * 2f64.powf(1.0 / 12.0);
    assert!(
        db(
            line(&before[4800..], 440.0, 48e3),
            line(&before[4800..], up, 48e3)
        ) > 30.0
    );
    assert!(
        db(
            line(&after[4800..], up, 48e3),
            line(&after[4800..], 440.0, 48e3)
        ) > 30.0
    );
    // No jump where it changes: the step there is like those around it.
    let joined: Vec<f32> = before[23_000..]
        .iter()
        .chain(&after[..1000])
        .copied()
        .collect();
    let step = |r: std::ops::Range<usize>| {
        r.map(|i| (joined[i] - joined[i - 1]).abs())
            .fold(0.0, f32::max)
    };
    assert!(
        step(990..1020) < 1.2 * step(500..900),
        "{} {}",
        step(990..1020),
        step(500..900)
    );
}

#[test]
fn it_falls_silent_and_wakes_again() {
    let mut e = engine(load("reed-piano").0, 48_000.0);
    assert!(!e.is_active());
    let first = play(&mut e, 48_000, &[(0, on(60, 100.0)), (9600, off(60))], 480);
    assert!(peak(&first) > 1e-3 && !e.is_active() && e.active_keys() == 0);
    assert_eq!(peak(&first[40_000..]), 0.0);
    let again = play(&mut e, 48_000, &[(0, on(60, 100.0)), (9600, off(60))], 480);
    assert!((peak(&again) / peak(&first) - 1.0).abs() < 1e-6);
    // Keys it does not have, and values that are none.
    let nothing = [
        (0, on(32, 100.0)),
        (0, on(97, 100.0)),
        (0, on(255, 100.0)),
        (0, Event::Sustain(f32::NAN)),
        (0, Event::Gain(f32::INFINITY)),
        (0, on(60, f32::NAN)),
    ];
    assert_eq!(peak(&play(&mut e, 1000, &nothing, 64)), 0.0);
    e.event(Event::Sostenuto(true));
    assert!(!e.caught(60), "a strike that was none holds no key");
    e.event(Event::Sostenuto(false));
    play(
        &mut e,
        1000,
        &[(0, on(60, 100.0)), (0, Event::Sustain(1.0))],
        64,
    );
    let quiet = play(&mut e, 1000, &[(0, Event::AllNotesOff)], 64);
    assert!(peak(&quiet) == 0.0 && !e.is_active());
}

#[test]
fn extreme_playing_stays_finite_and_bounded() {
    for name in PIANOS {
        for (rate, quality) in [
            (44_100.0, Quality::High),
            (192_000.0, Quality::High),
            (48_000.0, Quality::Low),
            (8000.0, Quality::High),
        ] {
            let mut e = BarEngine::new(load(name).0);
            e.set_quality(quality);
            e.prepare(rate, 512);
            let mut events = vec![(0, Event::Sustain(1.0))];
            for i in 0..2000usize {
                let key = 20 + (i * 37 % 90) as u8;
                events.push((i * 7, on(key, [127.0, 0.0, 1.0, 1000.0][i % 4])));
                events.push((i * 7 + 3, Event::Sustain((i % 11) as f32 / 10.0)));
                if i % 3 == 0 {
                    events.push((i * 7 + 5, off(key)));
                }
            }
            let x = play(&mut e, 20_000, &events, 333);
            assert!(peak(&x) < 100.0, "{name} {rate}: {}", peak(&x));
        }
    }
}

#[test]
fn low_quality_is_near_and_without_delay() {
    let (model, _) = load("tine-piano");
    let run = |quality| {
        let mut e = BarEngine::new(model.clone());
        e.set_quality(quality);
        e.prepare(48_000.0, 512);
        let late = e.latency_samples();
        let x = play(&mut e, 24_000, &[(0, on(60, 90.0))], 256);
        (
            late,
            line(&x[4800..], 261.626, 48e3),
            line(&x[4800..], 523.251, 48e3),
        )
    };
    let (low, high) = (run(Quality::Low), run(Quality::High));
    assert_eq!((low.0, high.0), (0, 7));
    assert!(db(low.1, high.1).abs() < 0.05 && db(low.2, high.2).abs() < 0.05);
}

#[test]
fn the_gain_glides() {
    let mut e = engine(load("reed-piano").0, 48_000.0);
    let x = play(&mut e, 24_000, &[(0, on(60, 100.0))], 64);
    e.event(Event::Gain(0.0));
    let y = play(&mut e, 24_000, &[], 64);
    assert!(peak(&y[..48]) > 0.3 * peak(&x[23_000..]) && peak(&y[12_000..]) < 1e-6);
}

#[test]
fn values_at_the_limits_of_the_format_stay_finite() {
    let mut model = simple(|b| {
        b.modes[0] = Mode {
            freq_hz: 10.0,
            t60_s: 1.0,
            amp: 1e6,
        };
        (b.impulse, b.contact_s, b.damper_rate, b.rest) = (1e9, 1e-5, 0.0, 0.0);
        (b.width, b.width_far, b.gain) = (1e-6, 1e-6, 1000.0);
    });
    model.manifest.stages = load("tine-piano").0.manifest.stages;
    for quality in [Quality::Low, Quality::High] {
        let mut e = BarEngine::new(model.clone());
        e.set_quality(quality);
        e.prepare(8000.0, 64);
        // `play` checks that every sample is finite.
        play(&mut e, 8000, &[(0, on(60, 127.0))], 64);
    }
}

#[test]
fn any_finite_gain_gives_finite_sound() {
    let mut e = engine(load("reed-piano").0, 48_000.0);
    e.set_gain(f32::MAX);
    let events = [
        (0, Event::Gain(-f32::MAX)),
        (10, on(60, 127.0)),
        (500, Event::Gain(f32::MAX)),
    ];
    play(&mut e, 1000, &events, 64);
}

#[test]
fn a_quiet_note_turned_up_is_not_cut_off() {
    // At gain 1 the note would lie below what counts as silence.
    let model = simple(|b| {
        (b.impulse, b.contact_s, b.gain) = (1e-3, 1e-5, 1e-4);
        b.modes[0].t60_s = 2.0;
    });
    let mut e = engine(model, 48_000.0);
    e.set_gain(1000.0);
    let x = play(&mut e, 4800, &[(0, on(69, 127.0))], 64);
    assert!(
        peak(&x) > 1e-6 && peak(&x[2400..]) > 0.5 * peak(&x[..2400]),
        "{}",
        peak(&x)
    );
}

#[test]
fn tuning_during_the_contact_drives_the_new_pitch() {
    let model = simple(|b| b.contact_s = 2e-3);
    // Tuned two octaves up one sample after the strike, or before it.
    let level = |early: bool| {
        let mut e = engine(model.clone(), 48_000.0);
        if early {
            e.tune(100, 2400.0);
        }
        play(&mut e, 1, &[(0, on(100, 127.0))], 64);
        e.tune(100, 2400.0);
        line(&play(&mut e, 4800, &[], 64)[800..], 2637.02 * 4.0, 48e3)
    };
    let d = db(level(false), level(true));
    assert!(d.abs() < 1.0, "{d} dB");
}

#[test]
fn a_short_note_keeps_the_filters_tail() {
    // The bar is silent within one look, the slow pole is not.
    let mut model = simple(|b| {
        b.modes[0] = Mode {
            freq_hz: 440.0,
            t60_s: 1e-3,
            amp: 1.0,
        };
        (b.impulse, b.contact_s, b.damper_rate, b.gain) = (1.0, 1e-5, 0.0, 1000.0);
    });
    model.manifest.stages = vec![Stage {
        kind: StageKind::OnePoleLowpass,
        corner_hz: 1.0,
    }];
    let mut e = BarEngine::new(model);
    e.set_quality(Quality::Low);
    e.prepare(8000.0, 64);
    let x = play(&mut e, 800, &[(0, on(69, 127.0))], 64);
    assert_eq!(e.active_keys(), 0);
    let fall = f64::from(x[700] / x[100]);
    assert!(
        (fall - (-TAU * 600.0 / 8000.0).exp()).abs() < 1e-3,
        "{fall}"
    );
    // It does end.
    play(&mut e, 8000 * 5, &[], 512);
    assert!(!e.is_active());
}

#[test]
fn a_key_without_gain_does_not_keep_the_engine_awake() {
    let mut e = engine(simple(|b| b.gain = 0.0), 48_000.0);
    e.event(on(60, 1.0));
    e.event(Event::Sostenuto(true));
    assert!(!e.is_active() && e.caught(60));
}

#[test]
fn a_mode_that_crosses_the_highest_frequency_comes_back() {
    // In low quality modes from 12 kHz on are left out; this one crosses there and back.
    let (model, key, hz) = below_12_khz();
    let away = 1200.0 * (12_010.0 / hz).log2();
    let play_it = |there: f64| {
        let mut e = BarEngine::new(model.clone());
        e.set_quality(Quality::Low);
        e.prepare(44_100.0, 4096);
        play(&mut e, 200, &[(0, on(key, 127.0))], 64);
        e.tune(key, there);
        play(&mut e, 64, &[], 64);
        e.tune(key, 0.0);
        line(&play(&mut e, 2_048, &[], 64), hz, 44_100.0)
    };
    let change = db(play_it(away), play_it(-away));
    assert!(change.abs() < 1.0, "{change} dB");
}

/// A mode that the tuning has carried past the highest frequency for new strikes goes on through
/// the next one: cut off, it would leave with a jump.
#[test]
fn a_new_strike_does_not_cut_a_mode_past_the_highest_frequency() {
    let (model, key, hz) = below_12_khz();
    let there = 12_010.0;
    let level = |strike: bool| {
        let mut e = BarEngine::new(model.clone());
        e.set_quality(Quality::Low);
        e.prepare(44_100.0, 4096);
        play(&mut e, 200, &[(0, on(key, 127.0))], 64);
        e.tune(key, 1200.0 * (there / hz).log2());
        // The softest strike hardly moves this mode.
        let again = [(64, on(key, 1.0))];
        let x = play(&mut e, 2_112, if strike { &again } else { &[] }, 64);
        line(&x[64..], there, 44_100.0)
    };
    let change = db(level(true), level(false));
    assert!(change.abs() < 2.0, "{change} dB");
}

/// It goes on, but the new hammer does not push it: it would never leave.
#[test]
fn a_new_strike_does_not_push_a_mode_past_the_highest_frequency() {
    let again = |amp: f64| {
        let mut e = BarEngine::new(simple(|b| {
            let low = Mode {
                freq_hz: 200.0,
                t60_s: 20.0,
                ..b.modes[0]
            };
            let high = Mode {
                freq_hz: 11_900.0,
                t60_s: 0.05,
                amp: amp * low.amp,
            };
            b.modes = vec![low, high];
        }));
        e.set_quality(Quality::Low);
        e.prepare(44_100.0, 4096);
        play(&mut e, 200, &[(0, on(60, 127.0))], 64);
        e.tune(60, 20.0);
        // The high mode dies out while the low one keeps the key sounding.
        play(&mut e, 22_050, &[], 64);
        play(&mut e, 2_048, &[(0, on(60, 127.0))], 64)
    };
    // As if the bar had no such mode.
    let (with, without) = (again(1.0), again(0.0));
    let off = with.iter().zip(&without).map(|(a, b)| (a - b).abs());
    let off = f64::from(off.fold(0.0, f32::max)) / peak(&without);
    assert!(off < 1e-5, "{off:.2e} of the peak");
}

/// The Tine Piano, the key with the highest mode below 12 kHz, where [`Quality::Low`] ends, and
/// that mode's frequency.
fn below_12_khz() -> (BarModel, u8, f64) {
    let (model, _) = load("tine-piano");
    let highest = |modes: &[Mode]| {
        let below = modes.iter().map(|m| m.freq_hz).filter(|f| *f < 12_000.0);
        below.fold(0.0, f64::max)
    };
    let (k, hz) = (model.bars.iter().map(|b| highest(&b.modes)).enumerate())
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let key = model.manifest.keys.first_midi + k as u8;
    (model, key, hz)
}
