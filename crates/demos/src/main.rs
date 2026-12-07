//! `render-demos`: renders the demo set (T-040). Usually run as `cargo xtask render-demos`.
//!
//! * `render-demos render [--out DIR] [--no-ogg]` — every piece of `instruments_demos::SET` from
//!   `demos/midi/` to `DIR/wav/<name>.wav` and, with `oggenc` (Ogg Vorbis q 6), to
//!   `DIR/ogg/<name>.ogg`; writes `DIR/listing.md` (the table the `listening` branch shows).
//!   `DIR` defaults to `target/demos`.
//! * `render-demos compose` — writes the pieces written in the repository to `demos/midi/`.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use instruments_demos::{
    CEILING_DBFS, GAIN_DB, SAMPLE_RATE, SET, compose, midi, render, render_score, wav,
};
use instruments_dsp::{PianoEngine, Processor, db_to_gain};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("render") => render_all(&args[1..]),
        Some("compose") => compose_all(),
        _ => Err("usage: render-demos render [--out DIR] [--no-ogg] | render-demos compose".into()),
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
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => out = PathBuf::from(it.next().ok_or("--out needs a directory")?),
            "--no-ogg" => ogg = false,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let start = Instant::now();
    let model = instruments_piano::model::model().map_err(|e| format!("model: {e:?}"))?;
    let mut engine = PianoEngine::new(model).map_err(|e| format!("engine: {e:?}"))?;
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

    // the fixed gain, lowered for all pieces alike only if one would clip
    let gain = db_to_gain(GAIN_DB);
    let loudest = renders
        .iter()
        .map(|(_, l, r)| render::peak(l, r))
        .fold(0.0f32, f32::max);
    let ceiling = db_to_gain(CEILING_DBFS);
    let gain = if loudest * gain > ceiling {
        let g = ceiling / loudest;
        eprintln!(
            "render-demos: the loudest peak would be {:.1} dBFS; all pieces lowered to {:.1} dB",
            db(loudest * gain),
            db(g)
        );
        g
    } else {
        gain
    };

    let wav_dir = out.join("wav");
    let ogg_dir = out.join("ogg");
    fs::create_dir_all(&wav_dir).map_err(|e| e.to_string())?;
    let mut listing = String::new();
    writeln!(
        listing,
        "| Piece | File | Length | Peak | Licence |\n| --- | --- | --- | --- | --- |"
    )
    .unwrap();
    for (piece, l, r) in &renders {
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
            "| {} | [{name}.ogg]({name}.ogg) | {}:{:02} | {:.1} dBFS | {} |",
            piece.title,
            seconds as u32 / 60,
            seconds as u32 % 60,
            peak_db,
            piece.licence,
            name = piece.name
        )
        .unwrap();
    }
    writeln!(
        listing,
        "\nGain {:.1} dB; {} Hz, rendered in 64-sample blocks with `{}`.",
        db(gain),
        SAMPLE_RATE,
        instruments_piano::model::attribution(model)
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

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}
