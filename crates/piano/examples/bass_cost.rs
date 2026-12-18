//! T-109: what more partials on the low keys, and the top keys' fast partial 1, cost. Times the whole measured-modal engine on one
//! thread at every live quality level, with the adaptive controller left out (it only acts in
//! `end_block`, which is not called), so every model does the work its tables ask for.
//!
//! `cargo run -p instruments-piano --release --example bass_cost -- MODEL_DIR...`
//! (models: `training/scripts/t109_partials.jl export DIR`).

use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{QualityLevel, QualityProfile, QualitySettings, Settings};
use instruments_piano::model_file::PianoModelV8;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 128;
const SECONDS: f64 = 3.0;
const RUNS: usize = 3;

/// Every key A0..C2, pedal down: the most the changed keys can cost.
fn bass() -> Vec<u8> {
    (21..=36).collect()
}

/// Every key F#3..C8, pedal down: the keys T-109's fast partial 1 reaches.
fn upper() -> Vec<u8> {
    (54..=108).collect()
}

/// T-011's dense passage (40 keys over C2..C6) over five low keys, pedal down.
fn passage() -> Vec<u8> {
    let dense = (0..40).map(|i| (36.0 + f64::from(i) * 48.0 / 39.0).round_ties_even() as u8);
    [21, 24, 28, 31, 33].into_iter().chain(dense).collect()
}

fn run(dirs: &[String]) -> Result<(), String> {
    println!(
        "| model | level | keys | active resonators | mean (ms) | p99.9 (ms) | slowest (ms) |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    for dir in dirs {
        let model = PianoModelV8::load(Path::new(dir)).map_err(|e| format!("{dir}: {e}"))?;
        let name = Path::new(dir)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        for (label, level) in [
            ("Low", QualityLevel::Low),
            ("Medium", QualityLevel::Medium),
            ("High", QualityLevel::High),
            ("Ultra", QualityLevel::Ultra),
        ] {
            for (scene, keys) in [
                ("A0–C2", bass()),
                ("dense + 5 low", passage()),
                ("F#3–C8", upper()),
            ] {
                let mut e = PianoEngine::new(&model).map_err(|e| e.to_string())?;
                e.prepare(RATE, BLOCK);
                e.prepare_with_settings(
                    RATE,
                    Settings {
                        quality: QualitySettings {
                            level,
                            custom: QualityProfile::ULTRA,
                        },
                        ..Settings::default()
                    },
                );
                let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
                let mut times = Vec::new();
                let mut active = 0;
                for run in 0..=RUNS {
                    e.reset();
                    for b in 0..(SECONDS * RATE) as usize / BLOCK {
                        let t = Instant::now();
                        if b == 0 {
                            // the strikes belong to their block: their work grows with the tables
                            e.event(Event::Sustain(1.0));
                            for &key in &keys {
                                e.event(Event::NoteOn { key, velocity: 0.8 });
                            }
                        }
                        e.render(&mut l, &mut r);
                        if run > 0 {
                            times.push(1e3 * t.elapsed().as_secs_f64()); // run 0 warms up
                        }
                        if b == 20 {
                            active = e.active_resonators();
                        }
                    }
                }
                let mean = times.iter().sum::<f64>() / times.len() as f64;
                times.sort_by(f64::total_cmp);
                println!(
                    "| {name} | {label} | {scene} | {active} | {mean:.3} | {:.3} | {:.3} |",
                    times[times.len() * 999 / 1000],
                    times[times.len() - 1]
                );
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    if dirs.is_empty() {
        eprintln!("usage: bass_cost MODEL_DIR...");
        return ExitCode::FAILURE;
    }
    match run(&dirs) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bass_cost: {e}");
            ExitCode::FAILURE
        }
    }
}
