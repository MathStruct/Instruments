use super::*;

const RATE: f64 = 48_000.;
const RAMP: usize = 960;

#[test]
fn selected_response_can_be_shifted_at_supported_rates() {
    for rate in [44_100., 48_000., 96_000., 192_000.] {
        let setup = RoomSetup::parse(SELECTED_SETUP).unwrap();
        let kernel = setup.octave_wet_kernel(rate).unwrap();
        assert_eq!(kernel[..LATENCY], [[0.; 2]; LATENCY]);
        assert!(kernel[LATENCY..].iter().any(|tap| *tap != [0.; 2]));
        assert!(shift_kernel(&kernel).is_ok());
    }
    let mut invalid = [[0.; 2]; LATENCY + 1];
    invalid[LATENCY - 1][1] = 1e-12;
    assert!(shift_kernel(&invalid).is_err());
}

#[test]
fn switching_is_linear_and_has_no_step_larger_than_the_signal() {
    let mut kernel = vec![[0.; 2]; LATENCY + 1];
    kernel[LATENCY] = [0.5, 0.25];
    let mut room = Room::new(RATE, &kernel).unwrap();
    // A repeating triangle gives the dry signal a known maximum adjacent step.
    let dry: Vec<_> = (0..(2 * RAMP + 5))
        .map(|i| (16 - (i as i32 % 32 - 16).abs()) as f32 / 16.)
        .collect();
    let mut left = dry.clone();
    let mut right = dry.clone();
    room.process(&mut left[..1], &mut right[..1]);
    room.set(true, 0.);
    room.process(&mut left[1..RAMP + 3], &mut right[1..RAMP + 3]);
    room.set(false, 0.);
    room.process(&mut left[RAMP + 3..], &mut right[RAMP + 3..]);
    for (i, &x) in dry.iter().enumerate() {
        let blend = match i {
            0 => 0.,
            1..=RAMP => (i - 1) as f32 / RAMP as f32,
            _ => 1. - i.saturating_sub(RAMP + 3).min(RAMP) as f32 / RAMP as f32,
        };
        assert!((left[i] - (x + 0.5 * x * blend)).abs() <= f32::EPSILON);
        assert!((right[i] - (x + 0.25 * x * blend)).abs() <= f32::EPSILON);
    }
    for i in [1, RAMP + 3, 2 * RAMP + 3] {
        assert!((left[i] - left[i - 1]).abs() <= 1.5 / 16.);
    }
    assert_eq!(left[1].to_bits(), dry[1].to_bits());
    assert_eq!(left[2 * RAMP + 3].to_bits(), dry[2 * RAMP + 3].to_bits());
}

/// Switching on again during the off ramp continues from the current blend, with the
/// convolver's history intact: no drop of the wet signal (a click).
#[test]
fn switching_on_during_the_off_ramp_continues_from_the_current_blend() {
    let mut kernel = vec![[0.; 2]; LATENCY + 1];
    kernel[LATENCY] = [0.5, 0.25];
    let mut room = Room::new(RATE, &kernel).unwrap();
    room.initialize(true, 0.);
    let half = RAMP / 2;
    let len = 2 * RAMP;
    let mut left = vec![1.; len];
    let mut right = vec![1.; len];
    room.process(&mut left[..10], &mut right[..10]);
    room.set(false, 0.);
    room.process(&mut left[10..10 + half], &mut right[10..10 + half]);
    room.set(true, 0.);
    room.process(&mut left[10 + half..], &mut right[10 + half..]);
    for i in 1..len {
        assert!(
            (left[i] - left[i - 1]).abs() <= 1.5 / RAMP as f32,
            "step {} at sample {i}",
            left[i] - left[i - 1]
        );
    }
    assert_eq!(left[len - 1], 1.5);
}

#[test]
fn last_nonzero_input_and_reset_control_tail_activity() {
    const LENGTH: usize = 200;
    let mut kernel = [[0.; 2]; LATENCY + LENGTH];
    kernel[LATENCY + LENGTH - 1] = [0.5, 0.25];
    let mut room = Room::new(RATE, &kernel).unwrap();
    room.initialize(true, 0.);
    room.process(&mut [0., 1., 0.], &mut [0., 1., 0.]);
    room.process(&mut [0.; LENGTH - 2], &mut [0.; LENGTH - 2]);
    assert!(room.is_active());
    room.process(&mut [0.], &mut [0.]);
    assert!(!room.is_active());

    room.process(&mut [1.], &mut [1.]);
    assert!(room.is_active());
    room.reset();
    assert!(!room.is_active());
    let mut left = [0.; LENGTH];
    let mut right = [0.; LENGTH];
    room.process(&mut left, &mut right);
    assert_eq!(left, [0.; LENGTH]);
    assert_eq!(right, [0.; LENGTH]);
}

#[test]
fn level_uses_a_twenty_millisecond_one_pole() {
    let mut kernel = [[0.; 2]; LATENCY + 1];
    kernel[LATENCY] = [1.; 2];
    let mut room = Room::new(RATE, &kernel).unwrap();
    room.initialize(true, 0.);
    room.set(true, -12.);
    let (mut l, mut r) = ([1.; RAMP], [1.; RAMP]);
    room.process(&mut l, &mut r);
    let target = 10_f64.powf(-12. / 20.);
    let expected = 1. + target + (1. - target) * (-1_f64).exp();
    assert!((f64::from(l[RAMP - 1]) - expected).abs() < 3e-6);
}

#[test]
#[ignore = "release callback timing"]
fn room_cost() {
    use std::{
        hint::black_box,
        time::{Duration, Instant},
    };
    const BLOCK: usize = 128;
    const WARMUP: usize = 1024;
    const TIMED: usize = 2048;

    let mut room = Room::selected(RATE).unwrap();
    room.initialize(true, 0.);
    let input = std::array::from_fn::<_, BLOCK, _>(|i| (i as f32 * 0.13).sin());
    let mut sum = Duration::ZERO;
    let mut peak = Duration::ZERO;
    for block in 0..WARMUP + TIMED {
        let (mut l, mut r) = (input, input);
        let start = Instant::now();
        room.process(&mut l, &mut r);
        let elapsed = start.elapsed();
        black_box((l, r));
        if block >= WARMUP {
            sum += elapsed;
            peak = peak.max(elapsed);
        }
    }

    let mut reset_peak = Duration::ZERO;
    for _ in 0..64 {
        room.set(false, 0.);
        for _ in 0..RAMP.div_ceil(BLOCK) {
            let (mut l, mut r) = (input, input);
            room.process(&mut l, &mut r);
            black_box((l, r));
        }
        let (mut l, mut r) = (input, input);
        let start = Instant::now();
        room.set(true, 0.);
        room.process(&mut l, &mut r);
        reset_peak = reset_peak.max(start.elapsed());
        black_box((l, r));
    }
    use crate::{PianoEngine, dsp::SettingsRequests};
    use instruments_dsp::{Event, Processor};
    use std::sync::Arc;

    let mut engine = PianoEngine::new(crate::model::model().unwrap()).unwrap();
    engine
        .activate(RATE, Arc::new(SettingsRequests::default()))
        .unwrap();
    let (mut l, mut r) = ([0.; BLOCK], [0.; BLOCK]);
    let mut callback_peak = Duration::ZERO;
    for _ in 0..64 {
        engine.event(Event::NoteOn {
            key: 60,
            velocity: 0.8,
        });
        engine.set_room(false, 0.);
        for _ in 0..RAMP.div_ceil(BLOCK) {
            engine.render(&mut l, &mut r);
        }
        let start = Instant::now();
        engine.set_room(true, 0.);
        engine.render(&mut l, &mut r);
        callback_peak = callback_peak.max(start.elapsed());
        black_box((l, r));
    }
    println!(
        "Room @ 48 kHz / 128 frames: {:.1} ns/sample mean, {:.3} ms peak, {:.3} ms peak switch-on (room including reset), {:.3} ms peak switch-on (whole piano callback)",
        sum.as_secs_f64() * 1e9 / (TIMED * BLOCK) as f64,
        peak.as_secs_f64() * 1e3,
        reset_peak.as_secs_f64() * 1e3,
        callback_peak.as_secs_f64() * 1e3
    );
}
