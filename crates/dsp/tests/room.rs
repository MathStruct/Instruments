#[cfg(debug_assertions)]
use assert_no_alloc::AllocDisabler;
use assert_no_alloc::assert_no_alloc;
use instruments_dsp::mic::{Capsule, ImageSource, MicCoeffs, MicError, MicScene};
use instruments_dsp::room::{LateParams, LateResponse, OctaveReflections, RoomError, RoomStage};
#[path = "support/room_setup.rs"]
mod room_setup;
use room_setup::{read, read_embedded_setup};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

fn capsule(position: [f64; 3]) -> Capsule {
    Capsule {
        position,
        azimuth: 0.0,
        elevation: 0.0,
        directivity: 0.0,
        colour: [[0.0; 3]; 4],
    }
}

fn neutral() -> MicScene {
    MicScene {
        source: [0.0; 3],
        capsules: [capsule([0.0, -1.0, 0.0]); 2],
        images: vec![],
        r0: None,
    }
}

fn golden_scene() -> MicScene {
    let mut scene = neutral();
    scene.capsules[1].position = [0.18, -1.1, 0.09];
    scene.images.push(ImageSource {
        position: [0.0, 0.0, -1.6],
        reflection: 0.25,
    });
    scene
}

fn params(t60: f64) -> LateParams {
    LateParams {
        seed: 76,
        u_w: 0.4_f64.exp_m1().ln(),
        u_0: 0.023_f64.exp_m1().ln(),
        u_decay: [(t60 - 0.05).exp_m1().ln(); 8],
        v_level: [0.12, -0.15, 0.09, 0.2, -0.25, 0.08, -0.09],
        u_f: None,
    }
}

fn process(stage: &mut RoomStage, input: &[f32], block: usize) -> [Vec<f32>; 2] {
    let (mut left, mut right) = (vec![0.0; input.len()], vec![0.0; input.len()]);
    for ((x, l), r) in input
        .chunks(block)
        .zip(left.chunks_mut(block))
        .zip(right.chunks_mut(block))
    {
        assert_no_alloc(|| stage.process(x, l, r));
    }
    [left, right]
}

#[test]
fn julia_golden_and_energy() {
    let mut tokens = include_str!("data/t076_room_golden.txt").split_whitespace();
    assert_eq!(tokens.next(), Some("t076-room-v1"));
    let p = LateParams {
        seed: read(&mut tokens),
        u_w: read(&mut tokens),
        u_0: read(&mut tokens),
        u_decay: std::array::from_fn(|_| read(&mut tokens)),
        v_level: std::array::from_fn(|_| read(&mut tokens)),
        u_f: None,
    };
    let mut worst = 0.0_f32;
    for rate in [44_100., 48_000., 96_000.] {
        assert_eq!(read::<f64>(&mut tokens), rate);
        let len: usize = read(&mut tokens);
        let rows: usize = read(&mut tokens);
        let expected: Vec<(usize, f32, f32)> = (0..rows)
            .map(|_| (read(&mut tokens), read(&mut tokens), read(&mut tokens)))
            .collect();
        let response = LateResponse::compute(&p, rate).unwrap();
        assert_eq!(response.len(), len);
        let energy: f64 = response
            .samples()
            .iter()
            .map(|[l, r]| (l * l + r * r) / 2.0)
            .sum();
        assert!((energy - p.u_w.exp().ln_1p().powi(2)).abs() < 1e-9);
        let mic = MicCoeffs::compute(&golden_scene(), rate).unwrap();
        let mut input = vec![0.0; len + 11];
        input[0] = 1.0;
        for block in [1, 64, 1000] {
            let mut stage = RoomStage::prepare(rate, block, 0.1, len).unwrap();
            assert_no_alloc(|| stage.set_response(&mic, &response).unwrap());
            assert_eq!(stage.latency(), 24);
            assert_eq!(stage.tail_samples(), len - 1);
            let [l, r] = process(&mut stage, &input, block);
            for &(i, want_l, want_r) in &expected {
                let error = (l[i] - want_l).abs().max((r[i] - want_r).abs());
                worst = worst.max(error);
                assert!(
                    error <= 1e-5,
                    "{rate} Hz, block {block}, sample {i}: {error}"
                );
            }
            assert!(l[len..].iter().chain(&r[len..]).all(|&x| x == 0.0));
        }
    }
    assert!(tokens.next().is_none());
    println!("Maximum room golden error {worst:.3e}");
}

#[test]
fn bypass_reset_and_finite_tail() {
    let rate = 48_000.0;
    let mic = MicCoeffs::compute(&neutral(), rate).unwrap();
    let mut p = params(0.06);
    p.u_w = f64::NEG_INFINITY;
    let bypass = LateResponse::compute(&p, rate).unwrap();
    let mut stage = RoomStage::prepare(rate, 64, 0.0, 0).unwrap();
    stage.set_response(&mic, &bypass).unwrap();
    assert_eq!(stage.tail_samples(), 24);
    let mut input: Vec<f32> = (0..173).map(|i| (i as f32 * 0.1).cos()).collect();
    input.extend([0.0; 48]);
    let mut expected = vec![0.0; 24];
    expected.extend_from_slice(&input[..input.len() - 24]);
    assert_eq!(
        process(&mut stage, &input, 64),
        [expected.clone(), expected]
    );

    let response = LateResponse::compute(&params(0.055), rate).unwrap();
    let mut stage = RoomStage::prepare(rate, 64, 0.0, response.len()).unwrap();
    stage.set_response(&mic, &response).unwrap();
    let tail = stage.tail_samples();
    let mut input = vec![1.0; 137];
    input.resize(137 + tail + 65, 0.0);
    let [l, r] = process(&mut stage, &input, 64);
    assert!(l[137..137 + tail].iter().any(|&v| v != 0.0));
    assert!(
        l[137 + tail..]
            .iter()
            .chain(&r[137 + tail..])
            .all(|&x| x == 0.0)
    );
    process(&mut stage, &[1.0; 64], 64);
    assert_no_alloc(|| stage.reset());
    let [l, r] = process(&mut stage, &vec![0.0; tail + 1], 64);
    assert!(l.iter().chain(&r).all(|&x| x == 0.0));
}

#[test]
fn rejected_updates_preserve_response_and_history() {
    let rate = 48_000.0;
    let mic = MicCoeffs::compute(&neutral(), rate).unwrap();
    let wrong_mic = MicCoeffs::compute(&neutral(), 44_100.).unwrap();
    let far_mic = MicCoeffs::compute(&golden_scene(), rate).unwrap();
    let p = params(0.06);
    let good = LateResponse::compute(&p, rate).unwrap();
    let wrong_rate = LateResponse::compute(&p, 44_100.).unwrap();
    let too_long = LateResponse::compute(&params(0.08), rate).unwrap();
    let mut stage = RoomStage::prepare(rate, 64, 0.0, good.len()).unwrap();
    let mut control = RoomStage::prepare(rate, 64, 0.0, good.len()).unwrap();
    stage.set_response(&mic, &good).unwrap();
    control.set_response(&mic, &good).unwrap();
    process(&mut stage, &[1.0; 63], 64);
    process(&mut control, &[1.0; 63], 64);
    assert_no_alloc(|| {
        assert_eq!(
            stage.set_response(&mic, &wrong_rate),
            Err(RoomError::RateMismatch)
        );
        assert_eq!(
            stage.set_response(&mic, &too_long),
            Err(RoomError::LateResponseTooLong)
        );
        assert_eq!(
            stage.set_response(&wrong_mic, &good),
            Err(RoomError::Mic(MicError::RateMismatch))
        );
        assert_eq!(
            stage.set_response(&far_mic, &good),
            Err(RoomError::Mic(MicError::DelayOutOfRange))
        );
    });
    assert_eq!(stage.tail_samples(), control.tail_samples());
    let zeros = vec![0.0; good.len() + 8];
    assert_eq!(
        process(&mut stage, &zeros, 64),
        process(&mut control, &zeros, 64)
    );
}

#[test]
fn coloured_microphone_preserves_decay_and_reaches_exact_silence() {
    let rate = 48_000.0;
    let mut scene = neutral();
    scene.capsules[0].colour[1] = [-1.0, 0.6, 0.4];
    let mic = MicCoeffs::compute(&scene, rate).unwrap();
    let mut p = params(0.06);
    p.u_w = f64::NEG_INFINITY;
    let bypass = LateResponse::compute(&p, rate).unwrap();
    let mut room = RoomStage::prepare(rate, 128, 0.0, 0).unwrap();
    room.set_response(&mic, &bypass).unwrap();
    let tail = room.tail_samples();
    assert!(tail > 24);
    let mut input = vec![0.0; tail + 65];
    input[0] = 1.0;
    let [l, r] = process(&mut room, &input, 128);

    let mut reference = instruments_dsp::mic::MicStage::prepare(rate, 128, 0.0).unwrap();
    reference.set_coeffs(&mic).unwrap();
    let mut ref_l = [0.0; 128];
    let mut ref_r = [0.0; 128];
    reference.process(&input[..128], &mut ref_l, &mut ref_r);
    assert_eq!(&l[..128], &ref_l);
    assert_eq!(&r[..128], &ref_r);
    assert!(l[25..128].iter().any(|&v| v != 0.0));
    assert!(
        l[tail + 1..]
            .iter()
            .chain(&r[tail + 1..])
            .all(|&x| x == 0.0)
    );
}

#[test]
fn negative_infinite_raw_parameters_select_their_bounds() {
    // softplus(-inf) = 0 and tanh(-inf) = -1: onset 0, decay floor 0.05 s, level -12 dB.
    let mut bounded = params(0.25);
    bounded.u_0 = f64::NEG_INFINITY;
    bounded.u_decay[0] = f64::NEG_INFINITY;
    bounded.v_level[0] = f64::NEG_INFINITY;
    let response = LateResponse::compute(&bounded, 48000.0).expect("bound values are valid");
    let energy: f64 = response
        .samples()
        .iter()
        .map(|[l, r]| (l * l + r * r) / 2.0)
        .sum();
    let wet = bounded.u_w.max(0.0) + (-bounded.u_w.abs()).exp().ln_1p();
    assert!((energy - wet * wet).abs() < 1e-9);
    for bad in [f64::NAN, f64::INFINITY] {
        let mut invalid = params(0.25);
        invalid.u_decay[3] = bad;
        assert!(LateResponse::compute(&invalid, 48000.0).is_err());
    }
}

#[test]
fn octave_reflections_and_fitted_fade_match_julia() {
    let mut lines = include_str!("data/t076_room_extensions_golden.txt").lines();
    assert_eq!(lines.next(), Some("t076-room-extensions-v1 3"));
    let mut worst = 0.0_f64;
    for rate in [44_100., 48_000., 96_000.] {
        let setup = read_embedded_setup(&mut lines);
        assert_eq!(setup.rate, rate);
        let images = setup.octave_images.unwrap();
        assert_eq!(images.len(), 62);
        assert!(setup.late.u_f.is_some());
        let early = OctaveReflections::compute(&setup.scene, &images, rate).unwrap();
        let late = LateResponse::compute(&setup.late, rate).unwrap();
        let mut sizes = lines.next().unwrap().split_whitespace();
        assert_eq!(early.samples().len(), read::<usize>(&mut sizes));
        assert_eq!(late.len(), read::<usize>(&mut sizes));
        let n = early.samples().len().max(late.len());
        let rows: usize = read(&mut sizes);
        let expected: Vec<(usize, [f64; 2], [f64; 2])> = lines
            .by_ref()
            .take(rows)
            .map(|line| {
                let mut tokens = line.split_whitespace();
                (
                    read(&mut tokens),
                    [read(&mut tokens), read(&mut tokens)],
                    [read(&mut tokens), read(&mut tokens)],
                )
            })
            .collect();
        assert_eq!(expected.len(), rows);
        for &(i, _, want) in &expected {
            let actual = early.samples().get(i).copied().unwrap_or([0.0; 2]);
            for c in 0..2 {
                let error = (actual[c] - want[c]).abs();
                worst = worst.max(error);
                assert!(
                    error <= 1e-5,
                    "reflection at {rate} Hz, sample {i}: {error}"
                );
            }
        }
        let mut input = vec![0.0; n + 4];
        input[0] = 1.0;
        for block in [1, 64, 1000] {
            let mut stage = RoomStage::prepare(rate, block, 0.1, n).unwrap();
            assert_no_alloc(|| stage.set_octave_response(&early, &late).unwrap());
            assert_eq!(stage.latency(), 24);
            assert_eq!(stage.tail_samples(), n - 1);
            let actual = process(&mut stage, &input, block);
            for &(i, want, _) in &expected {
                for c in 0..2 {
                    let error = (f64::from(actual[c][i]) - want[c]).abs();
                    worst = worst.max(error);
                    assert!(
                        error <= 1e-5,
                        "extension at {rate} Hz, block {block}, sample {i}: {error}"
                    );
                }
            }
            assert!(actual.iter().flat_map(|x| &x[n..]).all(|&x| x == 0.0));
        }

        let mut small = RoomStage::prepare(rate, 64, 0.1, n - 1).unwrap();
        assert_no_alloc(|| {
            assert_eq!(
                small.set_octave_response(&early, &late),
                Err(RoomError::LateResponseTooLong)
            )
        });
        let mut wrong_rate = RoomStage::prepare(rate + 1., 64, 0.1, n).unwrap();
        assert_no_alloc(|| {
            assert_eq!(
                wrong_rate.set_octave_response(&early, &late),
                Err(RoomError::RateMismatch)
            )
        });
    }
    assert!(lines.next().is_none());
    println!("Maximum extension golden error {worst:.3e}");
}

#[test]
fn wet_gain_is_referenced_to_one_metre() {
    let params = params(0.25);
    for rate in [44_100., 48_000., 96_000.] {
        let baseline = LateResponse::compute(&params, rate).unwrap();
        let metre = LateResponse::compute_at_distance(&params, rate, 1.).unwrap();
        let doubled = LateResponse::compute_at_distance(&params, rate, 2.).unwrap();
        assert_eq!(metre.samples(), baseline.samples());
        assert_eq!(doubled.len(), baseline.len());
        for (scaled, single) in doubled.samples().iter().zip(baseline.samples()) {
            assert_eq!(*scaled, single.map(|sample| sample * 2.));
        }
        let r0 = 4.12;
        let far = LateResponse::compute_at_distance(&params, rate, r0).unwrap();
        let energy = far
            .samples()
            .iter()
            .map(|[l, r]| (l * l + r * r) / 2.)
            .sum::<f64>();
        let w = params.u_w.exp().ln_1p();
        assert!((energy - (w * r0).powi(2)).abs() <= 1e-9);
    }
    for invalid in [0., 0.049, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            LateResponse::compute_at_distance(&params, 48_000., invalid),
            Err(RoomError::InvalidParameter)
        ));
    }
    assert!(LateResponse::compute_at_distance(&params, 48_000., 0.05).is_ok());
}

#[test]
fn ssm_room_never_allocates_during_process_or_reset() {
    use instruments_dsp::{
        DenormalGuard,
        room::{SELECTED_SSM_SETUP, SsmRoom, SsmRoomSetup},
    };

    let _guard = DenormalGuard::new();
    let setup = SsmRoomSetup::parse(SELECTED_SSM_SETUP).unwrap();
    let mut room = SsmRoom::new(&setup, 48_000.).unwrap();
    let mut input = [0.0_f32; 128];
    input[0] = 1.0;
    let mut left = [0.0_f32; 128];
    let mut right = [0.0_f32; 128];
    assert_no_alloc(|| {
        for block in 0..16 {
            let src = if block == 0 {
                &input[..]
            } else {
                &[0.0; 128][..]
            };
            room.process_add(src, [&mut left, &mut right]);
        }
        room.reset();
        room.process_add(&[0.0; 128], [&mut left, &mut right]);
    });
    assert!(left.iter().chain(&right).any(|x| x.abs() > 1e-4));
}
