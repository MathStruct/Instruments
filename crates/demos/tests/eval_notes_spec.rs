//! Spec-driven tests of T-022's `wav::wav32f` and the `eval-notes` CLI, written from the
//! specification before the implementation exists: this file has not been run against a
//! passing implementation. It checks the IEEE-float WAV encoding, the CSV validation rules
//! (non-zero exit, a clear stderr line, no partial outputs), the rendering semantics
//! (per-row engine reset, held vs released notes, una corda on the physical model) and the
//! `manifest.csv` schema.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use instruments_demos::wav;

const MANIFEST_HEADER: &str = "id,key,velocity,duration_s,rate,samples,peak_dbfs,rms_dbfs";
/// id,key,velocity,duration_s,release_s,soft,sustain
const FULL_HEADER: &str = "id,key,velocity,duration_s,release_s,soft,sustain";

// --------------------------------------------------------------------------------------
// helpers

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives in crates/demos")
        .to_path_buf()
}

fn physical_model() -> String {
    root()
        .join("models/piano/salamander-c5-physical/2026-12-10")
        .to_str()
        .expect("a utf-8 repository path")
        .to_string()
}

/// Cargo sets `CARGO_BIN_EXE_<name>` for every bin target when compiling integration tests;
/// the name may keep or fold the hyphen depending on the cargo version, so accept both.
fn demo_bin() -> &'static str {
    option_env!("CARGO_BIN_EXE_instruments-demos")
        .or_else(|| option_env!("CARGO_BIN_EXE_instruments_demos"))
        .expect("cargo sets CARGO_BIN_EXE_instruments-demos for integration tests")
}

static SCRATCH: AtomicUsize = AtomicUsize::new(0);

/// A fresh empty directory per case. `out` under it is left missing so the happy paths also
/// check that the CLI creates its output directory.
fn scratch(tag: &str) -> PathBuf {
    let n = SCRATCH.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("eval-notes-spec-{}-{tag}-{n}", std::process::id()));
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn write_csv(dir: &Path, name: &str, csv: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, csv).expect("writing the spec");
    path
}

fn eval(spec: &Path, out: &Path, extra: &[&str]) -> Output {
    let mut args = vec![
        spec.to_str().expect("utf-8 spec path").to_string(),
        out.to_str().expect("utf-8 out path").to_string(),
    ];
    args.extend(extra.iter().copied().map(String::from));
    Command::new(demo_bin())
        .arg("eval-notes")
        .args(&args)
        .output()
        .expect("spawning instruments-demos eval-notes")
}

/// A rejected spec must exit non-zero with a clear stderr message and write no WAV files.
fn assert_rejects(csv: &str, extra: &[&str], tag: &str) {
    let dir = scratch(tag);
    let spec = write_csv(&dir, "spec.csv", csv);
    let out = dir.join("out");
    let output = eval(&spec, &out, extra);
    assert!(
        !output.status.success(),
        "the spec must be rejected: {csv:?}"
    );
    assert!(
        !output.stderr.is_empty(),
        "a rejection must explain itself on stderr"
    );
    if out.exists() {
        for entry in fs::read_dir(&out).expect("out dir") {
            let path = entry.expect("out dir entry").path();
            assert!(
                path.extension().is_none_or(|e| e.to_str() != Some("wav")),
                "rejected spec wrote {}",
                path.display()
            );
        }
    }
}

/// Reads a `wav32f` file, asserting the float-WAV layout the spec fixes, and returns
/// (sample rate, interleaved stereo samples).
fn read_wav(path: &Path) -> (u32, Vec<f32>) {
    let b = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let u16at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    assert_eq!(&b[0..4], b"RIFF");
    assert_eq!(u32at(4) as usize, b.len() - 8, "RIFF chunk size");
    assert_eq!(&b[8..12], b"WAVE");
    assert_eq!(&b[12..16], b"fmt ");
    assert_eq!(u32at(16), 16, "fmt chunk size");
    assert_eq!(u16at(20), 3, "IEEE float format tag");
    assert_eq!(u16at(22), 2, "channels");
    let rate = u32at(24);
    assert_eq!(u32at(28), rate * 8, "byte rate");
    assert_eq!(u16at(32), 8, "block align");
    assert_eq!(u16at(34), 32, "bits per sample");
    assert_eq!(&b[36..40], b"data");
    assert_eq!(u32at(40) as usize, b.len() - 44, "data chunk size");
    let samples = b[44..]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect();
    (rate, samples)
}

/// `manifest.csv` as (header, rows); fields are trimmed.
fn read_manifest(out: &Path) -> (String, Vec<Vec<String>>) {
    let text = fs::read_to_string(out.join("manifest.csv")).expect("manifest.csv");
    let mut lines = text.lines();
    let header = lines.next().expect("manifest header").to_string();
    let rows = lines
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split(',').map(|f| f.trim().to_string()).collect())
        .collect();
    (header, rows)
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

fn rms(samples: &[f32]) -> f64 {
    samples
        .iter()
        .map(|x| f64::from(*x))
        .map(|x| x * x)
        .sum::<f64>()
        .sqrt()
        / samples.len().max(1) as f64
}

fn peak(samples: &[f32]) -> f64 {
    samples
        .iter()
        .map(|x| f64::from(x.abs()))
        .fold(0.0, f64::max)
}

/// RMS of the interleaved samples from `from_s` seconds to the end.
fn tail_rms(rate: u32, samples: &[f32], from_s: f64) -> f64 {
    let start = ((from_s * f64::from(rate)).round() as usize * 2).min(samples.len());
    rms(&samples[start..])
}

fn f(row: &[String], i: usize) -> f64 {
    row[i].parse().expect("a float manifest field")
}

// --------------------------------------------------------------------------------------
// wav32f

#[test]
fn wav32f_encodes_stereo_ieee_float() {
    // above and below full scale: no gain scaling and no clipping
    let bytes = wav::wav32f(48000, &[0.25, -1.5], &[2.0, 0.5]);
    assert_eq!(bytes.len(), 44 + 4 * 4);
    let dir = scratch("wav32f");
    let path = dir.join("t.wav");
    fs::write(&path, &bytes).unwrap();
    let (rate, samples) = read_wav(&path);
    assert_eq!(rate, 48000);
    assert_eq!(samples, vec![0.25, 2.0, -1.5, 0.5]); // [L0, R0, L1, R1], little endian
}

#[test]
fn wav32f_empty_input_is_a_header_only_file() {
    let bytes = wav::wav32f(44100, &[], &[]);
    assert_eq!(bytes.len(), 44);
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 0);
}

#[test]
fn wav32f_is_deterministic() {
    let left = [0.5_f32, -0.25, 3.0];
    let right = [-0.5_f32, 0.25, -3.0];
    assert_eq!(
        wav::wav32f(48000, &left, &right),
        wav::wav32f(48000, &left, &right)
    );
}

#[test]
#[should_panic]
fn wav32f_panics_on_channel_mismatch() {
    let _ = wav::wav32f(48000, &[0.0, 1.0], &[0.0]);
}

// --------------------------------------------------------------------------------------
// eval-notes: happy paths

#[test]
fn renders_each_row_and_the_manifest() {
    let dir = scratch("render");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\nn1,60,80,0.08\n",
    );
    let out = dir.join("out");
    let output = eval(&spec, &out, &[]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let (rate, samples) = read_wav(&out.join("n1.wav"));
    assert_eq!(rate, 48000);
    assert_eq!(
        samples.len(),
        3840 * 2,
        "round(0.08 s * 48000) stereo frames"
    );
    let (header, rows) = read_manifest(&out);
    assert_eq!(header, MANIFEST_HEADER);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0], "n1");
    assert_eq!(rows[0][1], "60");
    assert_eq!(f(&rows[0], 2), 80.0);
    assert_eq!(f(&rows[0], 3), 0.08);
    assert_eq!(rows[0][4], "48000");
    assert_eq!(rows[0][5], "3840");
    let (peak_db, rms_db) = (f(&rows[0], 6), f(&rows[0], 7));
    assert!(peak_db.is_finite() && rms_db.is_finite());
    assert!(peak_db >= rms_db, "peak is at least the rms");
    assert!(peak_db > -60.0, "an struck note is audible");
}

#[test]
fn rows_are_independent_and_ordered() {
    let ab = "id,key,velocity,duration_s\na,60,100,0.1\nb,67,60,0.12\n";
    let ba = "id,key,velocity,duration_s\nb,67,60,0.12\na,60,100,0.1\n";
    let b_alone = "id,key,velocity,duration_s\nb,67,60,0.12\n";
    let dir = scratch("isolation");
    let spec_ab = write_csv(&dir, "ab.csv", ab);
    let spec_ba = write_csv(&dir, "ba.csv", ba);
    let spec_b = write_csv(&dir, "b.csv", b_alone);
    let (out_ab, out_ba, out_b) = (dir.join("ab"), dir.join("ba"), dir.join("b"));
    assert!(eval(&spec_ab, &out_ab, &[]).status.success());
    assert!(eval(&spec_ba, &out_ba, &[]).status.success());
    assert!(eval(&spec_b, &out_b, &[]).status.success());
    let b_ab = fs::read(out_ab.join("b.wav")).expect("ab/b.wav");
    let b_ba = fs::read(out_ba.join("b.wav")).expect("ba/b.wav");
    let b_solo = fs::read(out_b.join("b.wav")).expect("b/b.wav");
    assert_eq!(b_ab, b_solo, "a row is independent of the row before it");
    assert_eq!(b_ba, b_solo, "row order must not matter");
    assert_eq!(
        fs::read(out_ab.join("a.wav")).expect("ab/a.wav"),
        fs::read(out_ba.join("a.wav")).expect("ba/a.wav")
    );
    let (_, rows_ab) = read_manifest(&out_ab);
    assert_eq!(
        vec!["a", "b"],
        rows_ab.iter().map(|r| r[0].as_str()).collect::<Vec<_>>()
    );
    let (_, rows_ba) = read_manifest(&out_ba);
    assert_eq!(
        vec!["b", "a"],
        rows_ba.iter().map(|r| r[0].as_str()).collect::<Vec<_>>()
    );
}

#[test]
fn rate_option_selects_the_sample_rate() {
    let dir = scratch("rate");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\nn,60,80,0.08\n",
    );
    for rate in [8000_u32, 192000] {
        let out = dir.join(format!("out-{rate}"));
        let output = eval(&spec, &out, &["--rate", &rate.to_string()]);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let (wav_rate, samples) = read_wav(&out.join("n.wav"));
        assert_eq!(wav_rate, rate);
        let frames = (0.08 * f64::from(rate)).round() as usize;
        assert_eq!(samples.len(), frames * 2);
        let (header, rows) = read_manifest(&out);
        assert_eq!(header, MANIFEST_HEADER);
        assert_eq!(rows[0][4], rate.to_string());
        assert_eq!(rows[0][5], frames.to_string());
    }
}

#[test]
fn louder_velocity_is_louder_output() {
    let dir = scratch("velocity");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\nlo,60,40,0.1\nhi,60,127,0.1\n",
    );
    let out = dir.join("out");
    assert!(eval(&spec, &out, &[]).status.success());
    let (_, lo) = read_wav(&out.join("lo.wav"));
    let (_, hi) = read_wav(&out.join("hi.wav"));
    assert_ne!(lo, hi, "no normalisation: the renders must differ");
    assert!(
        rms(&hi) > rms(&lo),
        "no peak normalisation: harder is louder"
    );
    let (_, rows) = read_manifest(&out);
    assert!(
        f(&rows[1], 7) > f(&rows[0], 7),
        "rms_dbfs rises with velocity"
    );
    assert!(
        f(&rows[1], 6) > f(&rows[0], 6),
        "peak_dbfs rises with velocity"
    );
}

#[test]
fn model_option_accepts_the_physical_model() {
    let dir = scratch("model");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\np,60,80,0.1\n",
    );
    let out = dir.join("out");
    let output = eval(&spec, &out, &["--model", &physical_model()]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let (rate, samples) = read_wav(&out.join("p.wav"));
    assert_eq!(rate, 48000);
    assert_eq!(samples.len(), 4800 * 2);
    assert!(db(peak(&samples)) > -60.0, "an struck note is audible");
}

#[test]
fn soft_pedal_changes_the_physical_model() {
    let dir = scratch("soft");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s,soft\ns0,60,80,0.15,0.0\ns1,60,80,0.15,1.0\n",
    );
    let out = dir.join("out");
    let output = eval(&spec, &out, &["--model", &physical_model()]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let (_, s0) = read_wav(&out.join("s0.wav"));
    let (_, s1) = read_wav(&out.join("s1.wav"));
    assert_ne!(s0, s1, "una corda must change the render");
    let (dr, dp) = (
        (db(rms(&s0)) - db(rms(&s1))).abs(),
        (db(peak(&s0)) - db(peak(&s1))).abs(),
    );
    assert!(
        dr > 0.2 || dp > 0.2,
        "the una corda difference must be measurable ({dr} dB rms, {dp} dB peak)"
    );
}

#[test]
fn release_damps_and_sustain_holds() {
    let dir = scratch("release");
    let spec = write_csv(
        &dir,
        "spec.csv",
        &format!(
            "{FULL_HEADER}\nh,60,80,1.05,,0,0\nr,60,80,1.05,0.05,0,0\ns,60,80,1.05,0.05,0,1.0\n"
        ),
    );
    let out = dir.join("out");
    let output = eval(&spec, &out, &["--model", &physical_model()]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let (rate, held) = read_wav(&out.join("h.wav"));
    let (_, released) = read_wav(&out.join("r.wav"));
    let (_, sustained) = read_wav(&out.join("s.wav"));
    // The physical soundboard keeps ringing after the damper contacts the string.
    let tail_h = tail_rms(rate, &held, 0.75);
    let tail_r = tail_rms(rate, &released, 0.75);
    let tail_s = tail_rms(rate, &sustained, 0.75);
    assert!(tail_r < 0.5 * tail_h, "the damper pulls the tail down");
    assert!(
        tail_s > tail_r,
        "sustain keeps the string ringing past the note-off"
    );
    assert!(
        tail_s > 0.5 * tail_h,
        "with sustain the note stays undamped"
    );
}

#[test]
fn release_after_the_duration_is_held() {
    let dir = scratch("late-release");
    let held = write_csv(
        &dir,
        "held.csv",
        "id,key,velocity,duration_s\nx,60,80,0.08\n",
    );
    let late = write_csv(
        &dir,
        "late.csv",
        "id,key,velocity,duration_s,release_s\nx,60,80,0.08,0.5\n",
    );
    let (out_held, out_late) = (dir.join("held"), dir.join("late"));
    assert!(eval(&held, &out_held, &[]).status.success());
    assert!(eval(&late, &out_late, &[]).status.success());
    assert_eq!(
        fs::read(out_held.join("x.wav")).expect("held render"),
        fs::read(out_late.join("x.wav")).expect("late release render"),
        "release_s >= duration_s emits no note-off"
    );
}

#[test]
fn csv_tolerances() {
    let dir = scratch("csv");
    // blank lines, padding around every field, blank optional fields, a float velocity and
    // no trailing newline are all fine.
    let spec = write_csv(
        &dir,
        "spec.csv",
        " id , key , velocity , duration_s , release_s , soft , sustain \n\
         \n\
         w1 , 60 , 80.5 , 0.08 , , , \n\
         w2,61,90,0.08,0.04,0.5,0.5",
    );
    let out = dir.join("out");
    let output = eval(&spec, &out, &[]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let (rate, w1) = read_wav(&out.join("w1.wav"));
    assert_eq!(rate, 48000);
    assert_eq!(w1.len(), 3840 * 2, "a blank release keeps the note held");
    let (_, w2) = read_wav(&out.join("w2.wav"));
    assert_eq!(w2.len(), 3840 * 2);
    let (header, rows) = read_manifest(&out);
    assert_eq!(header, MANIFEST_HEADER);
    assert_eq!(
        vec!["w1", "w2"],
        rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>()
    );
    assert_eq!(f(&rows[0], 2), 80.5, "velocity is a real in (0.0, 127.0]");
}

// --------------------------------------------------------------------------------------
// eval-notes: rejections

#[test]
fn rejects_broken_headers() {
    assert_rejects("id,key,duration_s\na,60,0.08\n", &[], "no-velocity");
    assert_rejects("key,velocity,duration_s\n60,80,0.08\n", &[], "no-id");
    assert_rejects(
        "id,key,velocity,duration_s,extra\na,60,80,0.08,1\n",
        &[],
        "unknown-column",
    );
}

#[test]
fn rejects_bad_ids() {
    assert_rejects("id,key,velocity,duration_s\n,60,80,0.08\n", &[], "empty-id");
    assert_rejects(
        "id,key,velocity,duration_s\na,60,80,0.08\na,62,90,0.08\n",
        &[],
        "duplicate-id",
    );
    assert_rejects(
        "id,key,velocity,duration_s\na/b,60,80,0.08\n",
        &[],
        "slash-id",
    );
    assert_rejects(
        "id,key,velocity,duration_s\na\\b,60,80,0.08\n",
        &[],
        "backslash-id",
    );
    assert_rejects(
        "id,key,velocity,duration_s\n..,60,80,0.08\n",
        &[],
        "dotdot-id",
    );
    assert_rejects(
        "id,key,velocity,duration_s\nx..y,60,80,0.08\n",
        &[],
        "inner-dotdot-id",
    );
    assert_rejects(
        "id,key,velocity,duration_s\na\0b,60,80,0.08\n",
        &[],
        "nul-id",
    );
}

#[test]
fn rejects_bad_keys() {
    for key in ["60.5", "abc", "20", "109", ""] {
        assert_rejects(
            &format!("id,key,velocity,duration_s\na,{key},80,0.08\n"),
            &[],
            "key",
        );
    }
}

#[test]
fn rejects_bad_velocities() {
    for vel in ["0", "-3", "127.5", "NaN", "inf", "abc"] {
        assert_rejects(
            &format!("id,key,velocity,duration_s\na,60,{vel},0.08\n"),
            &[],
            "velocity",
        );
    }
}

#[test]
fn rejects_bad_durations() {
    for dur in ["0", "-1", "1e-9", "NaN", "inf", "abc"] {
        assert_rejects(
            &format!("id,key,velocity,duration_s\na,60,80,{dur}\n"),
            &[],
            "duration",
        );
    }
}

#[test]
fn rejects_bad_optional_columns() {
    // release_s must be a non-negative finite real (any upper bound is fine)
    for value in ["-0.1", "NaN"] {
        let csv = format!("id,key,velocity,duration_s,release_s\na,60,80,0.08,{value}\n");
        assert_rejects(&csv, &[], "release");
    }
    for col in ["soft", "sustain"] {
        let header = format!("id,key,velocity,duration_s,{col}");
        for value in ["-0.1", "NaN", "1.5"] {
            let csv = format!("{header}\na,60,80,0.08,{value}\n");
            assert_rejects(&csv, &[], "optional");
        }
    }
}

#[test]
fn rejects_bad_rates() {
    for rate in ["7999", "192001", "abc", "0", "-1"] {
        assert_rejects(
            "id,key,velocity,duration_s\na,60,80,0.08\n",
            &["--rate", rate],
            "rate",
        );
    }
}

#[test]
fn rejects_missing_arguments_and_missing_model() {
    let dir = scratch("usage");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\na,60,80,0.08\n",
    );
    let out = dir.join("out");
    assert!(
        !eval(&spec, &out, &["--model", "/nonexistent-model-dir"])
            .status
            .success()
    );
    let no_args = Command::new(demo_bin())
        .arg("eval-notes")
        .output()
        .expect("spawning");
    assert!(
        !no_args.status.success(),
        "eval-notes needs SPEC.csv and OUT_DIR"
    );
    assert!(!no_args.stderr.is_empty());
}

#[test]
fn accepts_both_endpoint_keys() {
    let dir = scratch("key-endpoints");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\na0,21,80,0.08\nc8,108,80,0.08\n",
    );
    let out = dir.join("out");
    let output = eval(&spec, &out, &[]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for id in ["a0", "c8"] {
        let (_, samples) = read_wav(&out.join(format!("{id}.wav")));
        assert!(rms(&samples) > 0.0);
    }
}

#[test]
fn invalid_variant_is_reported_by_each_render_command() {
    for (subcommand, inputs) in [
        ("render", &[][..]),
        ("measure", &["missing.mid", "unused"][..]),
        ("eval-notes", &["missing.csv", "unused"][..]),
    ] {
        let output = Command::new(demo_bin())
            .arg(subcommand)
            .args(inputs)
            .args(["--variant", "board-ff+board-conv"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("repeated or conflicting variant name \"board-conv\""),
            "{subcommand}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn eval_notes_renders_feed_forward_board() {
    let dir = scratch("board-ff");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\nC3,48,90,0.06\n",
    );
    let run = |variant: &str| {
        let out = dir.join(variant);
        let output = eval(
            &spec,
            &out,
            &["--variant", variant, "--model", &physical_model()],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        read_wav(&out.join("C3.wav")).1
    };
    let fitted = run("fitted");
    let ff = run("board-ff");
    assert_eq!(fitted.len(), ff.len());
    assert!(rms(&ff) > 0.0);
    assert_ne!(fitted, ff);
}

/// Review M1 & L4(a): `eval-notes --quality reference` on the physical model renders finite,
/// non-silent audio whose onset is sample-aligned with `--quality ultra` (decimator latency
/// compensated so cross-correlation lag over the first 5 ms is within ±1 sample).
#[test]
fn eval_notes_reference_matches_ultra_alignment_and_is_finite() {
    let dir = scratch("reference-align");
    let spec = write_csv(
        &dir,
        "spec.csv",
        "id,key,velocity,duration_s\nC4,60,100,0.05\n",
    );
    let run = |quality: &str| {
        let out = dir.join(quality);
        let output = eval(
            &spec,
            &out,
            &["--quality", quality, "--model", &physical_model()],
        );
        assert!(
            output.status.success(),
            "{quality}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let (rate, samples) = read_wav(&out.join("C4.wav"));
        assert_eq!(rate, 48_000);
        assert!(
            samples.iter().all(|x| x.is_finite()),
            "{quality}: non-finite"
        );
        assert!(rms(&samples) > 0.0, "{quality}: silent");
        // left channel (interleaved [L, R, ...])
        samples.into_iter().step_by(2).collect::<Vec<f32>>()
    };
    let ultra = run("ultra");
    let reference = run("reference");
    assert_eq!(ultra.len(), reference.len());
    // Cross-correlate over the first 10 ms (480 samples) for lags in -32..=32.
    let win = 480.min(ultra.len() - 32);
    let mut best_lag = 0isize;
    let mut best_corr = f64::NEG_INFINITY;
    for lag in -32isize..=32 {
        let mut corr = 0.0f64;
        for (i, &u) in ultra.iter().enumerate().take(win).skip(32) {
            let j = (i as isize + lag) as usize;
            corr += f64::from(u) * f64::from(reference[j]);
        }
        if corr > best_corr {
            best_corr = corr;
            best_lag = lag;
        }
    }
    assert!(
        best_lag.abs() <= 1,
        "Reference onset lag vs Ultra is {best_lag} samples (expected within ±1)"
    );
}
