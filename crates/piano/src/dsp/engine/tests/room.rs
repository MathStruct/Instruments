use super::*;
use crate::dsp::room::Room;
use instruments_dsp::{
    mic::LATENCY,
    room::{RoomSetup, SELECTED_SETUP},
};

fn render(engine: &mut PianoEngine, frames: usize, block: usize) -> [Vec<f32>; 2] {
    let (mut l, mut r) = (vec![0.; frames], vec![0.; frames]);
    for (l, r) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        assert_no_alloc(|| engine.render(l, r));
    }
    [l, r]
}

#[test]
fn room_off_is_bit_identical_after_the_ramp() {
    for block in [1, 37, 64, 512] {
        let mut dry = partial(C4);
        let mut wet = dry.clone();
        let mut kernel = [[0.; 2]; LATENCY + 1];
        kernel[LATENCY] = [1.; 2];
        wet.room = Some(Box::new(Room::new(RATE, &kernel).unwrap()));
        wet.initialize_room(true, 0.);
        dry.event(STRIKE);
        wet.event(STRIKE);
        render(&mut dry, 600, block);
        let sounding = render(&mut wet, 600, block);
        assert!(sounding[0].iter().any(|x| *x != 0.));
        wet.set_room(false, -24.);
        render(&mut dry, 882, block);
        render(&mut wet, 882, block);
        for db in [-24., -12., 0., 12.] {
            wet.set_room(false, db);
            let a = render(&mut dry, 512, block);
            let b = render(&mut wet, 512, block);
            for (a, b) in a.iter().flatten().zip(b.iter().flatten()) {
                assert_eq!(a.to_bits(), b.to_bits());
            }
            assert_eq!(dry.is_active(), wet.is_active());
        }
    }
}

#[test]
fn room_on_at_activation_matches_independent_f64_convolution() {
    const RATE: f64 = 48_000.;
    const FRAMES: usize = 4352;
    let mut dry = partial(C4);
    dry.prepare(RATE, 4096);
    dry.event(STRIKE);
    let dry = render(&mut dry, FRAMES, 128);
    let setup = RoomSetup::parse(SELECTED_SETUP).unwrap();
    let kernel = setup.octave_wet_kernel(RATE).unwrap();
    let mut reference = vec![[0.; 2]; FRAMES];
    for (i, (&l, &r)) in dry[0].iter().zip(&dry[1]).enumerate() {
        let mono = (f64::from(l) + f64::from(r)) / 2.;
        for (frame, tap) in reference[i..].iter_mut().zip(&kernel[LATENCY..]) {
            frame[0] += mono * tap[0];
            frame[1] += mono * tap[1];
        }
    }
    assert!(reference.iter().flatten().any(|x| x.abs() > 1e-4));
    let mut base = partial(C4);
    base.activate(RATE, Arc::new(SettingsRequests::default()))
        .unwrap();
    for block in [1, 37, 128, 4096] {
        for db in [0., -12.] {
            let mut wet = base.clone();
            wet.initialize_room(true, db);
            wet.event(STRIKE);
            let wet = render(&mut wet, FRAMES, block);
            let g = 10_f64.powf(f64::from(db) / 20.);
            for (channel, (wet, dry)) in wet.iter().zip(&dry).enumerate() {
                for ((&actual, &dry), frame) in wet.iter().zip(dry).zip(&reference) {
                    let expected = f64::from(dry) + g * frame[channel];
                    assert!((f64::from(actual) - expected).abs() <= 3e-7 + expected.abs() * 3e-7);
                }
            }
        }
    }
}

#[test]
fn piano_tail_keeps_engine_active_and_panic_and_reset_clear_it() {
    const LENGTH: usize = 300;
    for clear in [None, Some(Event::AllNotesOff), Some(STRIKE)] {
        let mut dry = partial(C4);
        let mut wet = dry.clone();
        let mut kernel = [[0.; 2]; LATENCY + LENGTH];
        kernel[LATENCY + LENGTH - 1] = [0.25; 2];
        wet.room = Some(Box::new(Room::new(RATE, &kernel).unwrap()));
        wet.initialize_room(true, 0.);
        for engine in [&mut dry, &mut wet] {
            engine.event(STRIKE);
            render(engine, 512, 64);
            engine.choke(60);
        }
        assert!(!dry.is_active());
        assert!(wet.is_active());
        match clear {
            None => {
                let tail = render(&mut wet, LENGTH - 1, 37);
                assert!(tail.iter().flatten().any(|x| *x != 0.));
                assert!(wet.is_active());
                render(&mut wet, 1, 1);
            }
            Some(Event::AllNotesOff) => wet.event(Event::AllNotesOff),
            Some(_) => wet.reset(),
        }
        assert!(!wet.is_active());
        assert!(
            render(&mut wet, LENGTH, 37)
                .iter()
                .flatten()
                .all(|x| *x == 0.)
        );
    }
}

#[test]
fn ssm_room_matches_independent_processor_and_clears_on_panic() {
    use instruments_dsp::{
        DenormalGuard,
        room::{SELECTED_SSM_SETUP, SsmRoom, SsmRoomSetup},
    };

    let _guard = DenormalGuard::new();
    const RATE: f64 = 48_000.;
    const FRAMES: usize = 4352;
    let mut dry = partial(C4);
    dry.prepare(RATE, 4096);
    dry.event(STRIKE);
    let dry = render(&mut dry, FRAMES, 128);
    let mono: Vec<_> = dry[0]
        .iter()
        .zip(&dry[1])
        .map(|(&l, &r)| ((f64::from(l) + f64::from(r)) * 0.5) as f32)
        .collect();
    let setup = SsmRoomSetup::parse(SELECTED_SSM_SETUP).unwrap();
    let mut reference = SsmRoom::new(&setup, RATE).unwrap();
    let [mut left, mut right] = [vec![0.; FRAMES], vec![0.; FRAMES]];
    reference.process_add(&mono, [&mut left, &mut right]);
    assert!(left.iter().any(|sample| sample.abs() > 1e-4));
    let mut base = partial(C4);
    base.set_room_tail(RoomTail::Ssm);
    base.activate(RATE, Arc::new(SettingsRequests::default()))
        .unwrap();
    assert_eq!(base.room_is_ssm(), Some(true));
    for block in [1, 37, 128, 4096] {
        for db in [0., -12.] {
            let mut wet = base.clone();
            wet.initialize_room(true, db);
            wet.event(STRIKE);
            let actual = render(&mut wet, FRAMES, block);
            let gain = instruments_dsp::db_to_gain(db);
            for (channel, reference) in [&left, &right].into_iter().enumerate() {
                for ((&actual, &dry), &reference) in
                    actual[channel].iter().zip(&dry[channel]).zip(reference)
                {
                    let expected = dry + gain * reference;
                    assert!((actual - expected).abs() <= 3e-7 + expected.abs() * 3e-7);
                }
            }
            wet.choke(60);
            assert!(wet.is_active());
            if db == 0. {
                wet.event(Event::AllNotesOff);
            } else {
                wet.reset();
            }
            assert!(!wet.is_active());
            assert!(
                render(&mut wet, 128, block)
                    .iter()
                    .flatten()
                    .all(|&x| x == 0.)
            );
        }
    }
}
