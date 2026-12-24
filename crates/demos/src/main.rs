//! `instruments-demos`: renders the demo set (T-040). Usually run as `cargo xtask render-demos`.
//!
//! * `instruments-demos render [--out DIR] [--no-ogg] [--model DIR] [--variant TEXT] [--quality LEVEL]` — every piece of `instruments_demos::SET` from
//!   `demos/midi/` to `DIR/wav/<name>.wav` and, with `oggenc` (Ogg Vorbis q 6), to
//!   `DIR/ogg/<name>.ogg`. Room versions go in the corresponding `room/` directories.
//!   Writes `DIR/listing.md` (the tables the `listening` branch shows).
//!   `DIR` defaults to `target/demos`.
//! * `instruments-demos compose` — writes the pieces written in the repository to `demos/midi/`.
//! * `instruments-demos measure IN.mid OUT_DIR [--curve C] [--hardest H] [--model DIR] [--variant TEXT] [--quality LEVEL]` — one MIDI
//!   file, whole, through the engine with the plugin's *Velocity curve* `C` (%) and *Hardest
//!   touch* `H` applied to every strike, and *Strike variation* with `--strike-variation A` (1 is
//!   100 %, default 0; T-130) (T-066: MAESTRO performances against their
//!   recordings). Writes `OUT_DIR/render.wav` (peak at −1 dBFS; the gain is printed) and
//!   `OUT_DIR/events.csv`, the engine events as played (`sample,event,key,value`; a strike's
//!   value is the shaped velocity). Its output is CC BY-NC-SA 4.0 when the MIDI is MAESTRO's:
//!   keep it in `data/`.
//! * `instruments-demos eval-notes SPEC.csv OUT_DIR [--model DIR] [--rate 48000] [--variant TEXT] [--quality LEVEL]` — isolated notes
//!   from a CSV batch, each from silence, with raw float stereo WAVs and a level manifest.
//! * A model directory can select a physical model. The default is the built-in measured model.
//!   The selector defaults to `fitted`. Join physical options with `+`: `board-ff`,
//!   `no-attack`, `attack-t063`, `no-phantom`. `board-conv` requires a board response.

mod eval_notes;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use instruments_demos::{
    CEILING_DBFS, GAIN_DB, Piece, SAMPLE_RATE, SET, compose, fade_samples, midi, render,
    render_score_unfaded_with_latency, room, wav,
};
use instruments_dsp::{Event, db_to_gain};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::variant::resolve_tool_variant;
use instruments_piano::dsp::{QualityLevel, QualitySettings, Settings};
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
            "usage: instruments-demos render [--out DIR] [--no-ogg] [--model DIR] [--variant TEXT] [--quality LEVEL] \
                  | instruments-demos compose \
                  | instruments-demos measure IN.mid OUT_DIR [--curve C] [--hardest H] [--model DIR] [--variant TEXT] [--quality LEVEL] \
                  | instruments-demos eval-notes SPEC.csv OUT_DIR [--model DIR] [--rate 48000] [--variant TEXT] [--quality LEVEL]"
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

fn parse_quality(value: &str) -> Result<QualityLevel, String> {
    match value {
        "ultra" => Ok(QualityLevel::Ultra),
        "high" => Ok(QualityLevel::High),
        "medium" => Ok(QualityLevel::Medium),
        "low" => Ok(QualityLevel::Low),
        "reference" => Ok(QualityLevel::Reference),
        _ => Err(format!(
            "unknown --quality {value:?}; expected ultra, high, medium, low, or reference"
        )),
    }
}

fn quality_settings(level: QualityLevel) -> Settings {
    Settings {
        quality: QualitySettings {
            level,
            ..QualitySettings::default()
        },
        ..Settings::default()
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
    let mut variant = "fitted";
    let mut quality = QualityLevel::Ultra;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => out = PathBuf::from(it.next().ok_or("--out needs a directory")?),
            "--no-ogg" => ogg = false,
            "--variant" => variant = it.next().ok_or("--variant needs a value")?,
            "--quality" => quality = parse_quality(it.next().ok_or("--quality needs a value")?)?,
            "--model" => {
                model_dir = Some(PathBuf::from(it.next().ok_or("--model needs a directory")?))
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let variant = resolve_tool_variant(variant)?;
    if ogg {
        match Command::new("oggenc").arg("--version").output() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("render-demos: oggenc unavailable; writing WAVs only");
                ogg = false;
            }
            Err(error) => return Err(format!("running oggenc: {error}")),
            Ok(_) => {}
        }
    }

    let start = Instant::now();
    let model = load_model(model_dir.as_deref())?;
    let mut engine =
        PianoEngine::with_variant(&model, &variant).map_err(|e| format!("engine: {e}"))?;
    engine.prepare_with_settings(f64::from(SAMPLE_RATE), quality_settings(quality));
    // the plugin's default (T-130); `measure` and `eval-notes` compare models and stay without
    engine.set_strike_variation(1.0);
    let room = room::DemoRoom::selected()?;

    let wav_dir = out.join("wav");
    let ogg_dir = out.join("ogg");
    fs::create_dir_all(wav_dir.join("room")).map_err(|e| e.to_string())?;
    let mut listing = String::new();
    writeln!(
        listing,
        "| Piece | File | Length | Gain | Peak | Licence |\n| --- | --- | --- | --- | --- | --- |"
    )
    .unwrap();
    let mut room_listing = format!(
        "\n## Room versions\n\nThe T-076 placement A room adds third-order images with octave-dependent walls \
         and the full late tail with its 10 ms onset fade. The wet multiplier is {:.1} (the fitted level). \
         The Salamander recordings already include their original microphones and room. \
         Each room version is RMS-matched to its dry render over the whole piece, including the \
         release tail. The −1 dBFS peak cap is applied after matching.\n\n\
         | Piece | File | Length | RMS adjustment | Gain | Peak | Licence |\n\
         | --- | --- | --- | --- | --- | --- | --- |\n",
        room::WET_GAIN
    );
    let rate = f64::from(SAMPLE_RATE);
    let ceiling = db_to_gain(CEILING_DBFS);
    for piece in SET {
        let path = root().join(format!("demos/midi/{}.mid", piece.name));
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let score = midi::read(&bytes, rate).map_err(|e| format!("{}: {e}", path.display()))?;
        let latency = engine.latency_samples();
        let (mut l, mut r) =
            render_score_unfaded_with_latency(&mut engine, &score, piece.cut_s, latency);
        let [room_l, room_r] = room
            .render(&l, &r)
            .map_err(|e| format!("{}: {e}", piece.name))?;
        render::fade_out(&mut l, &mut r, fade_samples());

        // Each piece's fixed gain, lowered for that piece only if it would clip.
        let dry_peak = render::peak(&l, &r);
        let fixed = db_to_gain(GAIN_DB + piece.boost_db);
        let gain = cap_gain(piece.name, dry_peak, fixed, ceiling);
        let peak_db = db(dry_peak * gain);
        let name = piece.name;
        write_wav(&wav_dir, name, &l, &r, gain)?;
        let seconds = l.len() as f64 / rate;
        println!("{name:<26} {seconds:>5.1} s  peak {peak_db:>5.1} dBFS");
        let file = demo_link(name, ogg);
        writeln!(
            listing,
            "| {} | {file} | {}:{:02} | {:.1} dB | {peak_db:.1} dBFS | {} |",
            piece.title,
            seconds as u32 / 60,
            seconds as u32 % 60,
            db(gain),
            piece.licence,
        )
        .unwrap();

        let room_rms = room::rms(&room_l, &room_r);
        let rms_match = if room_rms > 0.0 {
            (room::rms(&l, &r) / room_rms) as f32
        } else {
            1.0
        };
        let room_peak = render::peak(&room_l, &room_r);
        let room_name = format!("room/{name}");
        let room_gain = cap_gain(&room_name, room_peak, gain * rms_match, ceiling);
        write_wav(&wav_dir, &room_name, &room_l, &room_r, room_gain)?;
        let seconds = room_l.len() as f64 / rate;
        let peak_db = db(room_peak * room_gain);
        let gain_db = db(room_gain);
        let match_db = db(rms_match);
        println!(
            "{room_name:<26} {seconds:>5.1} s  RMS {match_db:+.2} dB  gain {gain_db:+.2} dB  peak {peak_db:>5.2} dBFS"
        );
        let file = demo_link(&room_name, ogg);
        writeln!(
            room_listing,
            "| {} | {file} | {}:{:02} | {match_db:+.2} dB | {gain_db:+.2} dB | {peak_db:.2} dBFS | {} |",
            piece.title,
            seconds as u32 / 60,
            seconds as u32 % 60,
            piece.licence,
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
    listing.push_str(&room_listing);
    fs::write(out.join("listing.md"), listing).map_err(|e| e.to_string())?;
    println!(
        "rendered {} pieces in dry and room versions in {:.1} s → {}",
        SET.len(),
        start.elapsed().as_secs_f64(),
        wav_dir.display()
    );

    if ogg {
        fs::create_dir_all(ogg_dir.join("room")).map_err(|e| e.to_string())?;
        for piece in SET {
            encode_ogg(&wav_dir, &ogg_dir, piece, piece.name)?;
            encode_ogg(&wav_dir, &ogg_dir, piece, &format!("room/{}", piece.name))?;
        }
        println!("encoded → {}", ogg_dir.display());
    }
    Ok(())
}

fn cap_gain(name: &str, peak: f32, gain: f32, ceiling: f32) -> f32 {
    if peak * gain > ceiling {
        let capped = ceiling / peak;
        eprintln!(
            "render-demos: {name} would peak at {:.1} dBFS; lowered to {:.1} dB",
            db(peak * gain),
            db(capped)
        );
        capped
    } else {
        gain
    }
}

fn demo_link(name: &str, ogg: bool) -> String {
    let stem = name.rsplit('/').next().unwrap();
    if ogg {
        format!("[{stem}.ogg]({name}.ogg)")
    } else {
        format!("[{stem}.wav](wav/{name}.wav)")
    }
}

fn write_wav(dir: &Path, name: &str, left: &[f32], right: &[f32], gain: f32) -> Result<(), String> {
    let path = dir.join(format!("{name}.wav"));
    fs::write(&path, wav::wav24(SAMPLE_RATE, left, right, gain))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn encode_ogg(wav_dir: &Path, ogg_dir: &Path, piece: &Piece, name: &str) -> Result<(), String> {
    let src = wav_dir.join(format!("{name}.wav"));
    let dst = ogg_dir.join(format!("{name}.ogg"));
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
    Ok(())
}

/// The model to play: the plugin's built-in one, or the directory given with `--model`
/// (a format-v8 `measured-modal` or `physical` model).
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
    let mut variant = "fitted";
    let mut quality = QualityLevel::Ultra;
    let (mut curve, mut hardest) = (0.0f32, 127.0f32);
    let mut variation = 0.0f32;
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
            "--strike-variation" => variation = value("--strike-variation")?,
            "--variant" => variant = it.next().ok_or("--variant needs a value")?,
            "--quality" => quality = parse_quality(it.next().ok_or("--quality needs a value")?)?,
            "--model" => {
                model_dir = Some(PathBuf::from(it.next().ok_or("--model needs a directory")?))
            }
            other => paths.push(PathBuf::from(other)),
        }
    }
    let [input, out] = paths.as_slice() else {
        return Err("measure needs IN.mid and OUT_DIR".into());
    };
    let variant = resolve_tool_variant(variant)?;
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
    let mut engine =
        PianoEngine::with_variant(&model, &variant).map_err(|e| format!("engine: {e}"))?;
    engine.prepare_with_settings(rate, quality_settings(quality));
    engine.set_strike_variation(variation);
    let latency = engine.latency_samples();
    let (mut l, mut r) = render_score_unfaded_with_latency(&mut engine, &score, None, latency);
    render::fade_out(&mut l, &mut r, fade_samples());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_names_select_the_expected_levels() {
        for (name, level) in [
            ("ultra", QualityLevel::Ultra),
            ("high", QualityLevel::High),
            ("medium", QualityLevel::Medium),
            ("low", QualityLevel::Low),
            ("reference", QualityLevel::Reference),
        ] {
            assert_eq!(parse_quality(name), Ok(level));
        }
    }

    #[test]
    fn unknown_quality_is_rejected_by_all_render_commands() {
        for error in [
            render_all(&["--quality".into(), "custom".into()]).unwrap_err(),
            measure(&["--quality".into(), "custom".into()]).unwrap_err(),
            eval_notes::run(&[
                "spec.csv".into(),
                "out".into(),
                "--quality".into(),
                "custom".into(),
            ])
            .unwrap_err(),
        ] {
            assert!(error.contains("unknown --quality \"custom\""), "{error}");
        }
    }
}
