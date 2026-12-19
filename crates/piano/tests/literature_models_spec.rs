use std::path::PathBuf;

use instruments_dsp::Processor;
use instruments_piano::PianoEngine;
use instruments_piano::model_file::{PianoGolden, PianoModelV8};

mod common;

use common::{events_from_golden, peak, render_with, stereo_from_golden};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn check_model(name: &str, hybrid: bool) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano")
        .join(name)
        .join("2026-12-19");
    let model = PianoModelV8::load(&dir).expect("literature model loads");
    let manifest = model.manifest();
    assert_eq!(manifest.name, name);
    assert_eq!(manifest.format_version, 8);
    assert_eq!(manifest.model, "physical");
    assert_eq!(manifest.license, if hybrid { "CC-BY-4.0" } else { "MIT" });
    assert_eq!(manifest.attack.is_some(), hybrid);
    assert_eq!(manifest.noises.is_some(), hybrid);
    assert_eq!(
        manifest
            .sources
            .iter()
            .any(|s| s.name.contains("Salamander")),
        hybrid
    );

    let golden = PianoGolden::load(&dir, &model).expect("literature golden loads");
    let events = events_from_golden(&golden);
    assert_eq!(events.len(), 27);
    let want = stereo_from_golden(&golden);
    let spec = golden.spec();
    // Rust's Ultra culling drops a released note's quiet partials and their bridge load, which
    // Julia keeps: up to ~3e-3 of peak on the many-mode MIT plates (T-096 F5).
    assert_eq!(
        spec.max_abs_error_rel_peak,
        if hybrid { 1e-4 } else { 5e-3 }
    );
    let reference_peak = peak(&want);
    assert!(
        (0.5..=5.0).contains(&reference_peak),
        "{name}: peak {reference_peak}"
    );
    let blocks = [1, 64, 513];
    assert_eq!(spec.block_sizes, blocks);
    for block in blocks {
        let mut engine = PianoEngine::new(&model).expect("physical engine");
        engine.prepare(f64::from(spec.rate_hz), block);
        let got = render_with(&mut engine, block, want[0].len(), &events, false);
        assert!(got.iter().flatten().all(|sample| sample.is_finite()));
        let (where_max, max_error) = got
            .iter()
            .flatten()
            .zip(want.iter().flatten())
            .map(|(x, y)| (x - y).abs())
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let relative = max_error / reference_peak;
        eprintln!("{name}, block {block}: relative error {relative:e}");
        assert!(
            relative <= spec.max_abs_error_rel_peak as f32,
            "{name}, block {block}: relative error {relative:e} at sample {}",
            where_max % want[0].len()
        );
    }
}

#[test]
fn german_classical() {
    check_model("german-classical-piano-1", false);
}

#[test]
fn japanese_jazz() {
    check_model("japanese-jazz-piano-1", false);
}

#[test]
fn parlour_grand() {
    check_model("parlour-grand-piano-1", false);
}

#[test]
fn studio_upright() {
    check_model("studio-upright-piano-1", false);
}

#[test]
fn salamander_hybrid() {
    check_model("salamander-c5-literature", true);
}
