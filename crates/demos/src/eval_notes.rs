use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use instruments_demos::{SAMPLE_RATE, midi::Timed, render, wav};
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::QualityLevel;
use instruments_piano::dsp::variant::resolve_tool_variant;

const REQUIRED: [&str; 4] = ["id", "key", "velocity", "duration_s"];
const OPTIONAL: [&str; 3] = ["release_s", "soft", "sustain"];

struct Note<'a> {
    id: &'a str,
    key: u8,
    velocity: f64,
    duration: f64,
    samples: usize,
    release: Option<f64>,
    soft: f32,
    sustain: f32,
}

fn parse_spec(csv: &str, rate: u32) -> Result<Vec<Note<'_>>, String> {
    let mut lines = csv
        .lines()
        .enumerate()
        .filter(|(_, s)| !s.trim().is_empty());
    let (_, header) = lines.next().ok_or("missing CSV header")?;
    let columns: Vec<_> = header.split(',').map(str::trim).collect();
    let mut seen = HashSet::new();
    for &column in &columns {
        if !REQUIRED.contains(&column) && !OPTIONAL.contains(&column) {
            return Err(format!("unknown column {column:?}"));
        }
        if !seen.insert(column) {
            return Err(format!("duplicate column {column:?}"));
        }
    }
    for column in REQUIRED {
        if !seen.contains(column) {
            return Err(format!("missing column {column:?}"));
        }
    }
    seen.clear();
    lines
        .map(|(line, row)| {
            let err = |field: &str| format!("line {}: invalid {field}", line + 1);
            let fields: Vec<_> = row.split(',').map(str::trim).collect();
            if fields.len() != columns.len() {
                return Err(err("column count"));
            }
            let field = |name| {
                columns
                    .iter()
                    .position(|&s| s == name)
                    .map_or("", |i| fields[i])
            };
            let number = |name| {
                field(name)
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| err(name))
            };
            let optional = |name| {
                if field(name).is_empty() {
                    Ok(None)
                } else {
                    number(name).map(Some)
                }
            };
            let pedal = |name| {
                let v = optional(name)?.unwrap_or(0.0);
                if (0.0..=1.0).contains(&v) {
                    Ok(v as f32)
                } else {
                    Err(err(name))
                }
            };
            let id = field("id");
            if id.is_empty()
                || id.starts_with('.')
                || id.contains("..")
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-. ".contains(&c))
            {
                return Err(err("id"));
            }
            if !seen.insert(id) {
                return Err(err("duplicate id"));
            }
            let key = field("key")
                .parse::<u8>()
                .ok()
                .filter(|k| (21..=108).contains(k))
                .ok_or_else(|| err("key"))?;
            let velocity = number("velocity")?;
            if velocity <= 0.0 || velocity > 127.0 {
                return Err(err("velocity"));
            }
            let duration = number("duration_s")?;
            let samples = (duration * f64::from(rate)).round();
            if duration <= 0.0 || samples < 1.0 || samples > f64::from((u32::MAX - 36) / 8) {
                return Err(err("duration_s"));
            }
            let release = optional("release_s")?;
            if release.is_some_and(|s| s < 0.0) {
                return Err(err("release_s"));
            }
            Ok(Note {
                id,
                key,
                velocity,
                duration,
                samples: samples as usize,
                release,
                soft: pedal("soft")?,
                sustain: pedal("sustain")?,
            })
        })
        .collect()
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [spec, out, options @ ..] = args else {
        return Err("eval-notes needs SPEC.csv and OUT_DIR".into());
    };
    let mut rate = SAMPLE_RATE;
    let mut model = None;
    let mut variant = "fitted";
    let mut quality = QualityLevel::Ultra;
    let mut options = options.iter();
    while let Some(flag) = options.next() {
        let value = options
            .next()
            .ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--variant" => variant = value,
            "--quality" => quality = super::parse_quality(value)?,
            "--model" => model = Some(Path::new(value)),
            "--rate" => {
                rate = value
                    .parse()
                    .ok()
                    .filter(|r| (8000..=192000).contains(r))
                    .ok_or("rate must be an integer in 8000..=192000")?
            }
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    let variant = resolve_tool_variant(variant)?;
    let csv = fs::read_to_string(spec).map_err(|e| format!("{spec}: {e}"))?;
    let notes = parse_spec(&csv, rate).map_err(|e| format!("{spec}: {e}"))?;
    let model = super::load_model(model)?;
    let mut engine =
        PianoEngine::with_variant(&model, &variant).map_err(|e| format!("engine: {e}"))?;
    engine.prepare_with_settings(f64::from(rate), super::quality_settings(quality));
    let out = Path::new(out);
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let write = |name: &str, bytes: &[u8]| {
        let path = out.join(name);
        fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut manifest = String::from("id,key,velocity,duration_s,rate,samples,peak_dbfs,rms_dbfs\n");
    for Note {
        id,
        key,
        velocity,
        duration,
        samples,
        release,
        soft,
        sustain,
    } in notes
    {
        engine.reset();
        let mut events = vec![
            Timed {
                sample: 0,
                event: Event::Sustain(sustain),
            },
            Timed {
                sample: 0,
                event: Event::Soft(soft),
            },
            Timed {
                sample: 0,
                event: Event::NoteOn {
                    key,
                    velocity: (velocity / 127.0) as f32,
                },
            },
        ];
        if let Some(t) = release.filter(|&t| t < duration) {
            events.push(Timed {
                sample: (t * f64::from(rate)).round() as u64,
                event: Event::NoteOff { key },
            });
        }
        let latency = engine.latency_samples();
        let mut left = vec![0.0; samples + latency];
        let mut right = vec![0.0; samples + latency];
        render::render_into(&mut engine, &events, &mut left, &mut right);
        let left = &left[latency..latency + samples];
        let right = &right[latency..latency + samples];
        let peak = f64::from(render::peak(left, right));
        let power = left
            .iter()
            .chain(right)
            .map(|&x| f64::from(x).powi(2))
            .sum::<f64>()
            / (2 * samples.max(1)) as f64;
        let (peak_db, rms_db) = (20.0 * peak.log10(), 10.0 * power.log10());
        write(&format!("{id}.wav"), &wav::wav32f(rate, left, right))?;
        writeln!(
            manifest,
            "{id},{key},{velocity},{duration},{rate},{samples},{peak_db},{rms_db}"
        )
        .unwrap();
    }
    write("manifest.csv", manifest.as_bytes())
}
