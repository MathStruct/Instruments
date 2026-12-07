//! T-055 part A step 2: the whole engine (the committed model through `PianoEngine`) on one
//! core, 48 kHz, block 64 — T-011's dense pedalled passage (40 keys over C2..C6, sustain pedal
//! down) and the 10-note chord attack of `chord_attack.rs`. Unlike T-011 §4, which measured the
//! bare string banks of `modal-bench`, this includes hammer contact, dampers, pedal, activity
//! tracking and per-key overhead, and it reports the **slowest block**, not only the mean.
//!
//! `cargo run -p instruments-dsp --release --example pi_passage`

use std::path::PathBuf;
use std::time::Instant;

use instruments_dsp::{Event, PianoEngine, Processor};
use instruments_model_format::piano::PianoModelV5;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
/// Audio seconds of the dense passage.
const SECONDS: f64 = 10.0;
/// The dense pedalled passage of T-011 / Piano 14: 40 keys spread over C2..C6 (MIDI 36..84),
/// struck together, sustain pedal down, as `modal_bench::piano::played_keys(40)` spreads them.
const PASSAGE_KEYS: usize = 40;
/// The chord of `chord_attack.rs`.
const CHORD: [u8; 10] = [36, 48, 52, 55, 60, 64, 67, 72, 76, 84];
const RUNS: usize = 1_000;
/// 5 ms at 48 kHz, in whole blocks (the hammer-contact window; as `chord_attack.rs`).
const WINDOW: usize = 256;
/// 50 ms of decay between the attack window and the steady window (as `chord_attack.rs`).
const DECAY: usize = 2_304;
/// A key's bank span is padded to a multiple of this (see `piano::resonator::PAD`).
const PAD: usize = 16;

fn render(e: &mut PianoEngine, n: usize, l: &mut [f32; BLOCK], r: &mut [f32; BLOCK]) {
    for _ in 0..n / BLOCK {
        e.render(l, r);
    }
}

fn med(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Per key (engine index, MIDI − 21): `(real modes, padded span length)`, mirroring
/// `piano::coeffs::CoeffSet::build`: the modes below fs/2, the span rounded up to `PAD`.
fn key_spans(model: &PianoModelV5) -> Vec<(usize, usize)> {
    let man = model.manifest();
    let (strings, pols) = (man.max_strings, man.polarisations);
    (0..man.keys.count as usize)
        .map(|k| {
            let mut modes: usize = 0;
            for s in 0..strings {
                let np = usize::from(model.n_partials().at(&[k, s]));
                for q in 0..pols {
                    for n in 0..np {
                        if f64::from(model.freq_hz().at(&[k, s, q, n])) < RATE / 2.0 {
                            modes += 1;
                        }
                    }
                }
            }
            (modes, modes.div_ceil(PAD) * PAD)
        })
        .collect()
}

/// Real (padding excluded) or padded resonators of the keys still sounding, per the engine's
/// own key states.
fn active_resonators(e: &PianoEngine, spans: &[(usize, usize)], padded: bool) -> usize {
    e.key_states()
        .enumerate()
        .filter(|(_, s)| s.sounding)
        .map(|(k, _)| if padded { spans[k].1 } else { spans[k].0 })
        .sum()
}

/// The dense pedalled passage: RTF on one core, ns per resonator-sample, the slowest block.
fn passage(e: &mut PianoEngine, spans: &[(usize, usize)]) {
    let keys: Vec<u8> = (0..PASSAGE_KEYS)
        .map(|i| {
            (36.0 + i as f64 * (84.0 - 36.0) / (PASSAGE_KEYS - 1) as f64).round_ties_even() as u8
        })
        .collect();
    let struck: usize = keys.iter().map(|&k| spans[(k - 21) as usize].0).sum();
    let struck_padded: usize = keys.iter().map(|&k| spans[(k - 21) as usize].1).sum();
    let blocks = (SECONDS * RATE / BLOCK as f64) as usize;
    let budget = BLOCK as f64 / RATE;
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut worst_per_run = Vec::new(); // (time, block index) per run; run 1 is cold
    let mut best_rtf = f64::MAX;
    let mut ns_res = f64::MAX;
    let mut end_res = 0;
    println!(
        "\nDense pedalled passage: {PASSAGE_KEYS} keys over C2..C6 struck together, pedal down, {SECONDS:.0} s of audio, {blocks} blocks"
    );
    println!(
        "  resonators struck: {struck} real, {struck_padded} with padding; engine bank: {} modes",
        e.modes()
    );
    for _ in 0..3 {
        let mut worst = (0.0f64, 0usize);
        e.reset();
        e.event(Event::Sustain(1.0));
        for &key in &keys {
            e.event(Event::NoteOn { key, velocity: 0.8 });
        }
        let mut total = 0.0f64;
        let mut res_samples = 0.0f64;
        for b in 0..blocks {
            let t = Instant::now();
            e.render(&mut l, &mut r);
            let dt = t.elapsed().as_secs_f64();
            total += dt;
            if dt > worst.0 {
                worst = (dt, b);
            }
            res_samples += active_resonators(e, spans, false) as f64 * BLOCK as f64;
        }
        let audio = blocks as f64 * budget;
        best_rtf = best_rtf.min(total / audio);
        ns_res = ns_res.min(1e9 * total / res_samples);
        end_res = active_resonators(e, spans, false);
        worst_per_run.push(worst);
    }
    println!(
        "  RTF on one core (best of 3): {best_rtf:.3} · ns per resonator-sample (real, best of 3): {ns_res:.2}"
    );
    println!("  resonators still sounding after {SECONDS:.0} s: {end_res} real");
    for (run, (t, b)) in worst_per_run.iter().enumerate() {
        println!(
            "  slowest block, run {}{}: {:.1} µs ({:.1} % of the {:.3} ms budget), block {} of {}",
            run + 1,
            if run == 0 { " (cold)" } else { "" },
            1e6 * t,
            100.0 * t / budget,
            1e3 * budget,
            b,
            blocks
        );
    }
}

/// The 10-note chord attack, as `chord_attack.rs` measures it (median over runs), plus the
/// slowest single block inside a contact window and ns per resonator-sample.
fn chord(e: &mut PianoEngine, spans: &[(usize, usize)]) {
    let res: usize = CHORD.iter().map(|&k| spans[(k - 21) as usize].0).sum();
    let res_padded: usize = CHORD.iter().map(|&k| spans[(k - 21) as usize].1).sum();
    let (win, block) = (WINDOW as f64 / RATE, BLOCK as f64 / RATE);
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let (mut attack, mut steady, mut attack_blocks) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..RUNS {
        e.reset();
        for key in CHORD {
            e.event(Event::NoteOn { key, velocity: 0.8 });
        }
        let mut window = 0.0f64;
        for _ in 0..WINDOW / BLOCK {
            let t = Instant::now();
            e.render(&mut l, &mut r);
            let dt = t.elapsed().as_secs_f64();
            attack_blocks.push(dt);
            window += dt;
        }
        attack.push(window);
        // 50 ms on, every key is out of contact (contacts are at most 5 ms)
        render(e, DECAY - WINDOW, &mut l, &mut r);
        let t = Instant::now();
        render(e, WINDOW, &mut l, &mut r);
        steady.push(t.elapsed().as_secs_f64());
    }
    let (a, s) = (med(&mut attack), med(&mut steady));
    let worst = attack_blocks.iter().copied().fold(0.0f64, f64::max);
    // the maximum of thousands of blocks catches one OS preemption; the 99.9th percentile does not
    attack_blocks.sort_by(f64::total_cmp);
    let p999 = attack_blocks[attack_blocks.len() * 999 / 1000];
    println!(
        "\n10-note chord, {res} real resonators ({res_padded} with padding), {WINDOW} samples at {RATE} Hz (median of {RUNS}):"
    );
    println!(
        "  first 5 ms (in contact): {:7.1} µs ({:.2} % of real time), {:.2} ns per resonator-sample",
        1e6 * a,
        100.0 * a / win,
        1e9 * a / (res as f64 * WINDOW as f64)
    );
    println!(
        "  5 ms after contact:      {:7.1} µs ({:.2} % of real time), {:.2} ns per resonator-sample",
        1e6 * s,
        100.0 * s / win,
        1e9 * s / (res as f64 * WINDOW as f64)
    );
    println!("  ratio: {:.2}", a / s);
    println!(
        "  blocks inside a contact window: 99.9th percentile {:.1} µs ({:.1} % of the {:.3} ms budget), slowest {:.1} µs ({:.1} %)",
        1e6 * p999,
        100.0 * p999 / block,
        1e3 * block,
        1e6 * worst,
        100.0 * worst / block
    );
}

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5/2026-12-07-r2");
    let model = PianoModelV5::load(&dir).expect("model");
    let spans = key_spans(&model);
    let mut e = PianoEngine::new(&model).expect("engine");
    e.prepare(RATE, BLOCK);
    passage(&mut e, &spans);
    chord(&mut e, &spans);
}
