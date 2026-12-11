//! Run with cargo run --release -p instruments-dsp --example mic_cost.

use instruments_dsp::mic::{Capsule, ImageSource, MicCoeffs, MicScene, MicStage};
use std::{hint::black_box, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const RATE: f64 = 48_000.;
    const BLOCK: usize = 64;
    const REPEATS: usize = 40_000;

    let colour = [
        [-1.4, 0.2, 0.3],
        [-0.2, -0.3, 0.2],
        [0.6, 0.4, 0.5],
        [1.4, -0.2, 0.1],
    ];
    let capsule = |x| Capsule {
        position: [x, -1.0, 1.2],
        azimuth: 0.071,
        elevation: 0.1,
        directivity: -0.3,
        colour,
    };
    let scene = MicScene {
        source: [0.13, 0.06, 0.8],
        capsules: [capsule(-0.2), capsule(0.2)],
        images: vec![
            ImageSource {
                position: [0.13, 0.06, -0.8],
                reflection: -0.6,
            },
            ImageSource {
                position: [1.7, 0.06, 1.5],
                reflection: -1.0,
            },
        ],
        r0: None,
    };

    let coeffs = MicCoeffs::compute(&scene, RATE)?;
    let mut stage = MicStage::prepare(RATE, BLOCK, 0.02)?;
    stage.set_coeffs(&coeffs)?;
    let input: [f32; BLOCK] = std::array::from_fn(|i| (i as f32 * 0.13).sin());
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for _ in 0..1000 {
        stage.process(&input, &mut left, &mut right);
    }
    let start = Instant::now();
    for _ in 0..REPEATS {
        stage.process(black_box(&input), &mut left, &mut right);
        black_box((&left, &right));
    }
    let ns_per_sample = start.elapsed().as_secs_f64() * 1e9 / (REPEATS * BLOCK) as f64;
    println!("{ns_per_sample:.1} ns/sample (stereo, 2 reflections, 48 kHz, block 64)");
    Ok(())
}
