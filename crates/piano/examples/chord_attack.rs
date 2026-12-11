//! T-042's chord benchmark: the cost of a 10-note chord's first 5 ms (keys in hammer contact run
//! the attack kernel) against 5 ms of the same chord after the contact (today's kernel only).
//!
//! `cargo run -p instruments-dsp --release --example chord_attack`

use std::path::PathBuf;
use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::model_file::PianoModelV8;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
/// 5 ms at 48 kHz, in whole blocks.
const WINDOW: usize = 256;
const CHORD: [u8; 10] = [36, 48, 52, 55, 60, 64, 67, 72, 76, 84];
const RUNS: usize = 2_000;

fn render(e: &mut PianoEngine, n: usize, l: &mut [f32; BLOCK], r: &mut [f32; BLOCK]) {
    for _ in 0..n / BLOCK {
        e.render(l, r);
    }
}

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5/2026-12-09");
    let model = PianoModelV8::load(&dir).expect("model");
    let mut e = PianoEngine::new(&model).expect("engine");
    e.prepare(RATE, BLOCK);
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    let (mut attack, mut steady) = (Vec::with_capacity(RUNS), Vec::with_capacity(RUNS));
    for _ in 0..RUNS {
        e.reset();
        for key in CHORD {
            e.event(Event::NoteOn { key, velocity: 0.8 });
        }
        let t = Instant::now();
        render(&mut e, WINDOW, &mut l, &mut r);
        attack.push(t.elapsed().as_secs_f64());
        // 50 ms on, every key is out of contact (contacts are at most 5 ms)
        render(&mut e, 2_304, &mut l, &mut r);
        let t = Instant::now();
        render(&mut e, WINDOW, &mut l, &mut r);
        steady.push(t.elapsed().as_secs_f64());
    }
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (a, s) = (med(&mut attack), med(&mut steady));
    let budget = WINDOW as f64 / RATE;
    println!(
        "10-note chord, {} modes in the engine, {WINDOW} samples at {RATE} Hz (median of {RUNS}):",
        e.modes()
    );
    println!(
        "  first 5 ms (in contact): {:7.1} µs  ({:.2} % of real time)",
        1e6 * a,
        100.0 * a / budget
    );
    println!(
        "  5 ms after contact:      {:7.1} µs  ({:.2} % of real time)",
        1e6 * s,
        100.0 * s / budget
    );
    println!("  ratio: {:.2}", a / s);
}
