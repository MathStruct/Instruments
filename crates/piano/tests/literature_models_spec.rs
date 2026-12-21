use std::path::PathBuf;

use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{QualityLevel, QualityProfile, QualitySettings, SettingsRequests};
use instruments_piano::model_file::{PianoGolden, PianoModelV8};

mod common;

use common::{events_from_golden, no_cull_settings, peak, render_with, stereo_from_golden};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn max_rel_error(got: &[Vec<f32>; 2], want: &[Vec<f32>; 2], reference_peak: f32) -> (usize, f32) {
    let (where_max, max_error) = got
        .iter()
        .flatten()
        .zip(want.iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    (where_max % want[0].len(), max_error / reference_peak)
}

const MIT_VERSION: &str = "2026-12-21-r2";
const HYBRID_VERSION: &str = "2026-12-21";

fn check_model(name: &str, hybrid: bool) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano")
        .join(name)
        .join(if hybrid { HYBRID_VERSION } else { MIT_VERSION });
    let model = PianoModelV8::load(&dir).expect("literature model loads");
    let manifest = model.manifest();
    assert_eq!(manifest.name, name);
    assert_eq!(manifest.format_version, 8);
    assert_eq!(manifest.model, "physical");
    assert_eq!(manifest.license, if hybrid { "CC-BY-4.0" } else { "MIT" });
    assert!(manifest.attack.is_some(), "{name}: missing [attack]");
    assert!(manifest.noises.is_some(), "{name}: missing [noises]");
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
    // T-114: every model's golden parity is measured with culling off and held to 1e-4.
    assert_eq!(spec.max_abs_error_rel_peak, 1e-4);
    let reference_peak = peak(&want);
    assert!(
        (0.5..=5.0).contains(&reference_peak),
        "{name}: peak {reference_peak}"
    );
    let blocks = [1, 64, 513];
    assert_eq!(spec.block_sizes, blocks);
    for block in blocks {
        let mut engine = PianoEngine::new(&model).expect("physical engine");
        engine.prepare_with_settings(f64::from(spec.rate_hz), no_cull_settings());
        assert!(engine.effective_quality().disable_culling);
        assert_eq!(engine.oversample_factor(), 1);
        assert_eq!(engine.latency_samples(), 0);
        assert!(!engine.effective_quality().is_reference());
        let got = render_with(&mut engine, block, want[0].len(), &events, false);
        assert!(got.iter().flatten().all(|sample| sample.is_finite()));
        let (sample, relative) = max_rel_error(&got, &want, reference_peak);
        eprintln!("{name}, block {block} (culling off): relative error {relative:e}");
        assert!(
            relative <= spec.max_abs_error_rel_peak as f32,
            "{name}, block {block}: relative error {relative:e} at sample {sample}"
        );
    }
}

#[test]
fn disable_culling_passes_through_custom_without_reference() {
    assert!(!QualitySettings::default().resolve(false).disable_culling);
    let ultra_with_custom_flag = QualitySettings {
        level: QualityLevel::Ultra,
        custom: QualityProfile {
            disable_culling: true,
            ..QualityProfile::ULTRA
        },
    };
    assert!(!ultra_with_custom_flag.resolve(false).disable_culling);

    let no_cull = no_cull_settings().quality.resolve(false);
    assert!(no_cull.disable_culling);
    assert_eq!(no_cull.oversample, 1);
    assert!(!no_cull.reference_mode);
    assert!(!no_cull.is_reference());
    assert_eq!(
        no_cull,
        QualityProfile {
            disable_culling: true,
            ..QualityProfile::ULTRA
        }
    );

    // Live CLAP parameter mailbox keeps culling enabled at Ultra and Custom, and never
    // carries programmatic `disable_culling` through `request()` (T-114).
    let req = SettingsRequests::default();
    assert!(!req.settings().quality.resolve(false).disable_culling);
    req.set_quality_level(QualityLevel::Custom as usize);
    assert!(!req.settings().quality.resolve(false).disable_culling);
    req.request(no_cull_settings());
    assert!(!req.settings().quality.resolve(false).disable_culling);
}

fn check_culling_cost(name: &str, version: &str, bound: f32) {
    let block = 64;
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano")
        .join(name)
        .join(version);
    let model = PianoModelV8::load(&dir).expect("physical model loads");
    let golden = PianoGolden::load(&dir, &model).expect("golden loads");
    let events = events_from_golden(&golden);
    assert_eq!(events.len(), 27, "{name}: expected 27 golden events");
    let len = golden.output().shape()[0];
    let rate = f64::from(golden.spec().rate_hz);

    let mut ultra = PianoEngine::new(&model).expect("ultra engine");
    ultra.prepare(rate, block);
    assert!(!ultra.effective_quality().disable_culling);
    assert_eq!(ultra.oversample_factor(), 1);
    assert_eq!(ultra.latency_samples(), 0);
    let got_ultra = render_with(&mut ultra, block, len, &events, false);

    let mut no_cull = PianoEngine::new(&model).expect("no-cull engine");
    no_cull.prepare_with_settings(rate, no_cull_settings());
    assert!(no_cull.effective_quality().disable_culling);
    assert_eq!(no_cull.oversample_factor(), 1);
    assert_eq!(no_cull.latency_samples(), 0);
    let got_no_cull = render_with(&mut no_cull, block, len, &events, false);

    assert!(got_ultra.iter().flatten().all(|s| s.is_finite()));
    assert!(got_no_cull.iter().flatten().all(|s| s.is_finite()));

    let ref_peak = peak(&got_no_cull);
    assert!(ref_peak > 0.0, "{name}: silent no-cull render");
    let (sample, rel_diff) = max_rel_error(&got_ultra, &got_no_cull, ref_peak);
    eprintln!("{name}: Ultra vs culling-off relative diff {rel_diff:e} at sample {sample}");
    assert!(
        rel_diff > 0.0,
        "{name}: Ultra and culling-off were bit-identical (culling did not run)"
    );
    assert!(
        rel_diff <= bound,
        "{name}: Ultra culling diff {rel_diff:e} > {bound:e} at sample {sample}"
    );
}

#[test]
fn culling_cost_german_classical() {
    check_culling_cost("german-classical-piano-1", MIT_VERSION, 5e-3);
}

#[test]
fn culling_cost_japanese_jazz() {
    check_culling_cost("japanese-jazz-piano-1", MIT_VERSION, 5e-3);
}

#[test]
fn culling_cost_parlour_grand() {
    check_culling_cost("parlour-grand-piano-1", MIT_VERSION, 5e-3);
}

#[test]
fn culling_cost_studio_upright() {
    check_culling_cost("studio-upright-piano-1", MIT_VERSION, 5e-3);
}

#[test]
fn culling_cost_salamander_literature() {
    check_culling_cost("salamander-c5-literature", HYBRID_VERSION, 1e-4);
}

#[test]
fn culling_cost_salamander_physical() {
    check_culling_cost("salamander-c5-physical", "2026-12-10", 1e-4);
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

#[test]
fn mit_release_and_pedal_noise_controls_work_without_allocating() {
    let rate = 48_000.0;
    let block = 64;
    for name in [
        "german-classical-piano-1",
        "japanese-jazz-piano-1",
        "parlour-grand-piano-1",
        "studio-upright-piano-1",
    ] {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano")
            .join(name)
            .join(MIT_VERSION);
        let model = PianoModelV8::load(&dir).expect("MIT model loads");

        // 1. Key release noise control: identical before NoteOff, distinct during the 0.25 s release
        // noise window, and identical string sustain once the release noise voice finishes.
        let rel_events = [
            (
                0usize,
                Event::NoteOn {
                    key: 60,
                    velocity: 1.0,
                },
            ),
            (9_600, Event::NoteOff { key: 60 }),
        ];
        let mut eng_off = PianoEngine::new(&model).expect("engine");
        eng_off.prepare(rate, block);
        eng_off.set_release_noise_amount(0.0);
        let mut eng_on = PianoEngine::new(&model).expect("engine");
        eng_on.prepare(rate, block);
        eng_on.set_release_noise_amount(1.0);
        let out_off = render_with(&mut eng_off, block, 36_000, &rel_events, true);
        let out_on = render_with(&mut eng_on, block, 36_000, &rel_events, true);
        let max_diff = |range: std::ops::Range<usize>| {
            out_off[0][range.clone()]
                .iter()
                .zip(&out_on[0][range.clone()])
                .chain(out_off[1][range.clone()].iter().zip(&out_on[1][range]))
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max)
        };
        assert_eq!(
            max_diff(0..9_600),
            0.0,
            "{name}: release noise altered audio before NoteOff"
        );
        let post_diff = max_diff(9_600..21_600);
        assert!(
            post_diff > 1e-3 && post_diff < 0.05,
            "{name}: release noise peak out of range: {post_diff}"
        );
        // After 0.25 s (12_000 samples) the release envelope is silent; string sustain is identical.
        assert!(
            max_diff(24_000..36_000) < 1e-6,
            "{name}: release noise perturbed string sustain after voice ended"
        );

        // 2. Pedal noise control on dry sustain press & release: silent at 0, audible at 1.
        let ped_events = [(0usize, Event::Sustain(1.0)), (24_000, Event::Sustain(0.0))];
        let mut ped_off = PianoEngine::new(&model).expect("engine");
        ped_off.prepare(rate, block);
        ped_off.set_pedal_noise_amount(0.0);
        let mut ped_on = PianoEngine::new(&model).expect("engine");
        ped_on.prepare(rate, block);
        ped_on.set_pedal_noise_amount(1.0);
        let p_off = render_with(&mut ped_off, block, 48_000, &ped_events, true);
        let p_on = render_with(&mut ped_on, block, 48_000, &ped_events, true);
        assert_eq!(
            peak(&p_off),
            0.0,
            "{name}: dry pedal with pedal_noise_amount=0 must be silent"
        );
        let pd_pk = p_on[0][..24_000]
            .iter()
            .chain(&p_on[1][..24_000])
            .map(|s| s.abs())
            .fold(0.0f32, f32::max);
        let pu_pk = p_on[0][24_000..]
            .iter()
            .chain(&p_on[1][24_000..])
            .map(|s| s.abs())
            .fold(0.0f32, f32::max);
        assert!(
            pd_pk > 1e-3 && pd_pk < 0.1,
            "{name}: pedal-down peak out of range: {pd_pk}"
        );
        assert!(
            pu_pk > 1e-3 && pu_pk < 0.1,
            "{name}: pedal-up peak out of range: {pu_pk}"
        );

        // 3. Toggling pedal noise during a sounding chord does not perturb string sustain once
        // the 0.35 s pedal-down noise finishes.
        let sus_events = [
            (
                0usize,
                Event::NoteOn {
                    key: 48,
                    velocity: 0.7,
                },
            ),
            (4_800, Event::Sustain(1.0)),
        ];
        let mut sus_off = PianoEngine::new(&model).expect("engine");
        sus_off.prepare(rate, block);
        sus_off.set_pedal_noise_amount(0.0);
        let mut sus_on = PianoEngine::new(&model).expect("engine");
        sus_on.prepare(rate, block);
        sus_on.set_pedal_noise_amount(1.0);
        let s_off = render_with(&mut sus_off, block, 36_000, &sus_events, true);
        let s_on = render_with(&mut sus_on, block, 36_000, &sus_events, true);
        let tail_diff = s_off[0][24_000..]
            .iter()
            .zip(&s_on[0][24_000..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            tail_diff < 1e-6,
            "{name}: pedal noise altered string sustain tail: {tail_diff}"
        );
    }
}
