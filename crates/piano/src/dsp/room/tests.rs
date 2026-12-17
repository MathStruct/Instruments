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
    use crate::{
        PianoEngine,
        dsp::{QualityLevel, QualityProfile, SettingsRequests},
    };
    use instruments_dsp::{Event, Processor};
    use std::{
        hint::black_box,
        sync::Arc,
        time::{Duration, Instant},
    };

    const BLOCK: usize = 128;
    const WARMUP: usize = 1024;
    const TIMED: usize = 2048;
    const PASSAGE_BLOCKS: usize = (10. * RATE) as usize / BLOCK;
    const PASSAGE_KEYS: usize = 40;

    fn ms(time: Duration) -> f64 {
        time.as_secs_f64() * 1e3
    }

    fn callback_stats(times: &mut [Duration]) -> (f64, f64) {
        times.sort_unstable();
        let rank = (times.len() * 999).div_ceil(1000);
        (ms(times[rank - 1]), ms(times[times.len() - 1]))
    }

    fn dense_passage(tail: Option<RoomTail>) -> (f64, f64, f32) {
        let mut engine = PianoEngine::new(crate::model::model().unwrap()).unwrap();
        let requests = Arc::new(SettingsRequests::default());
        requests.set_quality_level(QualityLevel::Medium as usize);
        engine.set_room_tail(tail.unwrap_or_default());
        engine.activate(RATE, requests).unwrap();
        assert_eq!(engine.effective_quality(), QualityProfile::MEDIUM);
        engine.initialize_room(tail.is_some(), 0.);

        engine.event(Event::Sustain(1.));
        for i in 0..PASSAGE_KEYS {
            let key =
                (36. + i as f64 * (84. - 36.) / (PASSAGE_KEYS - 1) as f64).round_ties_even() as u8;
            engine.event(Event::NoteOn { key, velocity: 0.8 });
        }
        let (mut l, mut r) = ([0.; BLOCK], [0.; BLOCK]);
        let mut times = Vec::with_capacity(PASSAGE_BLOCKS);
        let mut max_boost = 0_f32;
        for _ in 0..PASSAGE_BLOCKS {
            let start = Instant::now();
            engine.render(&mut l, &mut r);
            times.push(start.elapsed());
            max_boost = max_boost.max(engine.adaptive_boost_db());
            black_box((&l, &r));
        }
        let (p999, peak) = callback_stats(&mut times);
        (p999, peak, max_boost)
    }

    fn engine_switch_peak(tail: RoomTail) -> Duration {
        let mut engine = PianoEngine::new(crate::model::model().unwrap()).unwrap();
        engine.set_room_tail(tail);
        engine
            .activate(RATE, Arc::new(SettingsRequests::default()))
            .unwrap();
        let (mut l, mut r) = ([0.; BLOCK], [0.; BLOCK]);
        let mut peak = Duration::ZERO;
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
            peak = peak.max(start.elapsed());
            black_box((&l, &r));
        }
        peak
    }

    println!("Room @ 48 kHz / 128 frames, single-thread engine, 40 keys with sustain for 10 s");
    let (p999, peak, boost) = dense_passage(None);
    println!(
        "off: engine (Medium) p99.9 {p999:.3} ms, peak {peak:.3} ms, max adaptive boost {boost:.1} dB"
    );
    let input = std::array::from_fn::<_, BLOCK, _>(|i| (i as f32 * 0.13).sin());
    for tail in [
        RoomTail::Full,
        RoomTail::Cut60,
        RoomTail::Cut40,
        RoomTail::Ssm,
    ] {
        let mut room = Room::selected(RATE, tail).unwrap();
        room.initialize(true, 0.);
        let mut times = Vec::with_capacity(TIMED);
        for block in 0..WARMUP + TIMED {
            let (mut l, mut r) = (input, input);
            let start = Instant::now();
            room.process(&mut l, &mut r);
            let elapsed = start.elapsed();
            black_box((l, r));
            if block >= WARMUP {
                times.push(elapsed);
            }
        }
        let sum: Duration = times.iter().sum();
        let mean = sum.as_secs_f64() * 1e9 / (TIMED * BLOCK) as f64;
        let (room_p999, room_peak) = callback_stats(&mut times);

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

        let switch_peak = engine_switch_peak(tail);
        let (engine_p999, engine_peak, boost) = dense_passage(Some(tail));
        let length = if room.is_ssm() {
            format!("{} tail samples", room.ssm_len)
        } else {
            format!(
                "{} kernel frames ({} shifted)",
                room.kernel_len + LATENCY,
                room.kernel_len
            )
        };
        println!(
            "{}: {length}, room mean {mean:.1} ns/sample, p99.9 {room_p999:.3} ms, peak {room_peak:.3} ms, engine (Medium) p99.9 {engine_p999:.3} ms, peak {engine_peak:.3} ms, max adaptive boost {boost:.1} dB, peak switch-on (room incl. reset / engine) {:.3} / {:.3} ms",
            tail.as_str(),
            ms(reset_peak),
            ms(switch_peak),
        );
    }
}

#[test]
fn ssm_switch_and_turnaround_follow_the_wet_blend() {
    use assert_no_alloc::assert_no_alloc;

    let _guard = instruments_dsp::DenormalGuard::new();
    let mut room = Room::selected(RATE, RoomTail::Ssm).unwrap();
    let mut reference = room.clone();
    reference.initialize(true, 0.);
    room.set(true, 0.);
    let half = RAMP / 2;
    for (count, start, end) in [
        (RAMP, 0., 1.),
        (half, 1., 0.5),
        (RAMP, 0.5, 1.),
        (RAMP, 1., 0.),
        (64, 0., 0.),
    ] {
        room.set(end >= start && end > 0., 0.);
        let mut left = vec![1.; count];
        let mut right = left.clone();
        let mut full_left = left.clone();
        let mut full_right = right.clone();
        assert_no_alloc(|| room.process(&mut left, &mut right));
        assert_no_alloc(|| reference.process(&mut full_left, &mut full_right));
        for (i, ((l, r), (full_l, full_r))) in left
            .into_iter()
            .zip(right)
            .zip(full_left.into_iter().zip(full_right))
            .enumerate()
        {
            let blend = start + (end - start) * i as f32 / count as f32;
            assert!((l - (1. + blend * (full_l - 1.))).abs() < 3e-7);
            assert!((r - (1. + blend * (full_r - 1.))).abs() < 3e-7);
            if start == 0. && end == 0. {
                assert_eq!([l.to_bits(), r.to_bits()], [1_f32.to_bits(); 2]);
            }
        }
    }
    assert!(!room.is_active());
    assert_no_alloc(|| room.reset());
}

#[test]
fn ssm_tail_extends_for_loud_output_and_then_resets() {
    use assert_no_alloc::assert_no_alloc;

    let _guard = instruments_dsp::DenormalGuard::new();
    let mut room = Room::selected(RATE, RoomTail::Ssm).unwrap();
    room.initialize(true, 0.);
    assert_no_alloc(|| room.process(&mut [1e15], &mut [1e15]));
    let tail = room.ssm_len;
    let mut left = vec![0.; tail - 1];
    let mut right = left.clone();
    assert_no_alloc(|| room.process(&mut left, &mut right));
    assert!(room.is_active());
    assert_no_alloc(|| room.process(&mut [0.; 128], &mut [0.; 128]));
    assert!(room.is_active());
    for _ in 0..10_000 {
        assert_no_alloc(|| room.process(&mut [0.; 128], &mut [0.; 128]));
        if !room.is_active() {
            break;
        }
    }
    assert!(!room.is_active());
    let mut left = [0.; 128];
    let mut right = left;
    assert_no_alloc(|| room.process(&mut left, &mut right));
    assert_eq!(left, [0.; 128]);
    assert_eq!(right, [0.; 128]);
}

#[test]
fn ssm_energy_floor_does_not_reset_on_single_sample_zero_crossing() {
    use assert_no_alloc::assert_no_alloc;

    let _guard = instruments_dsp::DenormalGuard::new();
    let mut single = Room::selected(RATE, RoomTail::Ssm).unwrap();
    single.initialize(true, 0.);
    // Wet peak around ~1e-5 at tail expiry (~10x floor): 1-sample blocks hit zero crossings <= 1e-6.
    assert_no_alloc(|| single.process(&mut [100.], &mut [100.]));
    let tail = single.ssm_len;
    let mut left = vec![0.; tail - 1];
    let mut right = left.clone();
    assert_no_alloc(|| single.process(&mut left, &mut right));
    let mut block = single.clone();

    let mut bl = [0.; 4096];
    let mut br = [0.; 4096];
    assert_no_alloc(|| block.process(&mut bl, &mut br));
    assert!(block.is_active());
    assert!(bl.iter().chain(&br).any(|x| x.abs() > 5e-6));

    let mut saw_zero_crossing = false;
    for i in 0..4096 {
        let (mut l, mut r) = ([0.], [0.]);
        assert_no_alloc(|| single.process(&mut l, &mut r));
        if l[0].abs() <= 1e-6 && r[0].abs() <= 1e-6 {
            saw_zero_crossing = true;
        }
        assert!(single.is_active(), "prematurely reset at sample {i}");
        assert_eq!(l[0].to_bits(), bl[i].to_bits());
        assert_eq!(r[0].to_bits(), br[i].to_bits());
    }
    assert!(saw_zero_crossing, "expected at least one quiet sample");
}

/// Reference: each engine convolves its own share of the input, and the shares add up.
#[test]
fn changing_the_engine_moves_the_input_and_lets_the_old_tail_ring() {
    use assert_no_alloc::assert_no_alloc;

    let _guard = instruments_dsp::DenormalGuard::new();
    const FRAMES: usize = 12_000;
    let input: Vec<f32> = (0..FRAMES)
        .map(|i| {
            if i < 9000 {
                (i as f32 * 0.05).sin()
            } else {
                0.
            }
        })
        .collect();
    // To the SSM room at 2000, back at 2480 (halfway up the ramp), to it again at 6000.
    let changes = [(2000, true), (2480, false), (6000, true)];
    let share = |i: usize| -> f32 {
        let up = |from: usize| (i.saturating_sub(from) as f32 / RAMP as f32).min(1.);
        match i {
            0..2000 => 0.,
            2000..2480 => up(2000),
            2480..6000 => 0.5 * (1. - up(2480)),
            _ => up(6000),
        }
    };
    let start = Room::selected(RATE, RoomTail::Cut40).unwrap();
    let expected = {
        let mut sum = vec![[0.; 2]; FRAMES];
        for ssm in [false, true] {
            let mut room = start.clone();
            room.set_engine(ssm);
            room.initialize(true, 0.);
            let part: Vec<f32> = (0..FRAMES)
                .map(|i| input[i] * if ssm { share(i) } else { 1. - share(i) })
                .collect();
            let (mut l, mut r) = (part.clone(), part.clone());
            room.process(&mut l, &mut r);
            for (i, sum) in sum.iter_mut().enumerate() {
                sum[0] += l[i] - part[i];
                sum[1] += r[i] - part[i];
            }
        }
        sum
    };
    for block in [1, 40, 80] {
        let mut room = start.clone();
        room.initialize(true, 0.);
        let (mut l, mut r) = (input.clone(), input.clone());
        for at in (0..FRAMES).step_by(block) {
            if let Some(&(_, ssm)) = changes.iter().find(|(change, _)| *change == at) {
                room.set_engine(ssm);
            }
            let range = at..(at + block).min(FRAMES);
            assert_no_alloc(|| room.process(&mut l[range.clone()], &mut r[range]));
        }
        for i in 0..FRAMES {
            for (actual, expected) in [(l[i], expected[i][0]), (r[i], expected[i][1])] {
                let error = (actual - input[i] - expected).abs();
                assert!(error < 2e-5, "block {block}, sample {i}: {error}");
            }
        }
        // Both tails are counted until each has rung out.
        assert!(room.tail > 0 && room.ssm_tail > 0);
        let (mut l, mut r) = (vec![0.; 2000], vec![0.; 2000]);
        let mut frames = 0;
        while room.is_active() {
            l.fill(0.);
            r.fill(0.);
            assert_no_alloc(|| room.process(&mut l, &mut r));
            frames += 2000;
            assert!(frames < 1_000_000);
        }
        assert!(frames >= room.ssm_len - 3000);
        l.fill(0.);
        r.fill(0.);
        room.process(&mut l, &mut r);
        assert!(l.iter().chain(r.iter()).all(|&x| x == 0.));
    }
}

#[test]
fn engine_chosen_during_bypass_starts_clean() {
    let mut room = Room::selected(RATE, RoomTail::Cut40).unwrap();
    room.set_engine(true);
    let (mut l, mut r) = ([0.5; 64], [0.5; 64]);
    room.process(&mut l, &mut r);
    assert_eq!(l, [0.5; 64]);
    room.set(true, 0.);
    let mut reference = Room::selected(RATE, RoomTail::Ssm).unwrap();
    reference.set(true, 0.);
    let [mut a, mut b] = [[0.5; 4000]; 2];
    let [mut c, mut d] = [a, b];
    room.process(&mut a, &mut b);
    reference.process(&mut c, &mut d);
    assert_eq!(a, c);
    assert_eq!(b, d);
    assert_eq!(room.tail, 0);
}

/// A reset, or a host that sleeps while nothing rings, must not leave the switch half done:
/// the next note belongs to the chosen engine alone.
#[test]
fn reset_and_silence_complete_the_engine_change() {
    let start = {
        let mut room = Room::selected(RATE, RoomTail::Cut40).unwrap();
        room.initialize(true, 0.);
        room
    };
    let mut reset = start.clone();
    reset.process(&mut [0.5; 64], &mut [0.5; 64]);
    reset.set_engine(true);
    reset.process(&mut [0.5; 64], &mut [0.5; 64]);
    reset.reset();
    let mut silent = start;
    silent.set_engine(true);
    silent.process(&mut [0.; 64], &mut [0.; 64]);
    assert!(!silent.is_active());

    for mut room in [reset, silent] {
        let mut reference = Room::selected(RATE, RoomTail::Ssm).unwrap();
        reference.initialize(true, 0.);
        let [mut a, mut b] = [[0.5; 4000]; 2];
        let [mut c, mut d] = [a, b];
        room.process(&mut a, &mut b);
        reference.process(&mut c, &mut d);
        assert_eq!(a, c);
        assert_eq!(b, d);
    }
}
