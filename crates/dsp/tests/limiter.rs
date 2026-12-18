//! T-111 D2: the output safety limiter.

#![allow(clippy::float_cmp)]

use instruments_dsp::db_to_gain;
use instruments_dsp::limiter::{CEILING, CEILING_DB, HOLD_S, OutputLimiter, RELEASE_S};

const RATE: f64 = 48_000.;

fn sine(amplitude: f32, hz: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| amplitude * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin())
        .collect()
}

#[test]
fn the_ceiling_is_minus_one_dbfs() {
    assert_eq!(CEILING_DB, -1.0);
    assert!((CEILING - db_to_gain(-1.0)).abs() < 1e-7);
}

#[test]
fn a_signal_below_the_ceiling_passes_bit_exact() {
    let mut limiter = OutputLimiter::new(RATE);
    let mut l = sine(0.85, 440., 4800);
    let mut r = sine(-0.6, 220., 4800);
    let (l0, r0) = (l.clone(), r.clone());
    limiter.process(&mut l, &mut r);
    assert_eq!(l, l0);
    assert_eq!(r, r0);
    assert_eq!(limiter.gain(), 1.0);
}

#[test]
fn a_burst_seven_db_over_full_scale_stays_at_or_below_the_ceiling() {
    let mut limiter = OutputLimiter::new(RATE);
    let amplitude = db_to_gain(7.0);
    // Block sizes as hosts use them, including 1 and odd ones.
    let mut l = sine(amplitude, 55., 24_000);
    let mut r = sine(amplitude * 0.5, 82.5, 24_000);
    let mut at = 0;
    for size in [1, 64, 513, 128, 7].iter().cycle() {
        if at == l.len() {
            break;
        }
        let end = (at + size).min(l.len());
        limiter.process(&mut l[at..end], &mut r[at..end]);
        at = end;
    }
    let peak = l.iter().chain(&r).fold(0f32, |m, x| m.max(x.abs()));
    assert!(peak <= CEILING, "{peak}");
    // It limits, it does not mute: the loud passage still reaches the ceiling.
    assert!(peak > CEILING * 0.99, "{peak}");
}

#[test]
fn the_gain_returns_to_unity_after_the_peak() {
    let mut limiter = OutputLimiter::new(RATE);
    let (mut l, mut r) = (vec![4.0f32], vec![0.0f32]);
    limiter.process(&mut l, &mut r);
    assert!((l[0] - CEILING).abs() < 1e-6);
    assert!(limiter.gain() < 0.25);
    // Quiet signal afterwards: within twenty release times the limiter is back to bit-exact.
    let n = (20. * RELEASE_S * RATE) as usize;
    let mut l = sine(0.1, 440., n);
    let mut r = l.clone();
    let tail = l[n - 100..].to_vec();
    limiter.process(&mut l, &mut r);
    assert_eq!(limiter.gain(), 1.0);
    assert_eq!(&l[n - 100..], &tail[..]);
}

#[test]
fn the_channels_are_linked() {
    let mut limiter = OutputLimiter::new(RATE);
    let mut l = sine(3.0, 100., 2400);
    let mut r: Vec<f32> = l.iter().map(|x| x * 0.25).collect();
    limiter.process(&mut l, &mut r);
    for (a, b) in l.iter().zip(&r) {
        assert!((a * 0.25 - b).abs() <= 1e-6, "{a} {b}");
    }
}

#[test]
fn non_finite_samples_become_silence_and_leave_the_gain_alone() {
    let mut limiter = OutputLimiter::new(RATE);
    let mut l = [0.5, f32::NAN, f32::INFINITY, 0.5];
    let mut r = [0.5, 0.0, 0.0, f32::NEG_INFINITY];
    limiter.process(&mut l, &mut r);
    assert_eq!(l, [0.5, 0.0, 0.0, 0.0]);
    assert_eq!(r, [0.5, 0.0, 0.0, 0.0]);
    assert_eq!(limiter.gain(), 1.0);
}

#[test]
fn reset_forgets_the_gain_reduction() {
    let mut limiter = OutputLimiter::new(RATE);
    let (mut l, mut r) = ([10.0f32; 16], [10.0f32; 16]);
    limiter.process(&mut l, &mut r);
    assert!(limiter.gain() < 0.1);
    limiter.reset();
    assert_eq!(limiter.gain(), 1.0);
    let (mut l, mut r) = ([0.5f32; 4], [0.5f32; 4]);
    limiter.process(&mut l, &mut r);
    assert_eq!(l, [0.5; 4]);
}

#[test]
fn the_release_time_follows_the_sample_rate() {
    // The same time course at 48 and 96 kHz: after 50 ms both have recovered alike.
    let after = |rate: f64| {
        let mut limiter = OutputLimiter::new(rate);
        let (mut l, mut r) = (vec![2.0f32], vec![0.0f32]);
        limiter.process(&mut l, &mut r);
        let n = (0.25 * rate) as usize;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        limiter.process(&mut l, &mut r);
        limiter.gain()
    };
    let (a, b) = (after(48_000.), after(96_000.));
    assert!(a > 0.5 && a < 1.0, "{a}");
    assert!((a - b).abs() < 1e-3, "{a} {b}");
}

/// D2/D2a: after the last sample that lowered the gain, it stays down for 40 ms (one period
/// of A0), then rises.
#[test]
fn the_gain_holds_forty_ms_after_an_overload_then_releases() {
    assert_eq!(HOLD_S, 0.040);
    let hold = (HOLD_S * RATE).round() as usize;
    let mut limiter = OutputLimiter::new(RATE);
    let n = 1 + hold + 480;
    let mut l = vec![0.5_f32; n];
    l[0] = 2.0;
    let mut r = l.clone();
    limiter.process(&mut l, &mut r);
    let held = 0.5 * CEILING / 2.0;
    assert!(
        (l[0] - CEILING).abs() < 1e-6,
        "peak at the ceiling: {}",
        l[0]
    );
    for (i, &x) in l[1..=hold].iter().enumerate() {
        assert!((x - held).abs() < 1e-6, "sample {} not held: {x}", i + 1);
    }
    assert!(
        l[hold + 2] > held,
        "no release after the hold: {}",
        l[hold + 2]
    );
    assert!(l[n - 1] > l[hold + 2], "release does not rise");
}
