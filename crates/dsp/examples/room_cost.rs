//! Run with cargo run --release -p instruments-dsp --example room_cost.

use instruments_dsp::mic::{Capsule, ImageSource, MicCoeffs, MicScene};
use instruments_dsp::room::{LateParams, LateResponse, RoomStage};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 128;
const CALLBACKS: usize = 300;

fn measure(
    label: &str,
    decays: [f64; 8],
    mic: &MicCoeffs,
) -> Result<(), Box<dyn std::error::Error>> {
    let params = LateParams {
        seed: 76,
        u_w: 0.4_f64.exp_m1().ln(),
        u_0: 0.035_f64.exp_m1().ln(),
        u_decay: decays.map(|t| (t - 0.05).exp_m1().ln()),
        v_level: [0.0; 7],
    };
    let late = LateResponse::compute(&params, RATE)?;
    let mut room = RoomStage::prepare(RATE, BLOCK, 0.1, late.len())?;
    room.set_response(mic, &late)?;
    let input: [f32; BLOCK] = std::array::from_fn(|i| (i as f32 * 0.13).sin());
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for _ in 0..late.len().div_ceil(BLOCK) {
        room.process(&input, &mut left, &mut right);
        black_box((&left, &right));
    }

    let (mut total, mut peak) = (Duration::ZERO, Duration::ZERO);
    for _ in 0..CALLBACKS {
        let start = Instant::now();
        room.process(black_box(&input), &mut left, &mut right);
        black_box((&left, &right));
        let elapsed = start.elapsed();
        total += elapsed;
        peak = peak.max(elapsed);
    }
    let per_sample = total.as_secs_f64() * 1e9 / (CALLBACKS * BLOCK) as f64;
    println!(
        "{label}: {} IR samples, {per_sample:.1} ns/sample, {:.3} ms peak (48 kHz, block 128, {CALLBACKS} callbacks)",
        late.len(),
        peak.as_secs_f64() * 1000.0
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let capsule = |x| Capsule {
        position: [x, -1.0, 1.2],
        azimuth: 0.071,
        elevation: 0.1,
        directivity: -0.3,
        colour: [[0.0; 3]; 4],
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
    let mic = MicCoeffs::compute(&scene, RATE)?;
    measure(
        "Long (max T60 1.50 s)",
        [1.5, 1.4, 1.3, 1.2, 1.1, 0.9, 0.8, 0.7],
        &mic,
    )?;
    measure(
        "Short (max T60 0.25 s)",
        [0.25, 0.24, 0.22, 0.20, 0.18, 0.16, 0.14, 0.12],
        &mic,
    )?;
    Ok(())
}
