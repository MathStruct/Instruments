//! Spec-driven tests of T-029 (quality levels and cost settings) in the piano engine, on both
//! cores: the measured-modal model (`salamander-c5/2026-12-18`) and the physical model
//! (`salamander-c5-physical/2026-12-10`).
//!
//! Written from the specification and the public API only, before the implementation exists:
//! this file has not been compiled or executed. Numerical margins the specification does not fix
//! (dB ratios, measurement windows, the worker's latency bound, the click factor) are choices of
//! this file. Where the specification leaves a behaviour open, the choice is stated at the test.
//!
//! Most tests use the engines without the attack knock and mechanical noises: the quality
//! controls act on the strings' partials, and the noises would only blur the measurements.

use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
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

// ---------------------------------------------------------------------------------------------
// Models and engines
// ---------------------------------------------------------------------------------------------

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

fn physical_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir("models/piano/salamander-c5-physical/2026-12-10"))
            .expect("committed physical model loads")
    })
}

/// The core's strings (and soundboard) only: no knock and no mechanical noises; prepared at
/// default settings.
fn bare(core: Core) -> PianoEngine {
    match core {
        Core::Measured => {
            let mut m = PianoModel::new(measured_model()).expect("measured layout");
            m.attack = None;
            m.noises = None;
            PianoEngine::from_model(m)
        }
        Core::Physical => {
            let mut m = PhysicalModelData::new(physical_model()).expect("physical layout");
            m.attack = None;
            m.noises = None;
            PianoEngine::from_physical(m)
        }
    }
}

/// A bare engine prepared (without a worker) at `rate` and `settings`.
fn engine(core: Core, rate: f64, settings: Settings) -> PianoEngine {
    let mut e = bare(core);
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

fn with_custom(custom: QualityProfile) -> Settings {
    Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom,
        },
        ..Settings::default()
    }
}

/// Ultra with `edit` applied, as a `Custom` profile.
fn ultra_with(edit: impl FnOnce(&mut QualityProfile)) -> QualityProfile {
    let mut p = QualityProfile::ULTRA;
    edit(&mut p);
    p
}

// ---------------------------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------------------------
// Measurements
// ---------------------------------------------------------------------------------------------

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

fn max_step(x: &Stereo) -> f32 {
    x.iter()
        .flat_map(|ch| ch.windows(2).map(|w| (w[1] - w[0]).abs()))
        .fold(0.0, f32::max)
}

fn db(ratio: f64) -> f64 {
    10.0 * ratio.log10()
}

fn hann(x: &[f32]) -> Vec<f64> {
    let n = x.len() as f64;
    x.iter()
        .enumerate()
        .map(|(i, &v)| f64::from(v) * (0.5 - 0.5 * (2.0 * PI * i as f64 / n).cos()))
        .collect()
}

/// Goertzel: magnitude of the (already windowed) signal at `hz`.
fn magnitude(x: &[f64], rate: f64, hz: f64) -> f64 {
    let k = 2.0 * (2.0 * PI * hz / rate).cos();
    let (mut s1, mut s2) = (0.0, 0.0);
    for &v in x {
        let s0 = v + k * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    (s1 * s1 + s2 * s2 - k * s1 * s2).max(0.0).sqrt()
}

/// Frequency of the strongest spectral peak within `range` cents of `centre` Hz.
fn peak_hz(x: &[f32], rate: f64, centre: f64, range: i32) -> f64 {
    let w = hann(x);
    let at = |cents: f64| magnitude(&w, rate, centre * 2f64.powf(cents / 1200.0));
    let best = (-range..=range)
        .map(|c| (f64::from(c), at(f64::from(c))))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .expect("non-empty search range")
        .0;
    let (mut lo, mut hi) = (best - 1.0, best + 1.0);
    for _ in 0..30 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if at(a) < at(b) {
            lo = a;
        } else {
            hi = b;
        }
    }
    centre * 2f64.powf(0.5 * (lo + hi) / 1200.0)
}

fn cents(from_hz: f64, to_hz: f64) -> f64 {
    1200.0 * (to_hz / from_hz).log2()
}

/// In-place radix-2 FFT; the length is a power of two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    assert!(n.is_power_of_two());
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (ang * k as f64).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Energy of both channels' Hann-windowed spectra (8192 samples from `from_s`) between `lo_hz`
/// and `hi_hz`.
fn band_energy(x: &Stereo, rate: f64, from_s: f64, lo_hz: f64, hi_hz: f64) -> f64 {
    const N: usize = 8192;
    let a = samples(rate, from_s);
    let mut total = 0.0;
    for ch in x {
        let mut re = hann(&ch[a..a + N]);
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        for bin in 0..N / 2 {
            let hz = bin as f64 * rate / N as f64;
            if hz >= lo_hz && hz < hi_hz {
                total += re[bin] * re[bin] + im[bin] * im[bin];
            }
        }
    }
    total
}

/// Renders blocks of `block` samples (appended to `heard`), 2 ms apart, until `done` holds, for
/// at most two seconds: waits for the worker's swap.
fn render_until(
    e: &mut PianoEngine,
    block: usize,
    heard: &mut Stereo,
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
        let got = render_with(e, block, block, &[]);
        append(heard, &got);
    }
}

// ---------------------------------------------------------------------------------------------
// 1. Profiles, indices and clamping
// ---------------------------------------------------------------------------------------------

#[test]
fn preset_table_matches_the_specification() {
    let u = QualityProfile::ULTRA;
    assert_eq!(u.partial_fmax_hz, 20_000.0);
    assert_eq!(u.cull_db, -100.0);
    assert_eq!(
        (
            u.separate_string_partials,
            u.second_polarisation_partials,
            u.sympathetic_partials
        ),
        (64, 64, 16)
    );
    assert_eq!(u.sympathetic_fmax_hz, 4000.0);
    assert_eq!(u.sympathetic_rate, SympatheticRate::Full);
    assert_eq!(u.phantom_max_key, PhantomKeyCap::C4);
    assert_eq!(u.engine_rate_cap, EngineRateCap::Off);
    assert!(!u.adaptive_quality);
    assert!(u.is_fmax_uncapped());

    let h = QualityProfile::HIGH;
    assert_eq!((h.partial_fmax_hz, h.cull_db), (10_000.0, -90.0));
    assert_eq!(
        (
            h.separate_string_partials,
            h.second_polarisation_partials,
            h.sympathetic_partials
        ),
        (24, 16, 8)
    );
    assert_eq!(h.sympathetic_fmax_hz, 2000.0);
    assert_eq!(h.sympathetic_rate, SympatheticRate::Full);
    assert_eq!(h.phantom_max_key, PhantomKeyCap::C3);
    assert_eq!(h.engine_rate_cap, EngineRateCap::Hz96000);
    assert!(h.adaptive_quality);
    assert!(!h.is_fmax_uncapped());

    let m = QualityProfile::MEDIUM;
    assert_eq!((m.partial_fmax_hz, m.cull_db), (6000.0, -75.0));
    assert_eq!(
        (
            m.separate_string_partials,
            m.second_polarisation_partials,
            m.sympathetic_partials
        ),
        (12, 8, 4)
    );
    assert_eq!(m.sympathetic_fmax_hz, 1000.0);
    assert_eq!(m.sympathetic_rate, SympatheticRate::Quarter);
    assert_eq!(m.phantom_max_key, PhantomKeyCap::A1);
    assert_eq!(m.engine_rate_cap, EngineRateCap::Hz48000);
    assert!(m.adaptive_quality);

    let l = QualityProfile::LOW;
    assert_eq!((l.partial_fmax_hz, l.cull_db), (4000.0, -60.0));
    assert_eq!(
        (
            l.separate_string_partials,
            l.second_polarisation_partials,
            l.sympathetic_partials
        ),
        (4, 0, 0)
    );
    assert_eq!(l.sympathetic_fmax_hz, 1000.0);
    assert_eq!(l.sympathetic_rate, SympatheticRate::Full);
    assert_eq!(l.phantom_max_key, PhantomKeyCap::Off);
    assert_eq!(l.engine_rate_cap, EngineRateCap::Hz48000);
    assert!(l.adaptive_quality);

    // every preset stays inside the Custom ranges
    for p in [u, h, m, l] {
        assert!(
            (QualityProfile::FMAX_MIN_HZ..=QualityProfile::FMAX_MAX_HZ)
                .contains(&p.partial_fmax_hz)
        );
        assert!((QualityProfile::CULL_MIN_DB..=QualityProfile::CULL_MAX_DB).contains(&p.cull_db));
        assert!(p.separate_string_partials <= QualityProfile::PARTIALS_MAX);
        assert!(p.second_polarisation_partials <= QualityProfile::PARTIALS_MAX);
        assert!(p.sympathetic_partials <= QualityProfile::SYMP_PARTIALS_MAX);
        assert!(
            (QualityProfile::SYMP_FMAX_MIN_HZ..=QualityProfile::SYMP_FMAX_MAX_HZ)
                .contains(&p.sympathetic_fmax_hz)
        );
    }
}

#[test]
fn defaults_are_ultra() {
    assert_eq!(QualityLevel::default(), QualityLevel::Ultra);
    assert_eq!(EngineRateCap::default(), EngineRateCap::Off);
    assert_eq!(PhantomKeyCap::default(), PhantomKeyCap::C4);
    assert_eq!(SympatheticRate::default(), SympatheticRate::Full);
    let q = QualitySettings::default();
    assert_eq!(q.level, QualityLevel::Ultra);
    assert_eq!(q.custom, QualityProfile::ULTRA);
    assert_eq!(Settings::default().quality, q);
}

#[test]
fn resolve_returns_each_levels_profile_and_reference_offline() {
    let extreme = QualityProfile {
        partial_fmax_hz: QualityProfile::FMAX_MIN_HZ,
        cull_db: QualityProfile::CULL_MAX_DB,
        separate_string_partials: 0,
        second_polarisation_partials: 0,
        sympathetic_partials: 0,
        sympathetic_fmax_hz: QualityProfile::SYMP_FMAX_MIN_HZ,
        sympathetic_rate: SympatheticRate::Quarter,
        phantom_max_key: PhantomKeyCap::Off,
        engine_rate_cap: EngineRateCap::Hz48000,
        adaptive_quality: true,
        ..QualityProfile::ULTRA
    };
    for (level, want) in [
        (QualityLevel::Ultra, QualityProfile::ULTRA),
        (QualityLevel::High, QualityProfile::HIGH),
        (QualityLevel::Medium, QualityProfile::MEDIUM),
        (QualityLevel::Low, QualityProfile::LOW),
        (QualityLevel::Custom, extreme),
    ] {
        let q = QualitySettings {
            level,
            custom: extreme,
        };
        assert_eq!(q.resolve(false), want, "{level:?} in real time");
        assert_eq!(
            q.resolve(true),
            QualityProfile::REFERENCE,
            "{level:?} offline must render at Reference"
        );
    }
    // a preset level ignores the custom profile
    let q = QualitySettings {
        level: QualityLevel::High,
        custom: extreme,
    };
    assert_eq!(q.resolve(false), QualityProfile::HIGH);
}

#[test]
fn from_index_maps_and_clamps() {
    // Choice of this file (the specification lists out-of-range indices as an edge case without
    // fixing the result): out-of-range indices clamp to the last value, as the other stepped
    // settings in `SettingsRequests` do.
    let levels = [
        QualityLevel::Ultra,
        QualityLevel::High,
        QualityLevel::Medium,
        QualityLevel::Low,
        QualityLevel::Custom,
    ];
    assert_eq!((QualityLevel::MIN, QualityLevel::MAX), (0, 4));
    for (i, l) in levels.iter().enumerate() {
        assert_eq!(QualityLevel::from_index(i), *l);
        assert_eq!(*l as usize, i);
    }
    for i in [5, 99, usize::MAX] {
        assert_eq!(
            QualityLevel::from_index(i),
            QualityLevel::Custom,
            "index {i}"
        );
    }

    let caps = [
        EngineRateCap::Off,
        EngineRateCap::Hz96000,
        EngineRateCap::Hz48000,
    ];
    assert_eq!((EngineRateCap::MIN, EngineRateCap::MAX), (0, 2));
    for (i, c) in caps.iter().enumerate() {
        assert_eq!(EngineRateCap::from_index(i), *c);
    }
    for i in [3, 99, usize::MAX] {
        assert_eq!(EngineRateCap::from_index(i), EngineRateCap::Hz48000);
    }

    let keys = [
        PhantomKeyCap::Off,
        PhantomKeyCap::A1,
        PhantomKeyCap::C3,
        PhantomKeyCap::C4,
    ];
    assert_eq!((PhantomKeyCap::MIN, PhantomKeyCap::MAX), (0, 3));
    for (i, k) in keys.iter().enumerate() {
        assert_eq!(PhantomKeyCap::from_index(i), *k);
    }
    for i in [4, 99, usize::MAX] {
        assert_eq!(PhantomKeyCap::from_index(i), PhantomKeyCap::C4);
    }

    assert_eq!((SympatheticRate::MIN, SympatheticRate::MAX), (0, 1));
    assert_eq!(SympatheticRate::from_index(0), SympatheticRate::Full);
    assert_eq!(SympatheticRate::from_index(1), SympatheticRate::Quarter);
    for i in [2, 99, usize::MAX] {
        assert_eq!(SympatheticRate::from_index(i), SympatheticRate::Quarter);
    }
}

#[test]
fn cap_accessors() {
    assert_eq!(EngineRateCap::Off.max_hz(), None);
    assert_eq!(EngineRateCap::Hz96000.max_hz(), Some(96_000.0));
    assert_eq!(EngineRateCap::Hz48000.max_hz(), Some(48_000.0));

    // `None` for Off: no key has phantom modes (Off is below every other cap).
    assert_eq!(PhantomKeyCap::Off.max_midi(), None);
    assert_eq!(PhantomKeyCap::A1.max_midi(), Some(33));
    assert_eq!(PhantomKeyCap::C3.max_midi(), Some(48));
    assert_eq!(PhantomKeyCap::C4.max_midi(), Some(60));

    assert_eq!(SympatheticRate::Full.divisor(), 1);
    assert_eq!(SympatheticRate::Quarter.divisor(), 4);
}

#[test]
fn rate_cap_factor_is_the_smallest_integer_within_the_cap_clamped_to_four() {
    let host = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0, 384_000.0];
    let want = [
        (EngineRateCap::Off, [1, 1, 1, 1, 1, 1]),
        (EngineRateCap::Hz96000, [1, 1, 1, 1, 2, 4]),
        // 384 kHz would need 8 for 48 kHz: clamped to 4 (96 kHz engine rate)
        (EngineRateCap::Hz48000, [1, 1, 2, 2, 4, 4]),
    ];
    for (cap, factors) in want {
        for (rate, factor) in host.iter().zip(factors) {
            let got = cap.factor_for(*rate);
            assert_eq!(got, factor, "{cap:?} at {rate} Hz");
            assert!((1..=4).contains(&got));
        }
    }
    // malformed rates never produce a factor outside 1..=4 and never panic
    for rate in [0.0, -48_000.0, f64::NAN, f64::INFINITY, 1e12] {
        for cap in [
            EngineRateCap::Off,
            EngineRateCap::Hz96000,
            EngineRateCap::Hz48000,
        ] {
            let got = cap.factor_for(rate);
            assert!((1..=4).contains(&got), "{cap:?} at {rate}: {got}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// 2. Resonator counts
// ---------------------------------------------------------------------------------------------

#[test]
fn bank_size_falls_monotonically_with_the_level() {
    for core in CORES {
        let modes = [
            QualityLevel::Ultra,
            QualityLevel::High,
            QualityLevel::Medium,
            QualityLevel::Low,
        ]
        .map(|level| engine(core, RATE, with_level(level)).total_bank_modes());
        eprintln!("{core:?}: Ultra/High/Medium/Low modes {modes:?}");
        assert!(
            modes.windows(2).all(|w| w[0] >= w[1]),
            "{core:?}: not monotonic {modes:?}"
        );
        assert!(modes[0] > modes[3], "{core:?}: Low saves nothing {modes:?}");
        assert!(modes[3] > 0, "{core:?}: Low has no modes at all");
    }
}

#[test]
fn effective_quality_follows_the_settings() {
    for core in CORES {
        for (level, want) in [
            (QualityLevel::Ultra, QualityProfile::ULTRA),
            (QualityLevel::Low, QualityProfile::LOW),
        ] {
            let e = engine(core, RATE, with_level(level));
            assert_eq!(e.effective_quality(), want, "{core:?} {level:?}");
            assert_eq!(e.effective_cull_db(), want.cull_db);
            assert_eq!(e.adaptive_boost_db(), 0.0);
        }
        let custom = ultra_with(|p| p.cull_db = -70.0);
        let e = engine(core, RATE, with_custom(custom));
        assert_eq!(e.effective_quality(), custom);
    }
}

// ---------------------------------------------------------------------------------------------
// 3. Per-partial culling
// ---------------------------------------------------------------------------------------------

/// Strikes C3 forte with the sustain pedal down and returns the active resonators after 20 ms,
/// the counts after each further 0.5 s (to 2.5 s), and the output.
fn culling_run(core: Core, cull_db: f32) -> (usize, Vec<usize>, Stereo, PianoEngine) {
    // Four sympathetic partials: with the pedal down an undamped key keeps its sympathetic
    // prefix (review M3), and Ultra's 16 partials up to 4 kHz make the prefix the physical
    // key's whole span, leaving nothing to cull.
    let mut e = engine(
        core,
        RATE,
        with_custom(ultra_with(|p| {
            p.cull_db = cull_db;
            p.sympathetic_partials = 4;
        })),
    );
    let mut out = render(
        &mut e,
        samples(RATE, 0.02),
        &[(0, Event::Sustain(1.0)), (0, note_on(48, 110.0))],
    );
    let start = e.active_resonators();
    let mut counts = Vec::new();
    for _ in 0..5 {
        let more = render(&mut e, samples(RATE, 0.5), &[]);
        append(&mut out, &more);
        counts.push(e.active_resonators());
    }
    (start, counts, out, e)
}

#[test]
fn decayed_partials_are_culled_and_a_restrike_restores_them() {
    for core in CORES {
        let (start_low, low, out_low, mut e) = culling_run(core, -60.0);
        let (start_high, high, out_high, _) = culling_run(core, -100.0);
        eprintln!("{core:?}: -60 dB {start_low} -> {low:?}; -100 dB {start_high} -> {high:?}");
        assert_finite(&out_low, "cull -60 dB");
        assert_finite(&out_high, "cull -100 dB");
        assert!(start_low > 0 && start_high > 0, "{core:?}: nothing active");
        assert!(
            low.windows(2).all(|w| w[0] >= w[1]),
            "{core:?}: the active count grew without a strike {low:?}"
        );
        assert!(
            *low.last().unwrap() < start_low,
            "{core:?}: nothing culled at -60 dB"
        );
        assert!(
            low.last().unwrap() < high.last().unwrap(),
            "{core:?}: -60 dB must cull more than -100 dB ({low:?} vs {high:?})"
        );
        assert!(low.iter().zip(&high).all(|(l, h)| l <= h));

        // re-striking the key brings every culled partial back immediately on attack
        render(&mut e, 64, &[(0, note_on(48, 110.0))]);
        assert!(
            e.active_resonators() >= start_low,
            "{core:?}: restrike restores {} of {start_low}",
            e.active_resonators()
        );

        // culling only removes decayed energy: the output keeps decaying, no blowup
        let early = rms(&out_low, RATE, 0.3, 0.8);
        let late = rms(&out_low, RATE, 2.0, 2.5);
        assert!(late < early, "{core:?}: energy grew after culling");
        assert!(
            peak(&window(&out_low, RATE, 1.5, 2.5)) <= peak(&window(&out_low, RATE, 0.0, 1.0)),
            "{core:?}: late peak above the attack"
        );
        // and it stays close to the uncull'd render while the note is loud
        let diff = rms(
            &difference(
                &window(&out_low, RATE, 0.0, 0.5),
                &window(&out_high, RATE, 0.0, 0.5),
            ),
            RATE,
            0.0,
            0.5,
        );
        assert!(
            diff < 0.1 * rms(&out_high, RATE, 0.0, 0.5),
            "{core:?}: culling at -60 dB changed the loud attack"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 4. The partial frequency cap
// ---------------------------------------------------------------------------------------------

#[test]
fn partial_cap_removes_high_partials_and_keeps_the_fundamental() {
    for core in CORES {
        let run = |fmax: f32| {
            let mut e = engine(
                core,
                RATE,
                with_custom(ultra_with(|p| p.partial_fmax_hz = fmax)),
            );
            e.set_sympathetic_amount(0.0);
            render(&mut e, samples(RATE, 0.3), &[(0, note_on(84, 120.0))])
        };
        let full = run(20_000.0);
        let capped = run(4000.0);
        assert_finite(&capped, "fmax 4 kHz");
        let hf = |x: &Stereo| band_energy(x, RATE, 0.02, 5000.0, 24_000.0);
        let lf = |x: &Stereo| band_energy(x, RATE, 0.02, 0.0, 3500.0);
        let (hf_full, hf_capped) = (hf(&full), hf(&capped));
        let (lf_full, lf_capped) = (lf(&full), lf(&capped));
        eprintln!(
            "{core:?} C6: > 5 kHz {:.1} dB, < 3.5 kHz {:.2} dB",
            db(hf_capped / hf_full),
            db(lf_capped / lf_full)
        );
        assert!(
            hf_full > 1e-6 * lf_full,
            "{core:?}: C6 at Ultra has no partials above 5 kHz to cap"
        );
        assert!(
            db(hf_capped / hf_full) < -30.0,
            "{core:?}: > 5 kHz only {:.1} dB lower",
            db(hf_capped / hf_full)
        );
        assert!(
            db(lf_capped / lf_full).abs() < 1.0,
            "{core:?}: the fundamental region moved {:.2} dB",
            db(lf_capped / lf_full)
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 5. Separate strings and the second polarisation
// ---------------------------------------------------------------------------------------------

#[test]
fn merging_strings_and_polarisations_saves_modes_and_keeps_the_level() {
    for core in CORES {
        let run = |separate: u16, second: u16| {
            let mut e = engine(
                core,
                RATE,
                with_custom(ultra_with(|p| {
                    p.separate_string_partials = separate;
                    p.second_polarisation_partials = second;
                })),
            );
            let modes = e.total_bank_modes();
            let out = render(&mut e, samples(RATE, 0.3), &[(0, note_on(60, 100.0))]);
            (modes, out)
        };
        let (full_modes, full) = run(64, 64);
        let (lean_modes, lean) = run(4, 0);
        eprintln!("{core:?}: modes {full_modes} -> {lean_modes}");
        assert!(
            (lean_modes as f64) < 0.8 * full_modes as f64,
            "{core:?}: {lean_modes} of {full_modes} modes is no substantial saving"
        );
        assert_finite(&lean, "separate 4 / second 0");
        let (a, b) = (rms(&full, RATE, 0.0, 0.2), rms(&lean, RATE, 0.0, 0.2));
        assert!(b > 0.0, "{core:?}: merged C4 is silent");
        assert!(
            db((b / a).powi(2)).abs() < 6.0,
            "{core:?}: attack level moved {:.1} dB",
            db((b / a).powi(2))
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 6. Sympathetic settings and the ¼-rate path
// ---------------------------------------------------------------------------------------------

/// C4 pressed softly (held, not released) before C3 is struck and released; C4's sympathetic
/// response is what the bridge amount changes.
fn sympathetic_events(rate: f64) -> Vec<(usize, Event)> {
    vec![
        // Lift dampers on unstruck keys within the 1 kHz sympathetic band.
        (0, Event::Sustain(1.0)),
        (0, note_on(60, 1.0)),
        (samples(rate, 0.04), note_on(48, 110.0)),
        (samples(rate, 0.3), note_off(48)),
    ]
}

fn sympathetic_run(
    core: Core,
    rate: f64,
    profile: QualityProfile,
    amount: f32,
    block: usize,
) -> Stereo {
    let mut e = engine(core, rate, with_custom(profile));
    // Compare the same host load across runs, independent of the test runner.
    e.observe_block_load(0.0, BLOCK_S);
    e.set_sympathetic_amount(amount);
    render_with(&mut e, block, samples(rate, 0.8), &sympathetic_events(rate))
}

#[test]
fn no_sympathetic_partials_means_no_sympathetic_excitation() {
    for core in CORES {
        for profile in [
            QualityProfile::LOW,
            ultra_with(|p| p.sympathetic_partials = 0),
        ] {
            let on = sympathetic_run(core, RATE, profile, 1.0, 256);
            let off = sympathetic_run(core, RATE, profile, 0.0, 256);
            assert_finite(&on, "sympathetic partials 0");
            assert!(peak(&on) > 0.0);
            let err = rel_error(&on, &off);
            assert!(
                err <= 1e-6,
                "{core:?}: zero sympathetic partials still couple ({err:e})"
            );
        }
    }
}

fn quarter_profile() -> QualityProfile {
    ultra_with(|p| {
        p.sympathetic_partials = 4;
        p.sympathetic_fmax_hz = 1000.0;
        p.sympathetic_rate = SympatheticRate::Quarter;
    })
}

#[test]
fn quarter_rate_sympathetic_resonance_is_audible_and_block_size_invariant() {
    for core in CORES {
        for profile in [QualityProfile::MEDIUM, quarter_profile()] {
            let on = sympathetic_run(core, RATE, profile, 1.0, 256);
            let off = sympathetic_run(core, RATE, profile, 0.0, 256);
            assert_finite(&on, "¼-rate sympathetic");
            let res = peak(&difference(&on, &off));
            assert!(
                res > 1e-5 * peak(&on),
                "{core:?}: no sympathetic resonance at ¼ rate ({res:e})"
            );
            // phase continuity of the decimated path across block and segment boundaries
            let reference = sympathetic_run(core, RATE, profile, 1.0, 1);
            for block in [7, 64, 513] {
                let other = sympathetic_run(core, RATE, profile, 1.0, block);
                assert_close(
                    &other,
                    &reference,
                    1e-4,
                    &format!("{core:?} ¼ rate, block {block}"),
                );
            }
        }
    }
}

#[test]
fn quarter_rate_stays_finite_at_16_khz() {
    for core in CORES {
        let rate = 16_000.0;
        let out = sympathetic_run(core, rate, quarter_profile(), 2.0, 64);
        assert_finite(&out, &format!("{core:?} ¼ rate at 16 kHz"));
        assert!(peak(&out) > 0.0);
        assert!(peak(&out) < 10.0, "{core:?}: unbounded at 16 kHz");
    }
}

// ---------------------------------------------------------------------------------------------
// 7. The phantom key cap (physical core)
// ---------------------------------------------------------------------------------------------

fn phantom_render(key: u8, cap: PhantomKeyCap, amount: f32) -> Stereo {
    let mut e = engine(
        Core::Physical,
        RATE,
        with_custom(ultra_with(|p| p.phantom_max_key = cap)),
    );
    e.set_phantom_amount(amount);
    render(&mut e, samples(RATE, 0.3), &[(0, note_on(key, 127.0))])
}

#[test]
fn phantom_off_equals_phantom_amount_zero() {
    for key in [21, 33] {
        let capped = phantom_render(key, PhantomKeyCap::Off, 1.0);
        let silenced = phantom_render(key, PhantomKeyCap::C4, 0.0);
        assert_finite(&capped, "phantom off");
        let err = rel_error(&capped, &silenced);
        assert!(
            err < 1e-6,
            "key {key}: Off differs from amount 0 by {err:e}"
        );
    }
}

#[test]
fn phantom_cap_a1_keeps_a0_a1_and_drops_c2_e2() {
    for (key, kept) in [(21, true), (33, true), (36, false), (40, false)] {
        let with = phantom_render(key, PhantomKeyCap::A1, 1.0);
        let without = phantom_render(key, PhantomKeyCap::Off, 1.0);
        let residual = peak(&difference(&with, &without));
        if kept {
            assert!(
                residual > 1e-6 * peak(&with),
                "key {key}: phantom lost under the A1 cap ({residual:e})"
            );
        } else {
            assert!(
                residual <= 1e-6 * peak(&with),
                "key {key}: phantom above the A1 cap ({residual:e})"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// 8. The engine rate cap
// ---------------------------------------------------------------------------------------------

fn capped(core: Core, host: f64, cap: EngineRateCap) -> PianoEngine {
    engine(
        core,
        host,
        with_custom(ultra_with(|p| p.engine_rate_cap = cap)),
    )
}

#[test]
fn rate_cap_sets_host_and_engine_rates() {
    for core in CORES {
        let e = capped(core, 96_000.0, EngineRateCap::Hz48000);
        assert_eq!(e.host_sample_rate(), 96_000.0);
        assert_eq!(e.engine_sample_rate(), 48_000.0);
        assert_eq!(e.rate_factor(), 2);

        let e = capped(core, 192_000.0, EngineRateCap::Hz48000);
        assert_eq!(e.rate_factor(), 4);
        assert_eq!(e.engine_sample_rate(), 48_000.0);

        let e = capped(core, 96_000.0, EngineRateCap::Off);
        assert_eq!(e.rate_factor(), 1);
        assert_eq!(e.engine_sample_rate(), 96_000.0);
        assert_eq!(e.host_sample_rate(), 96_000.0);

        let e = capped(core, 48_000.0, EngineRateCap::Hz48000);
        assert_eq!(e.rate_factor(), 1);
    }
}

#[test]
fn rate_cap_keeps_the_pitch() {
    let host = 96_000.0;
    for core in CORES {
        let a4 = |cap: EngineRateCap| {
            let mut e = capped(core, host, cap);
            e.set_sympathetic_amount(0.0);
            let out = render(&mut e, samples(host, 0.4), &[(0, note_on(69, 100.0))]);
            assert_finite(&out, "A4 at 96 kHz");
            peak_hz(&out[0][samples(host, 0.05)..], host, 440.0, 100)
        };
        let reference = a4(EngineRateCap::Off);
        let halved = a4(EngineRateCap::Hz48000);
        eprintln!("{core:?}: A4 {reference:.3} Hz uncapped, {halved:.3} Hz at 48 kHz");
        // The model's recorded tuning sets A4 near (not exactly at) 440 Hz; the capped engine
        // must sound the same pitch as the uncapped one, and no octave or ratio error.
        assert!(
            cents(reference, halved).abs() < 2.0,
            "{core:?}: the cap moved A4 by {:.2} cents",
            cents(reference, halved)
        );
        assert!(
            cents(440.0, halved).abs() < 20.0,
            "{core:?}: A4 at {halved} Hz"
        );
    }
}

#[test]
fn rate_cap_render_is_block_size_invariant() {
    let host = 96_000.0;
    let events = [
        (0, note_on(60, 100.0)),
        (samples(host, 0.05) + 3, note_on(64, 80.0)),
        (samples(host, 0.12) + 1, note_off(60)),
    ];
    for core in CORES {
        let run = |block: usize| {
            let mut e = capped(core, host, EngineRateCap::Hz48000);
            render_with(&mut e, block, samples(host, 0.2), &events)
        };
        let reference = run(1);
        assert!(peak(&reference) > 0.0);
        for block in [13, 64, 513] {
            assert_close(
                &run(block),
                &reference,
                1e-4,
                &format!("{core:?} 48 kHz engine at 96 kHz, block {block}"),
            );
        }
    }
}

#[test]
fn rate_cap_swaps_live_without_allocation_or_click() {
    const BLOCK: usize = 192; // 2 ms at 96 kHz
    let host = 96_000.0;
    for core in CORES {
        // Individual cost controls only govern Custom (T-029 D2).
        let (mut e, requests) = activated(core, host, |r| {
            r.set_quality_level(QualityLevel::Custom as usize);
            r.set_engine_rate_cap(0);
        });
        assert_eq!(e.engine_sample_rate(), host);
        render_with(
            &mut e,
            BLOCK,
            samples(host, 0.1),
            &[(0, note_on(57, 100.0))],
        );
        let before = render_with(&mut e, BLOCK, samples(host, 0.05), &[]);
        let mut heard = before.clone();

        requests.set_engine_rate_cap(2);
        render_until(&mut e, BLOCK, &mut heard, "Off -> 48 kHz", |e| {
            e.engine_sample_rate() == 48_000.0
        });
        assert_eq!(e.rate_factor(), 2);
        assert_eq!(e.host_sample_rate(), host);
        append(
            &mut heard,
            &render_with(&mut e, BLOCK, samples(host, 0.05), &[]),
        );

        requests.set_engine_rate_cap(0);
        render_until(&mut e, BLOCK, &mut heard, "48 kHz -> Off", |e| {
            e.engine_sample_rate() == host
        });
        assert_eq!(e.rate_factor(), 1);
        append(
            &mut heard,
            &render_with(&mut e, BLOCK, samples(host, 0.05), &[]),
        );

        assert_finite(&heard, &format!("{core:?} live rate cap"));
        assert!(
            max_step(&heard) <= 2.0 * max_step(&before),
            "{core:?}: click at the rate swap ({} vs {})",
            max_step(&heard),
            max_step(&before)
        );
        // the engine still plays after the round trip
        let after = render(&mut e, samples(host, 0.1), &[(0, note_on(64, 100.0))]);
        assert!(peak(&after) > 0.0, "{core:?}: silent after the swaps");
    }
}

// ---------------------------------------------------------------------------------------------
// 9. Layout swaps (T-016 D6)
// ---------------------------------------------------------------------------------------------

#[test]
fn level_swap_mid_chord_is_alloc_free_finite_and_click_free() {
    const BLOCK: usize = 96; // 2 ms
    for core in CORES {
        let ultra_modes = engine(core, RATE, with_level(QualityLevel::Ultra)).total_bank_modes();
        let low_modes = engine(core, RATE, with_level(QualityLevel::Low)).total_bank_modes();
        assert!(low_modes < ultra_modes);

        let (mut e, requests) = activated(core, RATE, |r| r.set_quality_level(0));
        assert_eq!(e.total_bank_modes(), ultra_modes);
        let chord: Vec<(usize, Event)> = [48, 60, 64, 67]
            .into_iter()
            .map(|k| (0, note_on(k, 100.0)))
            .collect();
        render_with(&mut e, BLOCK, samples(RATE, 0.1), &chord);
        let before = render_with(&mut e, BLOCK, samples(RATE, 0.05), &[]);
        let mut heard = before.clone();

        requests.set_quality_level(3);
        render_until(&mut e, BLOCK, &mut heard, "Ultra -> Low", |e| {
            e.total_bank_modes() == low_modes
        });
        assert_eq!(e.effective_quality(), QualityProfile::LOW);
        append(
            &mut heard,
            &render_with(&mut e, BLOCK, samples(RATE, 0.1), &[]),
        );

        requests.set_quality_level(0);
        render_until(&mut e, BLOCK, &mut heard, "Low -> Ultra", |e| {
            e.total_bank_modes() == ultra_modes
        });
        assert_eq!(e.effective_quality(), QualityProfile::ULTRA);
        append(
            &mut heard,
            &render_with(&mut e, BLOCK, samples(RATE, 0.1), &[]),
        );

        assert_finite(&heard, &format!("{core:?} layout swap"));
        assert!(
            max_step(&heard) <= 2.0 * max_step(&before),
            "{core:?}: click at the layout swap ({} vs {})",
            max_step(&heard),
            max_step(&before)
        );
        let after = render(&mut e, samples(RATE, 0.1), &[(0, note_on(72, 100.0))]);
        assert_finite(&after, "after the swaps");
        assert!(peak(&after) > 0.0, "{core:?}: silent after the swaps");
    }
}

#[test]
fn offline_requests_render_at_reference() {
    for core in CORES {
        let reference_modes =
            engine(core, RATE, with_level(QualityLevel::Reference)).total_bank_modes();
        let low_modes = engine(core, RATE, with_level(QualityLevel::Low)).total_bank_modes();
        let (e, requests) = activated(core, RATE, |r| {
            r.set_quality_level(3);
            r.set_offline(true);
        });
        assert!(requests.is_offline());
        assert_eq!(requests.settings().quality.level, QualityLevel::Low);
        assert_eq!(e.effective_quality(), QualityProfile::REFERENCE);
        assert_eq!(e.total_bank_modes(), reference_modes);
        drop(e);

        let (mut e, requests) = activated(core, RATE, |r| r.set_quality_level(3));
        assert!(!requests.is_offline());
        assert_eq!(e.total_bank_modes(), low_modes);
        let mut heard: Stereo = [Vec::new(), Vec::new()];
        requests.set_offline(true);
        render_until(&mut e, 96, &mut heard, "offline", |e| {
            e.total_bank_modes() == reference_modes
        });
        requests.set_offline(false);
        render_until(&mut e, 96, &mut heard, "real time", |e| {
            e.total_bank_modes() == low_modes
        });
        assert_eq!(e.effective_quality(), QualityProfile::LOW);
    }
}

#[test]
fn custom_requests_clamp_and_reach_the_engine() {
    let requests = SettingsRequests::default();
    requests.set_quality_level(4);
    requests.set_partial_fmax_hz(1.0); // below the range
    requests.set_cull_db(0.0); // above the range
    requests.set_separate_string_partials(u16::MAX);
    requests.set_second_polarisation_partials(u16::MAX);
    requests.set_sympathetic_partials(u16::MAX);
    requests.set_sympathetic_fmax_hz(f32::NAN);
    requests.set_sympathetic_rate(99);
    requests.set_phantom_max_key(usize::MAX);
    requests.set_engine_rate_cap(7);
    requests.set_adaptive_quality(true);
    let q = requests.settings().quality;
    assert_eq!(q.level, QualityLevel::Custom);
    let c = q.custom;
    assert_eq!(c.partial_fmax_hz, QualityProfile::FMAX_MIN_HZ);
    assert_eq!(c.cull_db, QualityProfile::CULL_MAX_DB);
    assert_eq!(c.separate_string_partials, QualityProfile::PARTIALS_MAX);
    assert_eq!(c.second_polarisation_partials, QualityProfile::PARTIALS_MAX);
    assert_eq!(c.sympathetic_partials, QualityProfile::SYMP_PARTIALS_MAX);
    // NaN -> the default (Ultra's value), as `SettingsRequests` treats NaN elsewhere
    assert_eq!(
        c.sympathetic_fmax_hz,
        QualityProfile::ULTRA.sympathetic_fmax_hz
    );
    assert_eq!(c.sympathetic_rate, SympatheticRate::Quarter);
    assert_eq!(c.phantom_max_key, PhantomKeyCap::C4);
    assert_eq!(c.engine_rate_cap, EngineRateCap::Hz48000);
    assert!(c.adaptive_quality);
    requests.set_quality_level(99);
    assert_eq!(requests.settings().quality.level, QualityLevel::Custom);
    requests.set_partial_fmax_hz(1e9);
    assert_eq!(
        requests.settings().quality.custom.partial_fmax_hz,
        QualityProfile::FMAX_MAX_HZ
    );
    requests.set_cull_db(-1e9);
    assert_eq!(
        requests.settings().quality.custom.cull_db,
        QualityProfile::CULL_MIN_DB
    );
}

// ---------------------------------------------------------------------------------------------
// 10. Adaptive quality
// ---------------------------------------------------------------------------------------------

const BLOCK_S: f32 = 0.001_33; // 64 samples at 48 kHz

#[test]
fn heavy_load_raises_the_cull_threshold_within_its_cap() {
    for core in CORES {
        let mut e = engine(core, RATE, with_level(QualityLevel::High));
        let base = QualityProfile::HIGH.cull_db;
        assert_eq!(e.effective_cull_db(), base);
        for _ in 0..20 {
            e.observe_block_load(0.85, BLOCK_S);
        }
        assert!(e.adaptive_boost_db() > 0.0, "{core:?}: no boost under load");
        assert!(e.effective_cull_db() > base, "{core:?}: cull unchanged");
        assert!(e.effective_cull_db() <= -40.0);
        // sustained overload: the boost saturates at -40 dB
        for _ in 0..20_000 {
            e.observe_block_load(0.99, BLOCK_S);
        }
        assert!(
            e.effective_cull_db() <= -40.0,
            "{core:?}: {}",
            e.effective_cull_db()
        );
        assert!(e.adaptive_boost_db().is_finite());
    }
}

#[test]
fn deadband_load_holds_the_boost() {
    let mut e = engine(Core::Measured, RATE, with_level(QualityLevel::High));
    for _ in 0..200 {
        e.observe_block_load(0.55, BLOCK_S);
    }
    assert_eq!(
        e.adaptive_boost_db(),
        0.0,
        "a mid load must not raise the boost"
    );
    for _ in 0..20 {
        e.observe_block_load(0.85, BLOCK_S);
    }
    let boosted = e.adaptive_boost_db();
    assert!(boosted > 0.0);
    for _ in 0..2_000 {
        e.observe_block_load(0.55, BLOCK_S);
    }
    assert_eq!(
        e.adaptive_boost_db(),
        boosted,
        "a load in the deadband must neither raise nor lower the boost"
    );
}

#[test]
fn light_load_decays_the_boost_to_zero_after_the_hold() {
    let mut e = engine(Core::Measured, RATE, with_level(QualityLevel::Medium));
    for _ in 0..200 {
        e.observe_block_load(0.85, BLOCK_S);
    }
    let boosted = e.adaptive_boost_db();
    assert!(boosted > 0.0);
    // one block of light load does not drop it at once (hold period)
    e.observe_block_load(0.20, BLOCK_S);
    assert!(
        e.adaptive_boost_db() > 0.0,
        "no hold: the boost dropped at once"
    );
    // within 20 s of light load it is gone
    let mut blocks = 0;
    while e.adaptive_boost_db() > 0.0 && blocks < (20.0 / BLOCK_S) as usize {
        let was = e.adaptive_boost_db();
        e.observe_block_load(0.20, BLOCK_S);
        assert!(e.adaptive_boost_db() <= was, "the boost grew at light load");
        blocks += 1;
    }
    assert_eq!(e.adaptive_boost_db(), 0.0);
    assert_eq!(e.effective_cull_db(), QualityProfile::MEDIUM.cull_db);
}

#[test]
fn ultra_and_offline_never_adapt() {
    for core in CORES {
        let mut e = engine(core, RATE, with_level(QualityLevel::Ultra));
        for _ in 0..500 {
            e.observe_block_load(1.5, 0.002);
        }
        assert_eq!(e.adaptive_boost_db(), 0.0, "{core:?}: Ultra adapted");
        assert_eq!(e.effective_cull_db(), QualityProfile::ULTRA.cull_db);

        // Custom with adaptive off
        let low_fixed = QualityProfile {
            adaptive_quality: false,
            ..QualityProfile::LOW
        };
        let mut e = engine(core, RATE, with_custom(low_fixed));
        for _ in 0..500 {
            e.observe_block_load(1.5, 0.002);
        }
        assert_eq!(e.adaptive_boost_db(), 0.0, "{core:?}: adaptive off adapted");

        let (mut e, _requests) = activated(core, RATE, |r| {
            r.set_quality_level(3);
            r.set_offline(true);
        });
        for _ in 0..500 {
            e.observe_block_load(1.5, 0.002);
        }
        assert_eq!(e.adaptive_boost_db(), 0.0, "{core:?}: offline adapted");
        assert_eq!(e.effective_cull_db(), QualityProfile::REFERENCE.cull_db);
    }
}

#[test]
fn malformed_load_reports_are_harmless() {
    let mut e = engine(Core::Measured, RATE, with_level(QualityLevel::Low));
    for (load, secs) in [
        (f32::NAN, BLOCK_S),
        (-1.0, BLOCK_S),
        (f32::INFINITY, BLOCK_S),
        (f32::NEG_INFINITY, BLOCK_S),
        (1e30, BLOCK_S),
        (0.9, f32::NAN),
        (0.9, 0.0),
        (0.9, -1.0),
        (0.9, f32::INFINITY),
        (f32::NAN, f32::NAN),
    ] {
        for _ in 0..50 {
            assert_no_alloc(|| e.observe_block_load(load, secs));
        }
        let boost = e.adaptive_boost_db();
        let cull = e.effective_cull_db();
        assert!(
            boost.is_finite() && boost >= 0.0,
            "load {load}, {secs} s: boost {boost}"
        );
        assert!(
            cull.is_finite() && (QualityProfile::LOW.cull_db..=-40.0).contains(&cull),
            "load {load}, {secs} s: cull {cull}"
        );
    }
    // and the engine still renders
    let out = render(&mut e, samples(RATE, 0.05), &[(0, note_on(60, 100.0))]);
    assert_finite(&out, "after malformed loads");
}

#[test]
fn adaptive_boost_culls_more_resonators() {
    let core = Core::Measured;
    let mut calm = engine(core, RATE, with_level(QualityLevel::High));
    let mut loaded = engine(core, RATE, with_level(QualityLevel::High));
    calm.observe_block_load(0.0, BLOCK_S);
    loaded.observe_block_load(0.0, BLOCK_S);
    let events = [(0, Event::Sustain(1.0)), (0, note_on(48, 110.0))];
    render(&mut calm, samples(RATE, 0.02), &events);
    render(&mut loaded, samples(RATE, 0.02), &events);
    for _ in 0..20_000 {
        loaded.observe_block_load(0.99, BLOCK_S);
    }
    assert!(loaded.adaptive_boost_db() > 0.0);
    // The first complete trailing SIMD chunk on this High C3 fit crosses -60 dB after 2 s.
    let a = render(&mut calm, samples(RATE, 2.2), &[]);
    let b = render(&mut loaded, samples(RATE, 2.2), &[]);
    assert_finite(&b, "boosted");
    assert!(
        loaded.active_resonators() < calm.active_resonators(),
        "boost {} dB culled nothing more ({} vs {})",
        loaded.adaptive_boost_db(),
        loaded.active_resonators(),
        calm.active_resonators()
    );
    assert!(peak(&a) > 0.0);
}

// ---------------------------------------------------------------------------------------------
// 11. Review regressions (T-029 review: H1, H2, M4, M9)
// ---------------------------------------------------------------------------------------------

/// Review H1: a layout swap (Ultra → Low, and a 96 kHz engine to the 48 kHz cap) silences what
/// sounds but remembers the pedals, the keys that are down and the dampers the sostenuto holds.
#[test]
fn layout_swap_remembers_pedals_and_keys_down() {
    const BLOCK: usize = 96;
    for core in CORES {
        for (host, rate_swap) in [(RATE, false), (96_000.0, true)] {
            // Ultra at 48 kHz; Custom (Ultra's values, rate cap off) at 96 kHz
            let (mut e, requests) = activated(core, host, |r| {
                if rate_swap {
                    r.set_quality_level(QualityLevel::Custom as usize);
                    r.set_engine_rate_cap(0);
                } else {
                    r.set_quality_level(0);
                }
            });
            assert_eq!(e.engine_sample_rate(), host);
            let what = format!("{core:?} at {host} Hz");
            render_with(
                &mut e,
                BLOCK,
                samples(host, 0.1),
                &[
                    (0, Event::Sustain(1.0)),
                    (0, Event::Soft(1.0)),
                    (0, note_on(67, 90.0)),
                    (0, Event::Sostenuto(true)), // catches G4
                    (0, note_on(48, 100.0)),
                    (samples(host, 0.05), note_off(48)),
                ],
            );
            assert!(e.is_active(), "{what}: fixture");
            if rate_swap {
                requests.set_engine_rate_cap(2);
            } else {
                requests.set_quality_level(3);
            }
            let mut heard: Stereo = [Vec::new(), Vec::new()];
            render_until(&mut e, BLOCK, &mut heard, &what, |e| {
                if rate_swap {
                    e.engine_sample_rate() == 48_000.0
                } else {
                    e.effective_quality() == QualityProfile::LOW
                }
            });
            let p = e.pedals();
            assert_eq!(
                (p.sustain, p.sostenuto, p.soft),
                (1.0, true, 1.0),
                "{what}: pedals"
            );
            let keys: Vec<_> = e.key_states().collect();
            assert!(keys[46].held, "{what}: G4 forgot it is down");
            assert!(
                !keys[27].held && keys[27].undamped,
                "{what}: C3 lost the sustain pedal"
            );
            // Lift the sustain and release G4: the sostenuto still holds G4's damper up.
            render(
                &mut e,
                samples(host, 0.01),
                &[(0, Event::Sustain(0.0)), (0, note_off(67))],
            );
            let keys: Vec<_> = e.key_states().collect();
            assert!(keys[46].undamped, "{what}: the sostenuto lost G4");
            assert!(!keys[27].undamped, "{what}: C3 undamped without a pedal");
        }
    }
}

/// Review H2 (D7): switching to offline rendering while a tail rings installs Reference at once:
/// the very next block, with a strike at its first sample, renders as a fresh Reference engine
/// does (no 20 ms fade at the old level).
#[test]
fn going_offline_renders_the_next_block_at_reference_from_its_first_sample() {
    const BLOCK: usize = 512;
    for core in CORES {
        let (mut e, requests) = activated(core, RATE, |r| r.set_quality_level(3));
        assert_eq!(e.effective_quality(), QualityProfile::LOW);
        render_with(
            &mut e,
            BLOCK,
            samples(RATE, 0.1),
            &[(0, note_on(48, 100.0)), (samples(RATE, 0.05), note_off(48))],
        );
        assert!(e.is_active(), "{core:?}: fixture: a tail rings");
        assert!(
            requests.set_offline_sync(true, Duration::from_secs(60)),
            "{core:?}: the worker did not build in time"
        );
        let strike = [(0, note_on(84, 120.0))];
        let got = render_with(&mut e, BLOCK, BLOCK, &strike);
        assert_eq!(
            e.effective_quality(),
            QualityProfile::REFERENCE,
            "{core:?}: not Reference"
        );
        let mut fresh = engine(core, RATE, with_level(QualityLevel::Reference));
        let want = render_with(&mut fresh, BLOCK, BLOCK, &strike);
        assert_close(&got, &want, 1e-5, &format!("{core:?}: first offline block"));
    }
}

/// Review M4: at Low the −60 dB cull level trims a key's decayed trailing partials, while the
/// key itself keeps ringing (its fundamental is never cut at the cull level).
#[test]
fn low_level_trims_trailing_partials_and_keeps_the_key() {
    let mut e = engine(Core::Measured, RATE, with_level(QualityLevel::Low));
    e.observe_block_load(0.0, BLOCK_S);
    e.set_sympathetic_amount(0.0);
    let attack = render(&mut e, samples(RATE, 0.05), &[(0, note_on(60, 120.0))]);
    let start = e.active_resonators();
    let mut last = attack;
    for _ in 0..60 {
        last = render(&mut e, samples(RATE, 0.05), &[]);
    }
    assert!(
        e.active_resonators() < start,
        "nothing culled at -60 dB ({start})"
    );
    assert_eq!(e.active_keys(), 1, "C4 retired while held");
    assert!(peak(&last) > 0.0, "C4 silent while held");
}

/// Review M9: under the soft pedal, merged strings (above `separate_string_partials`) take the
/// RMS una corda weight so hammer compliance matches separate strings and the upper-partial
/// level drops cleanly under soft pedal (rather than staying ~+1.8 dB inflated from `uc_w[0]`).
#[test]
fn merged_strings_follow_the_soft_pedal_like_separate_strings() {
    let run = |separate: u16, soft: f32| {
        let mut e = engine(
            Core::Physical,
            RATE,
            with_custom(ultra_with(|p| p.separate_string_partials = separate)),
        );
        e.set_sympathetic_amount(0.0);
        e.set_phantom_amount(0.0);
        let out = render(
            &mut e,
            samples(RATE, 2.2),
            &[(0, Event::Soft(soft)), (0, note_on(60, 100.0))],
        );
        // partials 5 and up of C4 (from about 1.3 kHz), over two seconds of beating
        (0..11)
            .map(|w| band_energy(&out, RATE, 0.05 + 0.17 * f64::from(w), 1250.0, 12_000.0))
            .sum::<f64>()
    };
    let change = |separate: u16| db(run(separate, 1.0) / run(separate, 0.0));
    let (separate, merged) = (change(64), change(4));
    eprintln!("soft pedal on partials > 4: separate {separate:+.2} dB, merged {merged:+.2} dB");
    assert!(
        merged <= -2.0 && (merged - separate).abs() <= 2.5,
        "merged strings follow the soft pedal by {merged:+.2} dB, separate by {separate:+.2} dB"
    );
}
