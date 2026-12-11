#[cfg(debug_assertions)]
use assert_no_alloc::AllocDisabler;
use assert_no_alloc::assert_no_alloc;
use instruments_dsp::mic::{
    Capsule, ImageSource, LATENCY, MicCoeffs, MicError, MicScene, MicStage,
};
use std::str::{FromStr, SplitWhitespace};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

fn read<T: FromStr>(tokens: &mut SplitWhitespace<'_>) -> T
where
    T::Err: std::fmt::Debug,
{
    tokens.next().unwrap().parse().unwrap()
}

fn read_point(tokens: &mut SplitWhitespace<'_>) -> [f64; 3] {
    std::array::from_fn(|_| read(tokens))
}

fn read_capsule(tokens: &mut SplitWhitespace<'_>) -> Capsule {
    Capsule {
        position: read_point(tokens),
        azimuth: read(tokens),
        elevation: read(tokens),
        directivity: read(tokens),
        colour: std::array::from_fn(|_| read_point(tokens)),
    }
}

fn neutral() -> MicScene {
    let c = Capsule {
        position: [0.0, -1.0, 0.0],
        azimuth: 0.0,
        elevation: 0.0,
        directivity: -0.75,
        colour: [[0.0; 3]; 4],
    };
    MicScene {
        source: [0.0; 3],
        capsules: [c; 2],
        images: vec![],
        r0: None,
    }
}

fn render(rate: f64, coeffs: &MicCoeffs, input: &[f32], block: usize) -> [Vec<f32>; 2] {
    let mut stage = MicStage::prepare(rate, block, 0.06).unwrap();
    stage.set_coeffs(coeffs).unwrap();
    let mut left = vec![0.0; input.len()];
    let mut right = vec![0.0; input.len()];
    for ((x, l), r) in input
        .chunks(block)
        .zip(left.chunks_mut(block))
        .zip(right.chunks_mut(block))
    {
        stage.process(x, l, r);
    }
    [left, right]
}

#[test]
fn julia_golden() {
    let mut tokens = include_str!("data/t077_mic_golden.txt").split_whitespace();
    assert_eq!(tokens.next(), Some("t077-mic-v1"));
    assert_eq!(read::<usize>(&mut tokens), 6);
    let mut worst = 0.0_f32;
    for (expected_rate, expected_name) in [44_100.0, 48_000.0, 96_000.0]
        .into_iter()
        .flat_map(|rate| [(rate, "neutral"), (rate, "coloured")])
    {
        let name = tokens.next().unwrap();
        let rate: f64 = read(&mut tokens);
        assert_eq!((rate, name), (expected_rate, expected_name));
        let r0 = match tokens.next().unwrap() {
            "auto" => None,
            number => Some(number.parse().unwrap()),
        };
        let images = read::<usize>(&mut tokens);
        let samples = read::<usize>(&mut tokens);
        let source = read_point(&mut tokens);
        let capsules = [read_capsule(&mut tokens), read_capsule(&mut tokens)];
        let scene = MicScene {
            source,
            capsules,
            images: (0..images)
                .map(|_| ImageSource {
                    position: read_point(&mut tokens),
                    reflection: read(&mut tokens),
                })
                .collect(),
            r0,
        };
        let expected: Vec<[f32; 2]> = (0..samples)
            .map(|_| [read(&mut tokens), read(&mut tokens)])
            .collect();
        let coeffs = MicCoeffs::compute(&scene, rate).unwrap();
        let mut input = vec![0.0; samples];
        input[0] = 1.0;
        for block in [1, 64, 1000] {
            let [left, right] = render(rate, &coeffs, &input, block);
            for (i, ((&l, r), &[expected_l, expected_r])) in
                left.iter().zip(right).zip(&expected).enumerate()
            {
                let error = (l - expected_l).abs().max((r - expected_r).abs());
                worst = worst.max(error);
                assert!(
                    error <= 1e-5,
                    "{name} at {rate} Hz, block {block}, sample {i}: {error}"
                );
            }
        }
    }
    assert!(tokens.next().is_none());
    println!("Maximum golden error {worst:.3e}");
}

#[test]
fn neutral_delay_and_reset() {
    for rate in [44_100., 48_000., 96_000.] {
        let coeffs = MicCoeffs::compute(&neutral(), rate).unwrap();
        let input: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.1).sin()).collect();
        let mut expected = vec![0.0; LATENCY];
        expected.extend_from_slice(&input[..input.len() - LATENCY]);
        for block in [1, 64, 1000] {
            assert_eq!(
                render(rate, &coeffs, &input, block),
                [expected.clone(), expected.clone()]
            );
        }

        let mut stage = MicStage::prepare(rate, 4, 0.0).unwrap();
        stage.set_coeffs(&coeffs).unwrap();
        let (mut l, mut r) = ([0.0; 4], [0.0; 4]);
        stage.process(&[1.0; 4], &mut l, &mut r);
        stage.reset();
        for _ in 0..16 {
            stage.process(&[0.0; 4], &mut l, &mut r);
            assert_eq!((l, r), ([0.0; 4], [0.0; 4]));
        }
    }
}

fn reflected_scene() -> MicScene {
    let mut scene = neutral();
    scene.source = [-0.13, 0.1, 0.15];
    scene.capsules[0].position[0] = -0.24;
    scene.capsules[1].position[0] = 0.24;
    scene.images.push(ImageSource {
        position: [-0.13, 0.1, -1.65],
        reflection: 0.3,
    });
    scene
}

#[test]
fn mirror_swaps_channels() {
    let rate = 48_000.0;
    let mut scene = reflected_scene();
    scene.capsules[0].azimuth = 0.3;
    scene.capsules[1].azimuth = -0.1;
    scene.capsules[1].colour[2] = [-0.7, 0.3, 0.5];
    let mut mirrored = scene.clone();
    mirrored.capsules.swap(0, 1);
    for capsule in &mut mirrored.capsules {
        capsule.position[0] *= -1.0;
        capsule.azimuth *= -1.0;
    }
    mirrored.source[0] *= -1.0;
    mirrored.images[0].position[0] *= -1.0;
    let input: Vec<f32> = (0..1500).map(|i| (i as f32 * 0.2).cos()).collect();
    let [l, r] = render(rate, &MicCoeffs::compute(&scene, rate).unwrap(), &input, 64);
    assert_eq!(
        render(
            rate,
            &MicCoeffs::compute(&mirrored, rate).unwrap(),
            &input,
            64
        ),
        [r, l]
    );
}

#[test]
fn realtime_and_rejected_updates() {
    let rate = 48_000.0;
    let mut stage = MicStage::prepare(rate, 64, 0.003).unwrap();
    let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
    let input = [1.0; 64];
    let neutral = MicCoeffs::compute(&neutral(), rate).unwrap();
    let mut scene = reflected_scene();
    let reflected = MicCoeffs::compute(&scene, rate).unwrap();
    let wrong_rate = MicCoeffs::compute(&scene, 44_100.0).unwrap();
    scene.images[0].position[2] = -35.0;
    let out_of_range = MicCoeffs::compute(&scene, rate).unwrap();
    assert_no_alloc(|| {
        stage.set_coeffs(&reflected).unwrap();
        stage.process(&input, &mut l, &mut r);
        stage.set_coeffs(&neutral).unwrap();
        stage.reset();
        assert_eq!(
            stage.set_coeffs(&out_of_range),
            Err(MicError::DelayOutOfRange)
        );
        assert_eq!(stage.set_coeffs(&wrong_rate), Err(MicError::RateMismatch));
        stage.process(&input, &mut l, &mut r);
    });
    assert_eq!(l[..LATENCY], [0.0; LATENCY]);
    assert!(l[LATENCY..].iter().all(|&x| x == 1.0));
    assert_eq!(l, r);
}

#[test]
fn rejects_invalid_geometry() {
    let mut scene = neutral();
    scene.r0 = Some(2.0);
    assert_eq!(
        MicCoeffs::compute(&scene, 48_000.0).unwrap_err(),
        MicError::NonCausalPath
    );
    scene.r0 = None;
    scene.capsules[0].colour[3][2] = f64::NAN;
    assert_eq!(
        MicCoeffs::compute(&scene, 48_000.0).unwrap_err(),
        MicError::InvalidParameter
    );
}
