//! Spec-driven tests for T-093 (T-087 D1): the offline-only `Reference` quality tier.
//!
//! `QualityLevel::Reference` and `QualityProfile::REFERENCE` are unreachable from any live
//! index; the `PhysicalEngine` oversamples 2× below a 96 kHz host rate and decimates back,
//! keeps every mode active (no culling, deeper retirement), runs the full coupled Newton
//! hammer (ignoring v11 precomputed pulse tables), couples all sympathetic partials, radiates
//! the phantoms of all 88 keys, and swaps to `Reference` synchronously when the host goes
//! offline (`SettingsRequests::set_offline_sync`), allocating nothing on the audio thread.
//!
//! Written from the specification and the public API only, before the implementation exists:
//! this file has not been compiled or executed. Numerical margins the specification does not
//! fix (render lengths, the pulse-model comparison tolerance, the click factor, the phantom
//! and sympathetic residual thresholds) are choices of this file, mirroring `quality_spec.rs`.
//!
//! Most tests use the engines without the attack knock and mechanical noises: the quality
//! controls act on the strings' partials, and the noises would only blur the measurements.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::Event;
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{
    EngineRateCap, PhantomKeyCap, PhysicalModelData, PianoModel, QualityLevel, QualityProfile,
    QualitySettings, Settings, SettingsRequests, SympatheticRate,
};
use instruments_piano::model_file::PianoModelV8;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const RATE: f64 = 48_000.0;

type Stereo = [Vec<f32>; 2];

/// The 10-note chord of `pi_passage.rs`.
const CHORD: [u8; 10] = [36, 48, 52, 55, 60, 64, 67, 72, 76, 84];

// -----------------------------------------------------------------------------------------
// Models and engines
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Core {
    Measured,
    Physical,
}

const CORES: [Core; 2] = [Core::Measured, Core::Physical];

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn measured_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir("models/piano/salamander-c5/2026-12-18"))
            .expect("committed measured model loads")
    })
}

/// The coupled physical model (full Newton hammer contact, no precomputed pulses).
fn coupled_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir("models/piano/salamander-c5-physical/2026-12-10"))
            .expect("committed physical model loads")
    })
}

/// The v10 uncoupled physical model (no bridge feedback).
fn uncoupled_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir(
            "models/piano/salamander-c5-physical-uncoupled/2026-12-13",
        ))
        .expect("committed uncoupled model loads")
    })
}

/// The v11 physical model with precomputed hammer pulses.
fn pulse_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir(
            "models/piano/salamander-c5-physical-pulse/2026-12-14",
        ))
        .expect("committed pulse model loads")
    })
}

/// The core's strings (and soundboard) only: no knock and no mechanical noises.
fn bare(core: Core) -> PianoEngine {
    match core {
        Core::Measured => {
            let mut m = PianoModel::new(measured_model()).expect("measured layout");
            m.attack = None;
            m.noises = None;
            PianoEngine::from_model(m)
        }
        Core::Physical => physical_bare(coupled_model()),
    }
}

/// A bare physical engine for any physical model directory (coupled, uncoupled, pulse).
fn physical_bare(model: &'static PianoModelV8) -> PianoEngine {
    let mut m = PhysicalModelData::new(model).expect("physical layout");
    m.attack = None;
    m.noises = None;
    PianoEngine::from_physical(m)
}

/// A bare engine prepared (without a worker) at `rate` and `settings`.
fn engine(core: Core, rate: f64, settings: Settings) -> PianoEngine {
    let mut e = bare(core);
    e.prepare_with_settings(rate, settings);
    e
}

/// A bare physical engine from `model`, prepared at `rate` and `settings`.
fn physical_engine(model: &'static PianoModelV8, rate: f64, settings: Settings) -> PianoEngine {
    let mut e = physical_bare(model);
    e.prepare_with_settings(rate, settings);
    e
}

/// A bare engine activated (with its worker) at the settings `setup` requests.
fn activated(
    core: Core,
    rate: f64,
    setup: impl FnOnce(&SettingsRequests),
) -> (PianoEngine, Arc<SettingsRequests>) {
    let requests = Arc::new(SettingsRequests::default());
    setup(&requests);
    let mut e = bare(core);
    e.activate(rate, Arc::clone(&requests)).expect("activate");
    (e, requests)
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

fn with_reference() -> Settings {
    with_level(QualityLevel::Reference)
}

// -----------------------------------------------------------------------------------------
// Rendering
// -----------------------------------------------------------------------------------------

fn note_on(key: u8, midi_velocity: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: midi_velocity / 127.0,
    }
}

fn note_off(key: u8) -> Event {
    Event::NoteOff { key }
}

fn samples(rate: f64, seconds: f64) -> usize {
    (rate * seconds).round() as usize
}

/// Renders `len` samples in blocks of `block`, applying events (sorted by sample) exactly at
/// their samples, with `begin_block` once per block and `render_segment` per segment (the
/// plugin's way); everything on the "audio thread" runs with allocation forbidden.
fn render_with(e: &mut PianoEngine, block: usize, len: usize, events: &[(usize, Event)]) -> Stereo {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let mut next = 0;
    let mut pos = 0;
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        assert_no_alloc(|| {
            e.begin_block();
            while next < events.len() && events[next].0 < end {
                let at = events[next].0.max(start);
                e.render_segment(&mut left[start..at], &mut right[start..at]);
                e.event(events[next].1);
                start = at;
                next += 1;
            }
            e.render_segment(&mut left[start..end], &mut right[start..end]);
        });
        pos = end;
    }
    [left, right]
}

fn render(e: &mut PianoEngine, len: usize, events: &[(usize, Event)]) -> Stereo {
    render_with(e, 256, len, events)
}

fn append(into: &mut Stereo, more: &Stereo) {
    for c in 0..2 {
        into[c].extend_from_slice(&more[c]);
    }
}

/// Renders blocks of `block` samples, 2 ms apart, until `done` holds, for at most ten
/// seconds: waits for the worker's swap (the rendered audio is the swap's filler, not
/// measured).
fn render_until(
    e: &mut PianoEngine,
    block: usize,
    what: &str,
    done: impl Fn(&PianoEngine) -> bool,
) {
    let began = Instant::now();
    while !done(e) {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{what}: the swap never happened"
        );
        sleep(Duration::from_millis(2));
        render_with(e, block, block, &[]);
    }
}

// -----------------------------------------------------------------------------------------
// Measurements
// -----------------------------------------------------------------------------------------

fn peak(x: &Stereo) -> f32 {
    x.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

fn assert_finite(x: &Stereo, what: &str) {
    assert!(
        x.iter().flatten().all(|v| v.is_finite()),
        "{what}: non-finite sample"
    );
}

fn window(x: &Stereo, rate: f64, from_s: f64, to_s: f64) -> Stereo {
    let (a, b) = (samples(rate, from_s), samples(rate, to_s));
    [x[0][a..b].to_vec(), x[1][a..b].to_vec()]
}

fn rms(x: &Stereo, rate: f64, from_s: f64, to_s: f64) -> f64 {
    let w = window(x, rate, from_s, to_s);
    let sum: f64 = w.iter().flatten().map(|&v| f64::from(v).powi(2)).sum();
    (sum / (2 * w[0].len()) as f64).sqrt()
}

fn difference(a: &Stereo, b: &Stereo) -> Stereo {
    [0, 1].map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| x - y).collect())
}

/// Largest sample difference of the two, relative to the peak of `want`.
fn rel_error(got: &Stereo, want: &Stereo) -> f32 {
    assert_eq!(got[0].len(), want[0].len());
    let pk = peak(want);
    assert!(pk > 0.0, "reference is silent");
    peak(&difference(got, want)) / pk
}

fn assert_close(got: &Stereo, want: &Stereo, tolerance: f32, what: &str) {
    assert_finite(got, what);
    let err = rel_error(got, want);
    assert!(
        err <= tolerance,
        "{what}: relative error {err:e} > {tolerance:e}"
    );
}

/// Whether MIDI key `midi` is still sounding (the engine numbers keys from MIDI 21).
fn key_sounding(e: &PianoEngine, midi: u8) -> bool {
    e.key_states()
        .nth((midi - 21) as usize)
        .expect("a key state")
        .sounding
}

// -----------------------------------------------------------------------------------------
// 1. The offline-only level and profile
// -----------------------------------------------------------------------------------------

#[test]
fn reference_is_offline_only_and_unreachable_from_live_indices() {
    assert_eq!((QualityLevel::MIN, QualityLevel::MAX), (0, 4));
    assert_eq!(QualityLevel::Reference as usize, 5);
    assert_eq!(QualityLevel::from_index(5), QualityLevel::Custom);
    for i in 0..=100 {
        assert_ne!(
            QualityLevel::from_index(i),
            QualityLevel::Reference,
            "live index {i} must never resolve to Reference"
        );
    }
    assert!(QualityLevel::Reference.is_offline_only());
    for level in [
        QualityLevel::Ultra,
        QualityLevel::High,
        QualityLevel::Medium,
        QualityLevel::Low,
        QualityLevel::Custom,
    ] {
        assert!(!level.is_offline_only(), "{level:?} is offline-only");
    }

    // The live settings request clamps index 5 to Custom (the sanitized default custom
    // profile, Ultra); only an offline request reaches Reference.
    let (mut e, requests) = activated(Core::Physical, RATE, |r| r.set_quality_level(5));
    assert!(requests.refresh_sync(Duration::from_secs(60)));
    render(&mut e, 512, &[]);
    assert_ne!(
        e.effective_quality(),
        QualityProfile::REFERENCE,
        "the live quality request reached Reference"
    );
    assert_eq!(
        e.effective_quality(),
        QualityProfile::ULTRA,
        "index 5 must clamp to Custom (the sanitized default custom profile)"
    );

    assert!(requests.set_offline_sync(true, Duration::from_secs(60)));
    render_until(&mut e, 64, "offline Reference", |e| {
        e.effective_quality() == QualityProfile::REFERENCE
    });
    assert_eq!(e.effective_quality(), QualityProfile::REFERENCE);
    assert!(requests.set_offline_sync(false, Duration::from_secs(60)));
    render_until(&mut e, 64, "back to real time", |e| {
        e.effective_quality() != QualityProfile::REFERENCE
    });
    assert_eq!(e.effective_quality(), QualityProfile::ULTRA);
}

#[test]
fn reference_profile_matches_the_specification() {
    let r = QualityProfile::REFERENCE;
    assert_eq!(r.partial_fmax_hz, 20_000.0);
    assert_eq!(r.cull_db, -100.0);
    assert_eq!(
        (
            r.separate_string_partials,
            r.second_polarisation_partials,
            r.sympathetic_partials
        ),
        (64, 64, 64)
    );
    assert_eq!(r.sympathetic_fmax_hz, 20_000.0);
    assert_eq!(r.sympathetic_rate, SympatheticRate::Full);
    assert_eq!(r.phantom_max_key, PhantomKeyCap::C4);
    assert_eq!(r.engine_rate_cap, EngineRateCap::Off);
    assert!(!r.adaptive_quality);
    assert_eq!(r.oversample, 2);
    assert!(r.disable_culling);
    assert!(r.reference_mode);
    assert!(r.is_reference());
    assert!(!QualityProfile::ULTRA.is_reference());
    // The cap field stays at its live default; `reference_mode` lifts it to all 88 keys.
    assert_eq!(r.phantom_max_key.max_midi(), Some(60));

    // 2× physical oversampling up to a 96 kHz host (1 % slack), 1× above it.
    for host in [44_100.0, 48_000.0, 96_000.0, 96_960.0] {
        assert_eq!(r.physical_oversample_for(host), 2, "{host} Hz host");
    }
    for host in [100_000.0, 192_000.0, 384_000.0] {
        assert_eq!(r.physical_oversample_for(host), 1, "{host} Hz host");
    }
    // The live profiles never oversample.
    for profile in [
        QualityProfile::ULTRA,
        QualityProfile::HIGH,
        QualityProfile::MEDIUM,
        QualityProfile::LOW,
    ] {
        for host in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            assert_eq!(
                profile.physical_oversample_for(host),
                1,
                "{host} Hz host on a live profile"
            );
        }
    }
}

#[test]
fn sanitized_strips_the_offline_only_fields() {
    let live = QualityProfile::REFERENCE.sanitized();
    assert_eq!(live.oversample, 1);
    assert!(live.disable_culling);
    assert!(!live.reference_mode);
    assert!(!live.is_reference());
    assert!(live.sympathetic_partials <= 16);
    assert!(live.sympathetic_fmax_hz <= 4000.0);

    // Default Ultra keeps culling on through `sanitized()`.
    assert!(!QualityProfile::ULTRA.sanitized().disable_culling);

    // A Custom profile cannot smuggle offline-only values past `sanitized()`, while
    // `disable_culling` is allowed through at 1× rate (T-114).
    let smuggled = QualityProfile {
        oversample: 2,
        disable_culling: true,
        adaptive_quality: true,
        reference_mode: true,
        sympathetic_partials: 64,
        sympathetic_fmax_hz: 20_000.0,
        ..QualityProfile::ULTRA
    };
    let live = smuggled.sanitized();
    assert_eq!(live.oversample, 1);
    assert!(live.disable_culling);
    assert!(!live.adaptive_quality);
    assert!(!live.reference_mode);
    assert!(!live.is_reference());
    assert!(live.sympathetic_partials <= 16);
    assert!(live.sympathetic_fmax_hz <= 4000.0);

    // `resolve` applies the same clamps to a live Custom level.
    let q = QualitySettings {
        level: QualityLevel::Custom,
        custom: smuggled,
    };
    assert_eq!(q.resolve(false), smuggled.sanitized());
}

#[test]
fn offline_resolution_is_reference_for_every_live_level() {
    for level in [
        QualityLevel::Ultra,
        QualityLevel::High,
        QualityLevel::Medium,
        QualityLevel::Low,
        QualityLevel::Custom,
    ] {
        let q = QualitySettings {
            level,
            custom: QualityProfile::LOW,
        };
        assert_eq!(
            q.resolve(true),
            QualityProfile::REFERENCE,
            "{level:?} offline must render at Reference"
        );
    }
    // Reference itself resolves to Reference even in real time; it is just unreachable live.
    let q = QualitySettings {
        level: QualityLevel::Reference,
        custom: QualityProfile::LOW,
    };
    assert_eq!(q.resolve(false), QualityProfile::REFERENCE);
}

// -----------------------------------------------------------------------------------------
// 2. Oversampling
// -----------------------------------------------------------------------------------------

#[test]
fn physical_reference_oversamples_below_96_khz_and_measured_never_does() {
    for (host, factor, engine_rate) in [
        (44_100.0, 2, 88_200.0),
        (48_000.0, 2, 96_000.0),
        (96_000.0, 2, 192_000.0),
        (192_000.0, 1, 192_000.0),
    ] {
        let e = engine(Core::Physical, host, with_reference());
        assert_eq!(e.host_sample_rate(), host);
        assert_eq!(e.oversample_factor(), factor, "{host} Hz host");
        assert_eq!(e.engine_sample_rate(), engine_rate, "{host} Hz host");
    }
    // MeasuredCore never oversamples, even at Reference, and reports zero latency.
    for host in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let e = engine(Core::Measured, host, with_reference());
        assert_eq!(e.oversample_factor(), 1, "{host} Hz host");
        assert_eq!(e.engine_sample_rate(), host, "{host} Hz host");
        assert_eq!(e.latency_samples(), 0, "{host} Hz measured");
    }
    // Physical Reference reports exact integer decimator latency iff oversampled (review M1).
    for (host, want_latency) in [
        (
            44_100.0,
            instruments_dsp::resample::Decimator::LATENCY_HOST_SAMPLES,
        ),
        (
            48_000.0,
            instruments_dsp::resample::Decimator::LATENCY_HOST_SAMPLES,
        ),
        (
            96_000.0,
            instruments_dsp::resample::Decimator::LATENCY_HOST_SAMPLES,
        ),
        (192_000.0, 0),
    ] {
        let e = engine(Core::Physical, host, with_reference());
        assert_eq!(
            e.latency_samples(),
            want_latency,
            "{host} Hz physical Reference"
        );
    }
    // The live tiers stay at the host rate with zero latency.
    let e = engine(Core::Physical, RATE, with_level(QualityLevel::Ultra));
    assert_eq!(e.oversample_factor(), 1);
    assert_eq!(e.engine_sample_rate(), RATE);
    assert_eq!(e.latency_samples(), 0);
}

#[test]
fn physical_reference_matches_across_block_sizes() {
    // A chord under sustain and soft pedal with odd-offset mid-block events (review L4e):
    // the strike, the contact window and the decimated tail must not depend on how the host
    // slices its blocks.
    let len = samples(RATE, 0.2);
    let mut events = vec![(0, Event::Sustain(1.0)), (0, Event::Soft(1.0))];
    for (i, &key) in CHORD.iter().enumerate() {
        let sample = match i {
            0..=4 => 0,
            5 => 7,
            6 => 13,
            7 => 517,
            _ => 1029,
        };
        events.push((sample, note_on(key, 100.0)));
    }
    events.sort_by_key(|(s, _)| *s);
    let run = |block: usize| {
        let mut e = physical_engine(coupled_model(), RATE, with_reference());
        let out = render_with(&mut e, block, len, &events);
        assert!(peak(&out) > 0.0, "block {block}: silent");
        out
    };
    let want = run(64);
    for block in [1usize, 7, 13, 513] {
        let got = run(block);
        assert_close(&got, &want, 1e-4, &format!("Reference, block {block}"));
    }
}

// -----------------------------------------------------------------------------------------
// 3. Passivity, culling and tails
// -----------------------------------------------------------------------------------------

#[test]
fn physical_reference_is_unconditionally_passive() {
    let mut e = physical_engine(coupled_model(), RATE, with_reference());
    let mut events = vec![(0, Event::Sustain(1.0))];
    for &key in &CHORD {
        events.push((0, note_on(key, 127.0)));
    }
    // Hammer release: pedal up and every key off right after the attack.
    events.push((samples(RATE, 0.05), Event::Sustain(0.0)));
    for &key in &CHORD {
        events.push((samples(RATE, 0.05), note_off(key)));
    }
    let out = render(&mut e, samples(RATE, 1.5), &events);
    assert_finite(&out, "forte chord and release at Reference");
    assert!(peak(&out) > 0.0, "silent");
    assert!(peak(&out) < 10.0, "unbounded");
    // after the release the energy only decays: no blow-up, no growth
    let early = rms(&out, RATE, 0.05, 0.3);
    let late = rms(&out, RATE, 1.2, 1.5);
    assert!(late < early, "the released chord gained energy");
}

/// Strikes C3 forte with sustain and measures the active resonator counts over 5 s.
/// Disable sympathy because the coupled model at Ultra protects its entire undamped span
/// while the bridge rings. This isolates trailing-chunk culling on the struck key.
fn culling_run(core: Core, level: QualityLevel) -> (usize, Vec<usize>, Stereo) {
    let mut e = engine(core, RATE, with_level(level));
    e.set_sympathetic_amount(0.0);
    let mut out = render(
        &mut e,
        samples(RATE, 0.02),
        &[(0, Event::Sustain(1.0)), (0, note_on(48, 110.0))],
    );
    let start = e.active_resonators();
    let mut counts = Vec::new();
    for _ in 0..10 {
        let more = render(&mut e, samples(RATE, 0.5), &[]);
        append(&mut out, &more);
        counts.push(e.active_resonators());
    }
    (start, counts, out)
}

#[test]
fn reference_does_not_cull_decayed_partials() {
    for core in CORES {
        let (start_u, ultra, _) = culling_run(core, QualityLevel::Ultra);
        let (start_r, reference, out) = culling_run(core, QualityLevel::Reference);
        eprintln!("{core:?}: Ultra {start_u} -> {ultra:?}, Reference {start_r} -> {reference:?}");
        assert!(start_r > 0, "{core:?}: nothing active at Reference");
        assert!(
            ultra.windows(2).all(|w| w[0] >= w[1]),
            "{core:?}: Ultra's active count grew without a strike {ultra:?}"
        );
        assert!(
            *ultra.last().unwrap() < start_u,
            "{core:?}: Ultra culled nothing in 5 s"
        );
        assert!(
            reference.iter().all(|&c| c == start_r),
            "{core:?}: Reference dropped modes from the active bank {reference:?}"
        );
        // the uncapped, uncull'd tail still decays: no blow-up
        assert_finite(&out, &format!("{core:?} Reference tail"));
        let early = rms(&out, RATE, 0.0, 0.5);
        let late = rms(&out, RATE, 4.5, 5.0);
        assert!(late < early, "{core:?}: the Reference tail gained energy");
    }
}

#[test]
fn custom_disable_culling_keeps_all_partials_at_1x_rate() {
    let settings = Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                disable_culling: true,
                ..QualityProfile::ULTRA
            },
        },
        ..Settings::default()
    };
    for core in CORES {
        let (start_u, ultra, _) = culling_run(core, QualityLevel::Ultra);
        let mut e = engine(core, RATE, settings);
        assert!(e.effective_quality().disable_culling);
        assert_eq!(e.oversample_factor(), 1);
        assert_eq!(e.latency_samples(), 0);
        assert!(!e.effective_quality().is_reference());
        e.set_sympathetic_amount(0.0);
        let mut out = render(
            &mut e,
            samples(RATE, 0.02),
            &[(0, Event::Sustain(1.0)), (0, note_on(48, 110.0))],
        );
        let start = e.active_resonators();
        assert_eq!(start, start_u, "{core:?}: 1x bank size should match Ultra");
        let mut counts = Vec::new();
        for _ in 0..10 {
            let more = render(&mut e, samples(RATE, 0.5), &[]);
            append(&mut out, &more);
            counts.push(e.active_resonators());
        }
        assert!(
            *ultra.last().unwrap() < start_u,
            "{core:?}: Ultra culled nothing in 5 s"
        );
        assert!(
            counts.iter().all(|&c| c == start),
            "{core:?}: Custom disable_culling dropped modes {counts:?}"
        );
        assert_finite(&out, &format!("{core:?} Custom disable_culling tail"));
    }
}

#[test]
fn reference_retires_its_tail_deeper_than_ultra() {
    // A soft decaying note: the live tiers retire it at their activity thresholds (1e-8 on
    // the physical core, the measured core's ACTIVITY_THRESHOLD); Reference retires at
    // 1e-12 / 1e-9, so its tail outlives Ultra's — never the other way round.
    for core in CORES {
        let run = |level: QualityLevel| -> Vec<bool> {
            let mut e = engine(core, RATE, with_level(level));
            render(
                &mut e,
                samples(RATE, 0.02),
                &[(0, Event::Sustain(1.0)), (0, note_on(76, 8.0))],
            );
            (0..6)
                .map(|_| {
                    render(&mut e, samples(RATE, 0.5), &[]);
                    key_sounding(&e, 76)
                })
                .collect()
        };
        let ultra = run(QualityLevel::Ultra);
        let reference = run(QualityLevel::Reference);
        eprintln!("{core:?}: sounding per 0.5 s, Ultra {ultra:?}, Reference {reference:?}");
        for (u, r) in ultra.iter().zip(&reference) {
            assert!(!u || *r, "{core:?}: Ultra's tail outlived Reference's");
        }
        assert!(
            *reference.last().unwrap(),
            "{core:?}: Reference retired the tail too early"
        );
    }
}

// -----------------------------------------------------------------------------------------
// 4. The full coupled Newton hammer
// -----------------------------------------------------------------------------------------

#[test]
fn reference_ignores_the_v11_pulse_table() {
    // A soft-pedal restrike: at Ultra the pulse model replays its prescribed hammer pulses,
    // at Reference it ignores the table and runs the full coupled Newton contact — which
    // must match the non-pulse coupled model rendering the same passage at Reference. (The
    // 1e-3 margin is a choice of this file: the two model files share their fitted
    // parameters, so any real difference in the contact path shows up far above it.)
    let len = samples(RATE, 0.4);
    let events = vec![
        (0, Event::Soft(1.0)),
        (0, note_on(48, 100.0)),
        (samples(RATE, 0.15), note_off(48)),
        (samples(RATE, 0.2), note_on(48, 100.0)),
    ];
    let coupled = render_with(
        &mut physical_engine(coupled_model(), RATE, with_reference()),
        64,
        len,
        &events,
    );
    let pulse = render_with(
        &mut physical_engine(pulse_model(), RATE, with_reference()),
        64,
        len,
        &events,
    );
    assert_finite(&pulse, "pulse model at Reference");
    assert!(peak(&pulse) > 0.0, "the restrike is silent");
    assert_close(&pulse, &coupled, 1e-3, "the pulse model at Reference");

    // Review L3: discriminate pulse vs coupled Newton — at Ultra the prescribed pulse table
    // cannot respond to soft pedal or moving strings, so the two models must differ clearly
    // on the same restrike while matching at Reference.
    let live_pulse = render_with(
        &mut physical_engine(pulse_model(), RATE, with_level(QualityLevel::Ultra)),
        64,
        len,
        &events,
    );
    let live_coupled = render_with(
        &mut physical_engine(coupled_model(), RATE, with_level(QualityLevel::Ultra)),
        64,
        len,
        &events,
    );
    assert_finite(&live_pulse, "pulse model at Ultra");
    assert!(peak(&live_pulse) > 0.0, "the live restrike is silent");
    let live_err = rel_error(&live_pulse, &live_coupled);
    assert!(
        live_err > 1e-2,
        "Ultra pulse and coupled models did not diverge on soft-pedal restrike ({live_err:e})"
    );
}

// -----------------------------------------------------------------------------------------
// 5. Phantoms and sympathetic resonance
// -----------------------------------------------------------------------------------------

#[test]
fn reference_radiates_phantoms_above_the_live_cap() {
    // C5 (MIDI 72, key index 51) sits above the live PhantomKeyCap::C4 (MIDI 60). Install
    // valid phantom modes on C5 (copied from A0) so the model actually has phantoms there:
    // on every live tier they are suppressed by the C4 cap, and at Reference they radiate.
    let run = |level: QualityLevel, amount: f32| {
        let mut m = PhysicalModelData::new(coupled_model()).expect("physical layout");
        m.attack = None;
        m.noises = None;
        if let Some(ph) = m.phantom.as_mut() {
            let bass = ph.keys[0].clone();
            assert!(!bass.is_empty(), "coupled model must carry bass phantoms");
            ph.keys[72 - 21] = bass;
        }
        let mut e = PianoEngine::from_physical(m);
        e.prepare_with_settings(RATE, with_level(level));
        e.set_phantom_amount(amount);
        render(&mut e, samples(RATE, 0.3), &[(0, note_on(72, 127.0))])
    };
    // Ultra: the cap suppresses the C5 phantom, so the amount changes nothing.
    let with = run(QualityLevel::Ultra, 1.0);
    let without = run(QualityLevel::Ultra, 0.0);
    assert_finite(&with, "phantom at Ultra");
    let err = rel_error(&with, &without);
    assert!(
        err <= 1e-6,
        "Ultra radiates the C5 phantom (rel error {err:e})"
    );

    // Reference: all 88 keys' phantoms are enabled, so it radiates.
    let with = run(QualityLevel::Reference, 1.0);
    let without = run(QualityLevel::Reference, 0.0);
    assert_finite(&with, "phantom at Reference");
    assert!(peak(&with) > 0.0, "the C5 strike is silent");
    let err = rel_error(&with, &without);
    assert!(
        err > 1e-6,
        "Reference suppresses the C5 phantom (rel error {err:e})"
    );
}

#[test]
fn reference_couples_all_sympathetic_partials() {
    // C4 pressed softly (held, not released) before C3 is struck and released, pedal down,
    // as `quality_spec.rs` drives sympathy: at Reference every partial and frequency
    // participates, so the unstruck undamped keys must resonate.
    let events = vec![
        (0, Event::Sustain(1.0)),
        (0, note_on(60, 1.0)),
        (samples(RATE, 0.04), note_on(48, 110.0)),
        (samples(RATE, 0.3), note_off(48)),
    ];
    for core in CORES {
        let run = |level: QualityLevel, amount: f32| {
            let mut e = engine(core, RATE, with_level(level));
            e.observe_block_load(0.0, (64.0 / RATE) as f32);
            e.set_sympathetic_amount(amount);
            render_with(&mut e, 256, samples(RATE, 0.8), &events)
        };
        let on = run(QualityLevel::Reference, 1.0);
        let off = run(QualityLevel::Reference, 0.0);
        assert_finite(&on, &format!("{core:?} Reference sympathetic"));
        assert!(peak(&on) > 0.0, "{core:?}: silent");
        let res = peak(&difference(&on, &off));
        assert!(
            res > 1e-5 * peak(&on),
            "{core:?}: no sympathetic resonance at Reference ({res:e})"
        );

        // Unstruck undamped keys resonate: active resonator count at Reference is at least
        // as large as at Ultra (and strictly larger than the single struck key's modes).
        let mut e = engine(core, RATE, with_reference());
        render_with(&mut e, 256, samples(RATE, 0.8), &events);
        let active_ref = e.active_resonators();
        let mut e = engine(core, RATE, with_level(QualityLevel::Ultra));
        render_with(&mut e, 256, samples(RATE, 0.8), &events);
        let active_ultra = e.active_resonators();
        eprintln!("{core:?}: {active_ref} active resonators at Reference, {active_ultra} at Ultra");
        assert!(
            active_ref >= active_ultra && active_ref > 0,
            "{core:?}: Reference coupled fewer resonators ({active_ref}) than Ultra ({active_ultra})"
        );
    }
}

// -----------------------------------------------------------------------------------------
// 6. The uncoupled model and extreme inputs
// -----------------------------------------------------------------------------------------

#[test]
fn uncoupled_physical_renders_finite_at_reference() {
    let mut e = physical_engine(uncoupled_model(), RATE, with_reference());
    assert_eq!(e.oversample_factor(), 2);
    assert_eq!(e.engine_sample_rate(), 96_000.0);
    let out = render(
        &mut e,
        samples(RATE, 0.3),
        &[
            (0, Event::Sustain(1.0)),
            (0, note_on(60, 100.0)),
            (0, note_on(72, 90.0)),
        ],
    );
    assert_finite(&out, "uncoupled at Reference");
    assert!(peak(&out) > 0.0, "silent");
    assert!(peak(&out) < 10.0, "unbounded");
    // no culling: the whole bank stays active while the notes decay
    let start = e.active_resonators();
    render(&mut e, samples(RATE, 1.0), &[]);
    assert_eq!(
        e.active_resonators(),
        start,
        "the uncoupled bank was culled at Reference"
    );
}

#[test]
fn reference_render_allocates_nothing() {
    // `render_with` runs every block under `assert_no_alloc`; a sounding, finite render is
    // the proof for both cores (the MeasuredCore at its 1× rate, the PhysicalEngine through
    // its 2× oversampling and the decimator).
    for core in CORES {
        let mut e = engine(core, RATE, with_reference());
        let out = render(
            &mut e,
            samples(RATE, 0.2),
            &[(0, Event::Sustain(1.0)), (0, note_on(60, 100.0))],
        );
        assert_finite(&out, &format!("{core:?} at Reference"));
        assert!(peak(&out) > 0.0, "{core:?}: silent");
    }
}

#[test]
fn extreme_inputs_stay_finite_at_reference() {
    let mut e = physical_engine(coupled_model(), RATE, with_reference());
    let len = samples(RATE, 0.3);
    let mut events = vec![
        (0, Event::Sustain(1.0)),
        (0, note_on(60, 0.0)),
        (
            0,
            Event::NoteOn {
                key: 60,
                velocity: f32::NAN,
            },
        ),
        (0, note_on(200, 100.0)),
        (0, note_on(5, 100.0)),
        (0, note_off(200)),
    ];
    for &key in &CHORD {
        // 10 keys at once: the 16 Gauss-Seidel contact sweeps must converge
        events.push((0, note_on(key, 127.0)));
    }
    let out = render_with(&mut e, 64, len, &events);
    assert_finite(&out, "extreme inputs at Reference");
    assert!(peak(&out) > 0.0, "the chord must still sound");
    assert!(peak(&out) < 10.0, "unbounded");
    let empty = render_with(&mut e, 64, len, &[]);
    assert_finite(&empty, "an empty render");
}

// -----------------------------------------------------------------------------------------
// 7. The live Realtime <-> Offline swap
// -----------------------------------------------------------------------------------------

#[test]
fn offline_sync_swaps_the_physical_engine_to_reference_and_back() {
    const BLOCK: usize = 64;
    for (host, low_rate, offline_rate) in [
        (48_000.0, 48_000.0, 96_000.0),
        (96_000.0, 48_000.0, 192_000.0),
    ] {
        let (mut e, requests) = activated(Core::Physical, host, |r| {
            r.set_quality_level(QualityLevel::Low as usize);
        });
        render_until(&mut e, BLOCK, "Low", |e| {
            e.effective_quality() == QualityProfile::LOW
        });
        assert_eq!(e.host_sample_rate(), host);
        assert_eq!(e.oversample_factor(), 1);
        assert_eq!(e.engine_sample_rate(), low_rate);

        // Strike while sounding, then switch to offline Reference: layout/rate swap stays
        // finite, bounded, zero-alloc, and subsequent offline strikes sound at Reference.
        let strike = render_with(
            &mut e,
            BLOCK,
            samples(host, 0.1),
            &[(0, note_on(60, 100.0))],
        );
        assert!(peak(&strike) > 0.0, "{host} Hz: the strike is silent");

        assert!(requests.set_offline_sync(true, Duration::from_secs(60)));
        render_until(&mut e, BLOCK, "offline Reference", |e| {
            e.effective_quality() == QualityProfile::REFERENCE
        });
        assert_eq!(e.effective_quality(), QualityProfile::REFERENCE);
        assert_eq!(e.oversample_factor(), 2, "{host} Hz host");
        assert_eq!(e.engine_sample_rate(), offline_rate, "{host} Hz host");
        assert_eq!(
            e.adaptive_boost_db(),
            0.0,
            "{host} Hz: adaptive quality must stay off at Reference"
        );
        let after = render_with(
            &mut e,
            BLOCK,
            samples(host, 0.08),
            &[(0, note_on(64, 100.0))],
        );
        assert_finite(&after, "the offline swap");
        assert!(peak(&after) > 0.0, "{host} Hz: offline strike silent");
        assert!(peak(&after) < 10.0, "{host} Hz: offline strike unbounded");

        // Back to real time: Low again, at Low's capped engine rate.
        assert!(requests.set_offline_sync(false, Duration::from_secs(60)));
        render_until(&mut e, BLOCK, "real-time Low", |e| {
            e.effective_quality() == QualityProfile::LOW
        });
        assert_eq!(e.effective_quality(), QualityProfile::LOW);
        assert_eq!(e.oversample_factor(), 1);
        assert_eq!(e.engine_sample_rate(), low_rate);
        let back = render_with(
            &mut e,
            BLOCK,
            samples(host, 0.05),
            &[(0, note_on(67, 100.0))],
        );
        assert_finite(&back, "back to real time");
        assert!(peak(&back) > 0.0, "{host} Hz: real-time strike silent");
        assert!(peak(&back) < 10.0, "unbounded after the round trip");
    }
}
