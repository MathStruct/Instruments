//! `render-demos`: renders the demo set (T-040). Usually run as `cargo xtask render-demos`.
//!
//! * `render-demos render [--out DIR] [--no-ogg]` — every piece of `instruments_demos::SET` from
//!   `demos/midi/` to `DIR/wav/<name>.wav` and, with `oggenc` (Ogg Vorbis q 6), to
//!   `DIR/ogg/<name>.ogg`; writes `DIR/listing.md` (the table the `listening` branch shows).
//!   `DIR` defaults to `target/demos`.
//! * `render-demos compose` — writes the pieces written in the repository to `demos/midi/`.
//! * `render-demos measure IN.mid OUT_DIR [--curve C] [--hardest H] [--model DIR]` — one MIDI
//!   file, whole, through the engine with the plugin's *Velocity curve* `C` (%) and *Hardest
//!   touch* `H` applied to every strike (T-066: MAESTRO performances against their
//!   recordings). Writes `OUT_DIR/render.wav` (peak at −1 dBFS; the gain is printed) and
//!   `OUT_DIR/events.csv`, the engine events as played (`sample,event,key,value`; a strike's
//!   value is the shaped velocity). Its output is CC BY-NC-SA 4.0 when the MIDI is MAESTRO's:
//!   keep it in `data/`.
//! * `render-demos eval-notes SPEC.csv OUT_DIR [--model DIR] [--rate 48000]` — isolated notes
//!   from a CSV batch, each from silence, with raw float stereo WAVs and a level manifest.
//! * Both `render` and `measure` accept `--model DIR` to play a model directory (for instance
//!   the format-v7 `physical` model) instead of the plugin's built-in `measured-modal` one.

mod eval_notes;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use instruments_demos::{
    CEILING_DBFS, GAIN_DB, SAMPLE_RATE, SET, compose, midi, render, render_score, wav,
};
use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_piano::PianoEngine;
use instruments_piano::model_file::PianoModelV8;
use instruments_piano::shape_velocity;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("render") => render_all(&args[1..]),
        Some("compose") => compose_all(),
        Some("eval-notes") => eval_notes::run(&args[1..]),
        Some("measure") => measure(&args[1..]),
        _ => Err(
            "usage: render-demos render [--out DIR] [--no-ogg] [--model DIR] \
                  | render-demos compose \
                  | render-demos measure IN.mid OUT_DIR [--curve C] [--hardest H] [--model DIR] \
                  | render-demos eval-notes SPEC.csv OUT_DIR [--model DIR] [--rate 48000]"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("render-demos: {e}");
            ExitCode::FAILURE
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives in crates/demos")
        .to_path_buf()
}

fn compose_all() -> Result<(), String> {
    let dir = root().join("demos/midi");
    for (name, piece) in compose::COMPOSED {
        let path = dir.join(format!("{name}.mid"));
        fs::write(&path, piece()).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(())
}

fn render_all(args: &[String]) -> Result<(), String> {
    let mut out = root().join("target/demos");
    let mut ogg = true;
    let mut model_dir = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => out = PathBuf::from(it.next().ok_or("--out needs a directory")?),
            "--no-ogg" => ogg = false,
            "--model" => {
                model_dir = Some(PathBuf::from(it.next().ok_or("--model needs a directory")?))
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let start = Instant::now();
    let model = load_model(model_dir.as_deref())?;
    let mut engine = PianoEngine::new(&model).map_err(|e| format!("engine: {e:?}"))?;
    engine.prepare(f64::from(SAMPLE_RATE), render::BLOCK);

    let rate = f64::from(SAMPLE_RATE);
    let mut renders = Vec::new();
    for piece in SET {
        let path = root().join(format!("demos/midi/{}.mid", piece.name));
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let score = midi::read(&bytes, rate).map_err(|e| format!("{}: {e}", path.display()))?;
        let (l, r) = render_score(&mut engine, &score, piece.cut_s);
        renders.push((piece, l, r));
    }
    let render_s = start.elapsed().as_secs_f64();

    // each piece's fixed gain, lowered for that piece only if it would clip
    let ceiling = db_to_gain(CEILING_DBFS);
    let gain_of = |piece: &instruments_demos::Piece, l: &[f32], r: &[f32]| {
        let fixed = db_to_gain(GAIN_DB + piece.boost_db);
        let peak = render::peak(l, r);
        if peak * fixed > ceiling {
            let g = ceiling / peak;
            eprintln!(
                "render-demos: {} would peak at {:.1} dBFS; lowered to {:.1} dB",
                piece.name,
                db(peak * fixed),
                db(g)
            );
            g
        } else {
            fixed
        }
    };

    let wav_dir = out.join("wav");
    let ogg_dir = out.join("ogg");
    fs::create_dir_all(&wav_dir).map_err(|e| e.to_string())?;
    let mut listing = String::new();
    writeln!(
        listing,
        "| Piece | File | Length | Gain | Peak | Licence |\n| --- | --- | --- | --- | --- | --- |"
    )
    .unwrap();
    for (piece, l, r) in &renders {
        let gain = gain_of(piece, l, r);
        let wav_path = wav_dir.join(format!("{}.wav", piece.name));
        fs::write(&wav_path, wav::wav24(SAMPLE_RATE, l, r, gain))
            .map_err(|e| format!("{}: {e}", wav_path.display()))?;
        let seconds = l.len() as f64 / rate;
        let peak_db = db(render::peak(l, r) * gain);
        println!(
            "{:<26} {:>5.1} s  peak {:>5.1} dBFS",
            piece.name, seconds, peak_db
        );
        writeln!(
            listing,
            "| {} | [{name}.ogg]({name}.ogg) | {}:{:02} | {:.1} dB | {:.1} dBFS | {} |",
            piece.title,
            seconds as u32 / 60,
            seconds as u32 % 60,
            db(gain),
            peak_db,
            piece.licence,
            name = piece.name
        )
        .unwrap();
    }
    writeln!(
        listing,
        "\n{} Hz, rendered in 64-sample blocks with `{}`.",
        SAMPLE_RATE,
        instruments_piano::model::attribution(&model)
    )
    .unwrap();
    fs::write(out.join("listing.md"), listing).map_err(|e| e.to_string())?;
    println!(
        "rendered {} pieces in {render_s:.1} s → {}",
        renders.len(),
        wav_dir.display()
    );

    if ogg {
        fs::create_dir_all(&ogg_dir).map_err(|e| e.to_string())?;
        for (piece, ..) in &renders {
            let src = wav_dir.join(format!("{}.wav", piece.name));
            let dst = ogg_dir.join(format!("{}.ogg", piece.name));
            let status = Command::new("oggenc")
                .args(["--quiet", "--quality", "6", "--title"])
                .arg(piece.title)
                .args(["--artist", "Instruments piano (demo render)", "--output"])
                .arg(&dst)
                .arg(&src)
                .status()
                .map_err(|e| format!("running oggenc (in the nix shell): {e}"))?;
            if !status.success() {
                return Err(format!("oggenc failed on {}", src.display()));
            }
        }
        println!("encoded → {}", ogg_dir.display());
    }
    Ok(())
}

/// The model to play: the plugin's built-in one, or the directory given with `--model`
/// (a format-v7 `measured-modal` or `physical` model).
fn load_model(dir: Option<&Path>) -> Result<PianoModelV8, String> {
    match dir {
        None => instruments_piano::model::model()
            .cloned()
            .map_err(|e| format!("model: {e:?}")),
        Some(dir) => PianoModelV8::load(dir).map_err(|e| format!("{}: {e}", dir.display())),
    }
}

fn measure(args: &[String]) -> Result<(), String> {
    let mut paths = Vec::new();
    let mut model_dir = None;
    let (mut curve, mut hardest) = (0.0f32, 127.0f32);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| -> Result<f32, String> {
            it.next()
                .and_then(|v| v.parse().ok())
                .ok_or(format!("{name} needs a number"))
        };
        match a.as_str() {
            "--curve" => curve = value("--curve")?,
            "--hardest" => hardest = value("--hardest")?,
            "--model" => {
                model_dir = Some(PathBuf::from(it.next().ok_or("--model needs a directory")?))
            }
            other => paths.push(PathBuf::from(other)),
        }
    }
    let [input, out] = paths.as_slice() else {
        return Err("measure needs IN.mid and OUT_DIR".into());
    };
    let rate = f64::from(SAMPLE_RATE);
    let bytes = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let mut score = midi::read(&bytes, rate).map_err(|e| format!("{}: {e}", input.display()))?;
    for timed in &mut score.events {
        if let Event::NoteOn { velocity, .. } = &mut timed.event {
            // as the plugin's audio thread does with a host's note-on
            *velocity = shape_velocity(velocity.max(f32::MIN_POSITIVE), curve, hardest)
                .max(f32::MIN_POSITIVE);
        }
    }
    let model = load_model(model_dir.as_deref())?;
    let mut engine = PianoEngine::new(&model).map_err(|e| format!("engine: {e:?}"))?;
    engine.prepare(rate, render::BLOCK);
    let (l, r) = render_score(&mut engine, &score, None);
    let gain = db_to_gain(CEILING_DBFS) / render::peak(&l, &r).max(1e-12);

    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let wav_path = out.join("render.wav");
    fs::write(&wav_path, wav::wav24(SAMPLE_RATE, &l, &r, gain))
        .map_err(|e| format!("{}: {e}", wav_path.display()))?;
    let (events, _) = midi::arrange(&score, None, rate);
    let mut csv = String::from("sample,event,key,value\n");
    for t in &events {
        let (name, key, value) = match t.event {
            Event::NoteOn { key, velocity } => ("on", i32::from(key), velocity),
            Event::NoteOff { key } => ("off", i32::from(key), 0.0),
            Event::Sustain(v) => ("sustain", -1, v),
            Event::Sostenuto(down) => ("sostenuto", -1, f32::from(u8::from(down))),
            Event::Soft(v) => ("soft", -1, v),
            Event::AllNotesOff => ("all_off", -1, 0.0),
            Event::Gain(g) => ("gain", -1, g),
        };
        writeln!(csv, "{},{name},{key},{value}", t.sample).unwrap();
    }
    fs::write(out.join("events.csv"), csv).map_err(|e| e.to_string())?;
    println!(
        "{}: {:.1} s, gain {:.1} dB (curve {curve} %, hardest {hardest}) → {}",
        input.display(),
        l.len() as f64 / rate,
        db(gain),
        out.display()
    );
    Ok(())
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}
