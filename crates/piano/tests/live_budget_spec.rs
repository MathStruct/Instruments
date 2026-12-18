//! Spec-driven tests for T-093 (T-087 D3): the T-024 dense-passage live CPU budget as a
//! checked desktop gate.
//!
//! The structural assertions — the default live quality is `Ultra` at a single rate,
//! `Reference` is unreachable from live indices, the bank resonator counts stay within their
//! ceilings, and the dense passage culls on the live tiers while `Reference` keeps every
//! mode — run in every `cargo nextest run`.
//!
//! The wall-clock budgets are `#[ignore]`d release tests (RTF and the warm first block are
//! release numbers of the exact T-024 workload, as `pi_passage.rs` measures it: 40 keys
//! evenly spread over MIDI 36..84, struck together with the sustain pedal down at velocity
//! 0.8, 10 s of audio, 64-sample blocks, best of 3 runs). Run them with:
//!
//! ```text
//! cargo test --release -p instruments-piano --test live_budget_spec -- --ignored
//! ```
//!
//! Written from the specification and the public API only, before the implementation exists:
//! this file has not been compiled or executed.
//!
//! Unlike the quality specs, these engines keep the attack knock and the mechanical noises:
//! the budget is the real workload.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{
    PhysicalModelData, PianoModel, QualityLevel, QualityProfile, QualitySettings, Settings,
};
use instruments_piano::model_file::PianoModelV8;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
/// Audio seconds of the dense passage (the wall-clock budgets).
const SECONDS: f64 = 10.0;
/// The dense pedalled passage of T-011 / T-024: 40 keys spread over C2..C6 (MIDI 36..84).
const PASSAGE_KEYS: usize = 40;
/// Seconds of decay the structural passage test renders.
const DECAY: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Measured,
    Physical,
    Uncoupled,
}

const KINDS: [Kind; 3] = [Kind::Measured, Kind::Physical, Kind::Uncoupled];

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn model(kind: Kind) -> &'static PianoModelV8 {
    match kind {
        Kind::Measured => {
            static M: OnceLock<PianoModelV8> = OnceLock::new();
            M.get_or_init(|| {
                PianoModelV8::load(&repo_dir("models/piano/salamander-c5/2026-12-18"))
                    .expect("committed measured model loads")
            })
        }
        Kind::Physical => {
            static M: OnceLock<PianoModelV8> = OnceLock::new();
            M.get_or_init(|| {
                PianoModelV8::load(&repo_dir("models/piano/salamander-c5-physical/2026-12-10"))
                    .expect("committed physical model loads")
            })
        }
        Kind::Uncoupled => {
            static M: OnceLock<PianoModelV8> = OnceLock::new();
            M.get_or_init(|| {
                PianoModelV8::load(&repo_dir(
                    "models/piano/salamander-c5-physical-uncoupled/2026-12-13",
                ))
                .expect("committed uncoupled model loads")
            })
        }
    }
}

/// The complete engine (attack and mechanical noises included: the real workload), prepared
/// at `settings`.
fn engine(kind: Kind, settings: Settings) -> PianoEngine {
    let mut e = match kind {
        Kind::Measured => {
            PianoEngine::from_model(PianoModel::new(model(kind)).expect("measured layout"))
        }
        _ => PianoEngine::from_physical(
            PhysicalModelData::new(model(kind)).expect("physical layout"),
        ),
    };
    e.prepare_with_settings(RATE, settings);
    e
}

fn with_level(level: QualityLevel) -> Settings {
    Settings {
        quality: QualitySettings {
            level,
            custom: QualityProfile::ULTRA,
        },
        ..Settings::default()
    }
}

/// The T-024 dense passage keys, as `pi_passage.rs` spreads them (round half to even).
fn passage_keys() -> Vec<u8> {
    (0..PASSAGE_KEYS)
        .map(|i| {
            (36.0 + i as f64 * (84.0 - 36.0) / (PASSAGE_KEYS - 1) as f64).round_ties_even() as u8
        })
        .collect()
}

/// Strikes the whole passage at once, pedal down, velocity 0.8.
fn strike(e: &mut PianoEngine) {
    e.reset();
    e.event(Event::Sustain(1.0));
    for &key in &passage_keys() {
        e.event(Event::NoteOn { key, velocity: 0.8 });
    }
}

/// Renders `seconds` of audio in 64-sample blocks.
fn run(e: &mut PianoEngine, seconds: f64) {
    let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for _ in 0..(seconds * RATE / BLOCK as f64).round() as usize {
        e.render(&mut left, &mut right);
    }
}

// -----------------------------------------------------------------------------------------
// Structural budget assertions (cargo nextest run)
// -----------------------------------------------------------------------------------------

#[test]
fn default_live_quality_is_ultra_at_single_rate() {
    let defaults = QualitySettings::default();
    assert_eq!(defaults.level, QualityLevel::Ultra);
    for kind in KINDS {
        let e = engine(kind, Settings::default());
        assert_eq!(e.effective_quality(), QualityProfile::ULTRA, "{kind:?}");
        assert_eq!(e.oversample_factor(), 1, "{kind:?}");
        assert_eq!(e.rate_factor(), 1, "{kind:?}");
        assert_eq!(e.engine_sample_rate(), RATE, "{kind:?}");
    }
}

#[test]
fn reference_is_unreachable_from_live_indices() {
    assert_eq!((QualityLevel::MIN, QualityLevel::MAX), (0, 4));
    for i in 0..=100 {
        assert_ne!(
            QualityLevel::from_index(i),
            QualityLevel::Reference,
            "live index {i} must never resolve to Reference"
        );
    }
    assert!(QualityLevel::Reference.is_offline_only());
    assert!(!QualityLevel::Ultra.is_offline_only());
}

#[test]
fn bank_resonators_stay_within_the_live_ceilings() {
    for (kind, ceiling) in [
        // 8,708 modes since T-109 (the low bass up to 5 kHz); 8,000 was the ceiling before
        (Kind::Measured, 8_750),
        (Kind::Physical, 16_500),
        // The committed v10 uncoupled bank has 6,430 modes at Ultra, including both polarisations.
        (Kind::Uncoupled, 6_430),
    ] {
        let e = engine(kind, with_level(QualityLevel::Ultra));
        let modes = e.total_bank_modes();
        eprintln!("{kind:?}: {modes} bank resonators at Ultra");
        assert!(
            modes <= ceiling,
            "{kind:?}: {modes} bank resonators exceed the {ceiling} ceiling"
        );
    }
}

#[test]
fn the_dense_passage_culls_on_live_tiers_and_never_at_reference() {
    for kind in KINDS {
        let measure = |level: QualityLevel| {
            let mut e = engine(kind, with_level(level));
            strike(&mut e);
            run(&mut e, 0.02);
            let struck = e.active_resonators();
            run(&mut e, DECAY);
            (struck, e.active_resonators())
        };
        let (struck_low, end_low) = measure(QualityLevel::Low);
        let (struck_ultra, end_ultra) = measure(QualityLevel::Ultra);
        let (struck_ref, end_ref) = measure(QualityLevel::Reference);
        eprintln!(
            "{kind:?}: Low {struck_low} -> {end_low}, Ultra {struck_ultra} -> {end_ultra}, \
             Reference {struck_ref} -> {end_ref} after {DECAY:.0} s"
        );
        assert!(struck_ultra > 0, "{kind:?}: nothing struck");
        assert!(
            end_ultra <= struck_ultra,
            "{kind:?}: Ultra's active resonators grew after the strike"
        );
        assert!(
            end_low < end_ultra,
            "{kind:?}: Low ({end_low}) must cull below Ultra ({end_ultra})"
        );
        assert_eq!(
            end_ref, struck_ref,
            "{kind:?}: Reference dropped modes from the passage"
        );
    }
}

// -----------------------------------------------------------------------------------------
// Release wall-clock budgets (cargo test --release ... -- --ignored)
// -----------------------------------------------------------------------------------------

/// The dense passage on one engine: the best-of-3 RTF and the warm block 0 in ms (the
/// slowest first block of the runs after the cold one), as `pi_passage.rs` measures it.
fn passage_budget(e: &mut PianoEngine) -> (f64, f64) {
    let blocks = (SECONDS * RATE / BLOCK as f64) as usize;
    let budget = BLOCK as f64 / RATE;
    let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let (mut best_rtf, mut warm_block0) = (f64::MAX, 0.0f64);
    for run in 0..3 {
        strike(e);
        let mut total = 0.0;
        for b in 0..blocks {
            let t = Instant::now();
            e.render(&mut left, &mut right);
            let dt = t.elapsed().as_secs_f64();
            if run > 0 && b == 0 {
                warm_block0 = warm_block0.max(dt);
            }
            total += dt;
        }
        best_rtf = best_rtf.min(total / (blocks as f64 * budget));
    }
    (best_rtf, 1e3 * warm_block0)
}

#[test]
#[ignore] // release wall-clock gate: cargo test --release -p instruments-piano --test live_budget_spec -- --ignored
fn measured_modal_live_budget_release() {
    let mut e = engine(Kind::Measured, Settings::default());
    e.set_threads(1).expect("workers");
    let (rtf, warm) = passage_budget(&mut e);
    eprintln!("measured-modal, 1 thread: RTF {rtf:.3}, warm block 0 {warm:.3} ms");
    assert!(rtf <= 0.25, "measured-modal 1-thread RTF {rtf:.3} > 0.25");
    assert!(
        warm <= 1.333,
        "measured-modal warm block 0 {warm:.3} ms > 1.333 ms"
    );
}

#[test]
#[ignore] // release wall-clock gate: cargo test --release -p instruments-piano --test live_budget_spec -- --ignored
fn physical_live_budget_release() {
    let mut e = engine(Kind::Physical, Settings::default());
    e.set_threads(1).expect("workers");
    let (rtf, _) = passage_budget(&mut e);
    eprintln!("physical, 1 thread: RTF {rtf:.3}");
    assert!(rtf <= 0.50, "physical 1-thread RTF {rtf:.3} > 0.50");

    e.set_threads(4).expect("workers");
    assert_eq!(e.threads(), 4);
    let (rtf, warm) = passage_budget(&mut e);
    eprintln!("physical, 4 threads: RTF {rtf:.3}, warm block 0 {warm:.3} ms");
    assert!(rtf <= 0.35, "physical 4-thread RTF {rtf:.3} > 0.35");
    assert!(
        warm <= 1.333,
        "physical 4-thread warm block 0 {warm:.3} ms > 1.333 ms"
    );
}

#[test]
#[ignore] // release wall-clock gate: cargo test --release -p instruments-piano --test live_budget_spec -- --ignored
fn uncoupled_live_budget_release() {
    let mut e = engine(Kind::Uncoupled, Settings::default());
    e.set_threads(1).expect("workers");
    let (rtf, warm) = passage_budget(&mut e);
    eprintln!("uncoupled, 1 thread: RTF {rtf:.3}, warm block 0 {warm:.3} ms");
    assert!(rtf <= 0.25, "uncoupled 1-thread RTF {rtf:.3} > 0.25");
    assert!(
        warm <= 1.333,
        "uncoupled warm block 0 {warm:.3} ms > 1.333 ms"
    );
}
