//! T-055 part A step 2: the whole engine (the committed model through `PianoEngine`) on one
//! core, 48 kHz, block 64 — T-011's dense pedalled passage (40 keys over C2..C6, sustain pedal
//! down) and the 10-note chord attack of `chord_attack.rs`. Unlike T-011 §4, which measured the
//! bare string banks of `modal-bench`, this includes hammer contact, dampers, pedal, activity
//! tracking and per-key overhead, and it reports the **slowest block**, not only the mean.
//!
//! `cargo run -p instruments-piano --release --example pi_passage -- [OPTIONS]`.
//! Select the shipped physical model with `--physical` or a model directory with `--model DIR`.
//! `--variant TEXT` defaults to `fitted` and selects physical ablations such as `board-ff`.
//! `--check-budget` checks the desktop limits at default Ultra on the committed models.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::variant::resolve_tool_variant;
use instruments_piano::model_file::{ModelData, PianoModelV8};

const MEASURED_MODEL: &str = "salamander-c5/2026-12-16";
const PHYSICAL_MODEL: &str = "salamander-c5-physical/2026-12-10";
const UNCOUPLED_MODEL: &str = "salamander-c5-physical-uncoupled/2026-12-13";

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
fn key_spans(model: &PianoModelV8) -> Vec<(usize, usize)> {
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

/// Real resonators (padding excluded) of the keys still sounding, per the engine's own key
/// states.
fn active_resonators(e: &PianoEngine, spans: &[(usize, usize)]) -> usize {
    e.key_states()
        .enumerate()
        .filter(|(_, s)| s.sounding)
        .map(|(k, _)| spans[k].0)
        .sum()
}

/// The dense pedalled passage: RTF, ns per resonator-sample, the slowest block.
fn passage(e: &mut PianoEngine, spans: &[(usize, usize)]) -> (f64, f64, f64) {
    let mut warm_block0 = 0.0f64;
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
    for run in 0..3 {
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
            if run > 0 && b == 0 {
                warm_block0 = warm_block0.max(dt);
            }
            total += dt;
            if dt > worst.0 {
                worst = (dt, b);
            }
            res_samples += active_resonators(e, spans) as f64 * BLOCK as f64;
        }
        let audio = blocks as f64 * budget;
        best_rtf = best_rtf.min(total / audio);
        ns_res = ns_res.min(1e9 * total / res_samples);
        end_res = active_resonators(e, spans);
        worst_per_run.push(worst);
    }
    println!(
        "  RTF (best of 3): {best_rtf:.3} · ns per resonator-sample (real, best of 3): {ns_res:.2}"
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
    (best_rtf, ns_res, 1e6 * warm_block0)
}

/// The 10-note chord attack, as `chord_attack.rs` measures it (median over runs), plus the
/// slowest single block inside a contact window and ns per resonator-sample.
fn chord(e: &mut PianoEngine, spans: &[(usize, usize)]) -> f64 {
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
    1e6 * a
}

const USAGE: &str = "usage: pi_passage [--physical | --model DIR] [--variant TEXT] [--threads N] [--sweep] | pi_passage --check-budget";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pi_passage: {error}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() == Some("--check-budget") {
        if std::env::args().len() != 2 {
            return Err("--check-budget uses fixed models and thread counts".into());
        }
        return check_budget();
    }
    let mut threads = 1;
    let mut physical = false;
    let mut sweep = false;
    let mut model_dir = None;
    let mut variant = "fitted".to_owned();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--physical" => physical = true,
            "--sweep" => sweep = true,
            "--model" => {
                model_dir = Some(PathBuf::from(
                    args.next().ok_or("--model needs a directory")?,
                ))
            }
            "--variant" => variant = args.next().ok_or("--variant needs a value")?,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--threads" => {
                threads = args
                    .next()
                    .ok_or("--threads requires a count")?
                    .parse()
                    .map_err(|_| "invalid thread count")?
            }
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    if physical && model_dir.is_some() {
        return Err("select either --physical or --model".into());
    }
    let variant = resolve_tool_variant(&variant)?;
    let dir = model_dir.unwrap_or_else(|| {
        committed_model(if physical {
            PHYSICAL_MODEL
        } else {
            MEASURED_MODEL
        })
    });
    let model = PianoModelV8::load(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let spans = model_spans(&model);
    let mut rows = Vec::new();
    for &count in if sweep {
        &[1, 2, 4][..]
    } else {
        std::slice::from_ref(&threads)
    } {
        let mut engine = PianoEngine::with_variant(&model, &variant).map_err(|e| e.to_string())?;
        engine.prepare(RATE, BLOCK);
        engine.set_threads(count).expect("workers");
        let (rtf, ns, block) = passage(&mut engine, &spans);
        let attack = chord(&mut engine, &spans);
        rows.push((engine.threads(), rtf, ns, block, attack));
    }
    if sweep {
        println!("\nthreads     RTF    ns/res-sample   warm block 0 (µs)   chord attack (µs)");
        for (threads, rtf, ns, block, attack) in rows {
            println!("{threads:7} {rtf:7.3} {ns:16.3} {block:19.1} {attack:19.1}");
        }
    }
    Ok(())
}

fn committed_model(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano")
        .join(name)
}

fn model_spans(model: &PianoModelV8) -> Vec<(usize, usize)> {
    if matches!(model.data(), ModelData::Physical(_)) {
        instruments_piano::dsp::PhysicalModelData::new(model)
            .unwrap()
            .keys
            .iter()
            .map(|key| {
                let n = key.modes.iter().filter(|m| m.freq_hz < RATE / 2.).count();
                (n, n.div_ceil(PAD) * PAD)
            })
            .collect()
    } else {
        key_spans(model)
    }
}

fn check_budget() -> Result<(), String> {
    const WARM_LIMIT_MS: f64 = 1.333;
    let mut passed = true;
    for (name, model, cases) in [
        ("measured-modal", MEASURED_MODEL, &[(1, 0.25, true)][..]),
        (
            "physical",
            PHYSICAL_MODEL,
            &[(1, 0.50, false), (4, 0.35, true)][..],
        ),
        ("uncoupled", UNCOUPLED_MODEL, &[(1, 0.25, true)][..]),
    ] {
        let dir = committed_model(model);
        let model = PianoModelV8::load(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let spans = model_spans(&model);
        let mut engine =
            PianoEngine::with_variant(&model, &Default::default()).map_err(|e| e.to_string())?;
        engine.prepare(RATE, BLOCK);
        for &(threads, rtf_limit, check_warm) in cases {
            engine
                .set_threads(threads)
                .map_err(|e| format!("workers: {e}"))?;
            if engine.threads() != threads {
                return Err(format!(
                    "{name}: requested {threads} threads, got {}",
                    engine.threads()
                ));
            }
            let (rtf, _, warm_us) = passage(&mut engine, &spans);
            let warm_ms = warm_us / 1e3;
            print!(
                "{name}, {threads} thread(s): RTF {rtf:.4} (limit {rtf_limit:.2}), warm block 0 {warm_ms:.4} ms"
            );
            if check_warm {
                print!(" (limit {WARM_LIMIT_MS:.3} ms)");
            }
            let within_budget = rtf <= rtf_limit && (!check_warm || warm_ms <= WARM_LIMIT_MS);
            println!(" — {}", if within_budget { "PASS" } else { "FAIL" });
            passed &= within_budget;
        }
    }
    if passed {
        Ok(())
    } else {
        Err("desktop live CPU budget exceeded".into())
    }
}
