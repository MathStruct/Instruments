//! T-107 comparative benchmark runner across all discovered piano models.
//!
//! Scans `models/piano` (or `--models-dir DIR`) using the exact same `ModelCatalog`
//! discovery as the plugin and standalone app, measures load time, disk footprint,
//! capabilities, latency, and single-core/multi-core 48 kHz 64-frame dense-passage
//! CPU cost (the T-011 / `pi_passage` 40-key pedalled passage), and prints a Markdown
//! comparison table (or updates the generated block in `docs/evaluation/modelling-toolbox.md`).
//!
//! Usage:
//! `cargo xtask toolbox-bench [--models-dir DIR] [--threads N] [--seconds S] [--update-doc FILE]`

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_instrument::{Engine, Instrument, ModelCatalog, ModelEntry, ModelSource};
use instruments_piano::Piano;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
const PASSAGE_KEYS: usize = 40;
const START_MARKER: &str = "<!-- toolbox-bench:start -->";
const END_MARKER: &str = "<!-- toolbox-bench:end -->";

struct Args {
    models_dir: PathBuf,
    threads: usize,
    seconds: f64,
    update_doc: Option<PathBuf>,
}

struct Row {
    entry: ModelEntry,
    is_embedded_default: bool,
    load_ms: f64,
    rtf: f64,
    mean_us: f64,
    worst_ms: f64,
    peak_partials: u32,
    live_latency: u32,
}

fn parse_args() -> Result<Args, String> {
    let mut models_dir = PathBuf::from("models/piano");
    let mut threads = 1usize;
    let mut seconds = 3.0f64;
    let mut update_doc = None;
    let mut it = env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--models-dir" => {
                models_dir = PathBuf::from(it.next().ok_or("--models-dir requires a path")?);
            }
            "--threads" => {
                let v = it.next().ok_or("--threads requires a number")?;
                threads = v.parse().map_err(|_| format!("invalid --threads: {v}"))?;
                if threads == 0 {
                    return Err("--threads must be >= 1".into());
                }
            }
            "--seconds" => {
                let v = it.next().ok_or("--seconds requires a number")?;
                seconds = v.parse().map_err(|_| format!("invalid --seconds: {v}"))?;
                if !seconds.is_finite() || seconds <= 0.0 {
                    return Err("--seconds must be > 0".into());
                }
            }
            "--update-doc" => {
                update_doc = Some(PathBuf::from(
                    it.next().ok_or("--update-doc requires a path")?,
                ));
            }
            "-h" | "--help" => {
                return Err("usage: toolbox_bench [--models-dir DIR] [--threads N] [--seconds S] [--update-doc FILE]".into());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(Args {
        models_dir,
        threads,
        seconds,
        update_doc,
    })
}

fn bench_entry(
    piano: &Piano,
    entry: &ModelEntry,
    threads: usize,
    seconds: f64,
) -> Result<Row, String> {
    let load_start = Instant::now();
    let loaded = piano.load_model(entry)?;
    let mut engine = piano.engine_for_model(&loaded)?;
    Engine::activate(&mut engine, piano, RATE, BLOCK)?;
    Engine::initialize_params(&mut engine, piano);
    Engine::apply_params(&mut engine, piano);
    Engine::set_threads(&mut engine, threads)
        .map_err(|e| format!("set_threads({threads}): {e}"))?;
    let load_ms = load_start.elapsed().as_secs_f64() * 1_000.0;
    let live_latency = Engine::latency_samples(&engine);

    let keys: Vec<u8> = (0..PASSAGE_KEYS)
        .map(|i| {
            (36.0 + i as f64 * (84.0 - 36.0) / (PASSAGE_KEYS - 1) as f64).round_ties_even() as u8
        })
        .collect();
    let blocks = ((seconds * RATE) / BLOCK as f64).round().max(1.0) as usize;
    let budget_s = BLOCK as f64 / RATE;
    let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);

    let mut best_rtf = f64::MAX;
    let mut best_mean_us = f64::MAX;
    let mut warm_worst_s = 0.0f64;
    let mut peak_partials = 0u32;

    // Run 0 warms caches; runs 1..3 record warm RTF and slowest block.
    for run in 0..3 {
        engine.reset();
        engine.event(Event::Sustain(1.0));
        for &key in &keys {
            engine.event(Event::NoteOn { key, velocity: 0.8 });
        }
        let mut total_s = 0.0f64;
        let mut run_worst_s = 0.0f64;
        for _ in 0..blocks {
            let t0 = Instant::now();
            engine.begin_block();
            engine.render(&mut left, &mut right);
            engine.end_block();
            let dt = t0.elapsed().as_secs_f64();
            total_s += dt;
            if dt > run_worst_s {
                run_worst_s = dt;
            }
            peak_partials = peak_partials.max(engine.active_partials());
        }
        if run > 0 {
            let rtf = total_s / (blocks as f64 * budget_s);
            let mean_us = (total_s / blocks as f64) * 1_000_000.0;
            if rtf < best_rtf {
                best_rtf = rtf;
                best_mean_us = mean_us;
            }
            if run_worst_s > warm_worst_s {
                warm_worst_s = run_worst_s;
            }
        }
    }

    Ok(Row {
        entry: entry.clone(),
        is_embedded_default: entry.source == ModelSource::Embedded,
        load_ms,
        rtf: best_rtf,
        mean_us: best_mean_us,
        worst_ms: warm_worst_s * 1_000.0,
        peak_partials,
        live_latency,
    })
}

fn capabilities_summary(entry: &ModelEntry) -> String {
    let c = &entry.capabilities;
    let mut parts = Vec::new();
    if c.per_string_edits {
        parts.push("per-string");
    }
    if c.real_una_corda {
        parts.push("una corda");
    }
    if c.sympathetic_resonance {
        parts.push("symp");
    }
    if c.mechanical_noises {
        parts.push("noises");
    }
    if parts.is_empty() {
        "—".into()
    } else {
        parts.join(", ")
    }
}

fn format_table(rows: &[Row], threads: usize, seconds: f64) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Measured with `cargo xtask toolbox-bench --threads {threads} --seconds {seconds:.0}` (40-key dense pedalled passage, 48 kHz, 64-sample blocks, `1.333 ms` block budget, live `Ultra` tier, warm runs).\n"
    );
    out.push_str("| Model | Kind | Licence | Tensor (MiB) | Load (ms) | Live / Ref latency | Peak partials | CPU avg (µs / RTF) | Worst block (ms) | Capabilities |\n");
    out.push_str("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |\n");
    for row in rows {
        // The display name already ends in the version.
        let label = if row.is_embedded_default {
            format!("`{}` (shipped)", row.entry.display_name)
        } else {
            format!("`{}`", row.entry.display_name)
        };
        let mib = row.entry.size_bytes as f64 / (1024.0 * 1024.0);
        let lat = format!(
            "{} / {} smp",
            row.live_latency, row.entry.capabilities.offline_latency_samples
        );
        let _ = writeln!(
            out,
            "| {label} | `{}` | {} | {:.2} | {:.1} | {} | {} | {:.1} µs ({:.3}) | {:.2} | {} |",
            row.entry.kind_label,
            row.entry.license,
            mib,
            row.load_ms,
            lat,
            row.peak_partials,
            row.mean_us,
            row.rtf,
            row.worst_ms,
            capabilities_summary(&row.entry),
        );
    }
    out
}

fn update_doc_file(path: &PathBuf, table: &str) -> Result<(), String> {
    let doc = fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let start = doc
        .find(START_MARKER)
        .ok_or_else(|| format!("missing {START_MARKER} in {}", path.display()))?;
    let end = doc
        .find(END_MARKER)
        .ok_or_else(|| format!("missing {END_MARKER} in {}", path.display()))?;
    if end < start {
        return Err(format!("marker order invalid in {}", path.display()));
    }
    let mut updated = String::with_capacity(doc.len() + table.len());
    updated.push_str(&doc[..start + START_MARKER.len()]);
    updated.push('\n');
    updated.push_str(table.trim_end());
    updated.push('\n');
    updated.push_str(&doc[end..]);
    fs::write(path, updated).map_err(|e| format!("writing {}: {e}", path.display()))
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let piano = Piano::new()?;
    fs::read_dir(&args.models_dir).map_err(|e| {
        format!(
            "--models-dir {} is not a readable directory: {e}",
            args.models_dir.display()
        )
    })?;
    // Only the given folder: models the user installed must not reach the committed table.
    let catalog = ModelCatalog::scan_only_dirs::<Piano>(std::slice::from_ref(&args.models_dir));
    if !catalog.warnings.is_empty() {
        for w in &catalog.warnings {
            eprintln!("warning: {}: {}", w.path.display(), w.message);
        }
    }

    // Deduplicate embedded default against its matching on-disk directory so each model appears once.
    let embedded_ids: Vec<_> = catalog
        .entries
        .iter()
        .filter(|e| e.source == ModelSource::Embedded)
        .map(|e| e.id.clone())
        .collect();
    let entries: Vec<&ModelEntry> = catalog
        .entries
        .iter()
        .filter(|e| e.source == ModelSource::Embedded || !embedded_ids.contains(&e.id))
        .collect();

    if entries.is_empty() {
        return Err(format!(
            "no models discovered in {}",
            args.models_dir.display()
        ));
    }

    let mut rows = Vec::with_capacity(entries.len());
    for entry in entries {
        eprintln!(
            "benchmarking {} ({}, {})...",
            entry.display_name, entry.id.version, entry.kind_label
        );
        rows.push(bench_entry(&piano, entry, args.threads, args.seconds)?);
    }

    let table = format_table(&rows, args.threads, args.seconds);
    if let Some(doc_path) = &args.update_doc {
        update_doc_file(doc_path, &table)?;
        eprintln!("updated {}", doc_path.display());
    }
    print!("{table}");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}
