//! Run with cargo run --release -p instruments-dsp --example room_cost.

use instruments_dsp::mic::{Capsule, ImageSource, MicCoeffs, MicScene};
use instruments_dsp::room::{LateParams, LateResponse, OctaveReflections, RoomStage};
#[path = "../tests/support/room_setup.rs"]
mod room_setup;
use room_setup::RoomSetup;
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
        u_f: None,
    };
    let late = LateResponse::compute(&params, RATE)?;
    let mut room = RoomStage::prepare(RATE, BLOCK, 0.1, late.len())?;
    room.set_response(mic, &late)?;
    measure_stage(label, room, late.len(), 0, live_range(late.samples()), RATE);
    Ok(())
}

fn live_range(samples: &[[f64; 2]]) -> usize {
    samples
        .iter()
        .position(|&s| s != [0.0; 2])
        .unwrap_or(samples.len())
}

fn measure_stage(
    label: &str,
    mut room: RoomStage,
    late_len: usize,
    reflection_len: usize,
    first_live: usize,
    rate: f64,
) {
    let len = late_len.max(reflection_len);
    let input: [f32; BLOCK] = std::array::from_fn(|i| (i as f32 * 0.13).sin());
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for _ in 0..len.div_ceil(BLOCK) {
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
        "{label}: {late_len} late frames, {reflection_len} reflection FIR frames, {} convolution taps, {per_sample:.1} ns/sample, {:.3} ms peak ({rate:.0} Hz, block {BLOCK}, {CALLBACKS} callbacks)",
        len - first_live,
        peak.as_secs_f64() * 1000.0
    );
}

fn measure_setup(file: &str) -> Result<(), Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(file)?;
    let mut tokens = text.split_whitespace();
    let setup = RoomSetup::read(&mut tokens);
    let r0 = tokens.next().map(str::parse).transpose()?.unwrap_or(1.0);
    let rate = setup.rate;
    let late = LateResponse::compute_at_distance(&setup.late, rate, r0)?;
    println!("Wet reference distance {r0:.6} m");
    let mut first_live = live_range(late.samples());
    let mut reflection_len = 0;
    let room = if let Some(images) = setup.octave_images {
        let early = OctaveReflections::compute(&setup.scene, &images, rate)?;
        reflection_len = early.samples().len();
        let len = late.len().max(reflection_len);
        first_live = if late.is_empty() { len } else { first_live };
        if reflection_len != 0 {
            first_live = first_live.min(live_range(early.samples()));
        }
        let mut stage = RoomStage::prepare(rate, BLOCK, 0.2, len)?;
        stage.set_octave_response(&early, &late)?;
        stage
    } else {
        let mic = MicCoeffs::compute(&setup.scene, rate)?;
        let mut stage = RoomStage::prepare(rate, BLOCK, 0.2, late.len())?;
        stage.set_response(&mic, &late)?;
        stage
    };
    measure_stage(file, room, late.len(), reflection_len, first_live, rate);
    if reflection_len != 0 {
        let direct = MicCoeffs::compute(&setup.scene, rate)?;
        let mut stage = RoomStage::prepare(rate, BLOCK, 0.2, late.len())?;
        stage.set_response(&direct, &late)?;
        measure_stage(
            "Same late IR and direct path",
            stage,
            late.len(),
            0,
            live_range(late.samples()),
            rate,
        );
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(file) = std::env::args().nth(1) {
        return measure_setup(&file);
    }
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
