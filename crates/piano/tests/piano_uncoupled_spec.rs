//! Spec-driven tests of T-092: physical pianos with uncoupled strings (`strings =
//! "uncoupled"`, model-file format v10) in `instruments_piano`.
//!
//! Written from the specification and the public API only, before the implementation exists:
//! this file has not been compiled or executed. It mirrors `piano_v8_phantom_spec.rs`'s
//! fixture style for the format rules and `piano_physical_spec.rs`'s engine style for the
//! physics: version and `strings` rules of the manifest, the `PhysicalStrings` public types,
//! uncoupled dynamics (no bridge feedback, exact superposition without sympathetics, fitted
//! two-stage decay, una corda through the felt only), the self-term-subtracted sympathetic
//! bridge (gating, sounding vs active, growth with the amount, passivity at the 0.9 cap),
//! block-size and thread parity, allocation-free rendering, quality levels, live setting
//! swaps, engine variants, and the committed coupled models staying coupled.
//!
//! Numerical margins the specification does not fix are choices of this file: 1e-5 for
//! block-size and thread parity (per the task specification), and the exact-sum tolerance of
//! the superposition test (bit-exactness is impossible through the shared output filter; any
//! real cross-key coupling would show up orders of magnitude above it).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
use instruments_model_format::{Error, Result};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::variant::resolve_tool_variant;
use instruments_piano::dsp::{
    EngineVariant, NoteEdits, NoteField, PhysicalModelData, QualityLevel, QualityProfile,
    QualitySettings, RealTimePool, Settings, SettingsRequests, VariantError,
};
use instruments_piano::model_file::{FIRST_MIDI, PhysicalStrings, PianoModelV8, parse_manifest};

use safetensors::Dtype;
use safetensors::tensor::TensorView;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const RATE: f64 = 48_000.0;

// The fixture's sizes: K keys, S = 1 string, Q = 2 polarisations, P partials, C channels,
// M soundboard modes, an attack of AK keys in AB bands of AT points.
const K: usize = 88;
const S: usize = 1;
const Q: usize = 2;
const P: usize = 4;
const C: usize = 2;
const M: usize = 8;
const AK: usize = 3;
const AB: usize = 3;
const AT: usize = 5;

type Stereo = [Vec<f32>; 2];

// -----------------------------------------------------------------------------------------
// The synthetic v10 model file
// -----------------------------------------------------------------------------------------

#[derive(Clone)]
struct Tensor {
    dtype: Dtype,
    shape: Vec<usize>,
    bytes: Vec<u8>,
}

fn f32s(shape: &[usize], v: &[f32]) -> Tensor {
    assert_eq!(shape.iter().product::<usize>(), v.len());
    Tensor {
        dtype: Dtype::F32,
        shape: shape.to_vec(),
        bytes: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}
fn u8s(shape: &[usize], v: &[u8]) -> Tensor {
    assert_eq!(shape.iter().product::<usize>(), v.len());
    Tensor {
        dtype: Dtype::U8,
        shape: shape.to_vec(),
        bytes: v.to_vec(),
    }
}
fn u16s(shape: &[usize], v: &[u16]) -> Tensor {
    assert_eq!(shape.iter().product::<usize>(), v.len());
    Tensor {
        dtype: Dtype::U16,
        shape: shape.to_vec(),
        bytes: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

fn offset(shape: &[usize], idx: &[usize]) -> usize {
    idx.iter().zip(shape).fold(0, |acc, (&i, &n)| acc * n + i)
}

struct Fixture {
    model: BTreeMap<String, Tensor>,
    manifest: toml::Table,
    /// Write the manifest's [tensors] table from the model (false: keep `manifest["tensors"]`).
    generate_table: bool,
}

const PHYS_V10_MANIFEST: &str = r#"
format = "piano-modal"
format_version = 10
model = "physical"
name = "small-uncoupled-v10"
model_version = "2026-12-14"
units = "SI"
reference_rate_hz = 48000
max_strings = 1
polarisations = 2
max_partials = 4
channels = 2
channel_names = ["l", "r"]
strings = "uncoupled"
soundboard_modes = 8
coupled_soundboard_modes = 0
license = "CC-BY-4.0"
[keys]
first_midi = 21
count = 88
[velocity]
v_min = 0.08
v_max = 19.0
gamma = 0.26
[bridge]
y0 = 0.002
direct_gain = [0.001, 0.002]
[damper]
placeholder = false
[[sources]]
name = "test"
license = "CC0-1.0"
[fit]
commit = "abc"
julia_manifest_sha256 = "def"
tasks = ["T-092"]
[attack]
kind = "noise_bands"
step_s = 0.01
below_first_db_per_velocity = 0.36
[noises]
kind = "noise_bands"
step_s = 0.01
release_vel_track = 0.82
release_hold_decay_db_per_s = 2.0
release_max_hold_decay_db = 12.0
pedal_breath_rise_s = 0.03
"#;

const MEASURED_V10_MANIFEST: &str = r#"
format = "piano-modal"
format_version = 10
model = "measured-modal"
name = "small-v10"
model_version = "2026-12-14"
units = "SI"
reference_rate_hz = 48000
max_strings = 3
polarisations = 1
max_partials = 4
velocity_layers = 2
channels = 2
channel_names = ["l", "r"]
components = ["prompt", "slow", "slow_partner"]
license = "CC-BY-4.0"
[keys]
first_midi = 21
count = 88
[excitation]
kind = "hann_contact"
below_first_layer_db_per_velocity = 0.36
below_first_layer_tilt_knots = [36.0, 60.0, 90.0]
below_first_layer_tilt_db_per_octave_per_velocity = [0.1, 0.3, 0.0]
below_first_layer_tilt_pivot_octaves = 0.25
[output]
kind = "re_complex_gain"
[damper]
placeholder = true
damped_t60_s = 0.3
[[sources]]
name = "test"
license = "CC0-1.0"
[fit]
commit = "abc"
julia_manifest_sha256 = "def"
tasks = ["T-092"]
"#;

impl Fixture {
    fn manifest_text(&self) -> String {
        let mut m = self.manifest.clone();
        if self.generate_table {
            let mut table = toml::Table::new();
            for (name, t) in &self.model {
                let mut e = toml::Table::new();
                e.insert("dtype".into(), t.dtype.to_string().into());
                let shape: Vec<toml::Value> = t.shape.iter().map(|&n| (n as i64).into()).collect();
                e.insert("shape".into(), shape.into());
                table.insert(name.clone(), e.into());
            }
            m.insert("tensors".into(), table.into());
        }
        toml::to_string(&m).unwrap()
    }

    fn model(&self) -> Result<PianoModelV8> {
        PianoModelV8::from_bytes(&self.manifest_text(), &serialize(&self.model))
    }
}

fn serialize(tensors: &BTreeMap<String, Tensor>) -> Vec<u8> {
    let views: Vec<(String, TensorView)> = tensors
        .iter()
        .map(|(n, t)| {
            (
                n.clone(),
                TensorView::new(t.dtype, t.shape.clone(), &t.bytes).unwrap(),
            )
        })
        .collect();
    safetensors::serialize(views, None).unwrap()
}

/// A small one-string-per-key physical model at format v10 with `strings = "uncoupled"` and
/// `coupled_soundboard_modes = 0`: 88 keys, four partials (two in the treble), a fitted
/// two-stage decay (the vertical polarisation fast, the horizontal slow), a purely radiating
/// soundboard, the parametric attack and the mechanical noises.
fn uncoupled_v10() -> Fixture {
    let n_partials: Vec<u16> = (0..K).map(|k| if k < 40 { 4 } else { 2 }).collect();
    let mut freq = vec![0.0f32; K * S * Q * P];
    let mut sigma_int = freq.clone();
    let mut sigma_damped = freq.clone();
    let mut bridge_gamma = freq.clone();
    let mut breath = vec![0.0f32; K * S * Q * P];
    for k in 0..K {
        let np = usize::from(n_partials[k * S]);
        let f0 = 27.5 * 2.0f32.powf(k as f32 / 12.0);
        for q in 0..Q {
            for p in 0..np {
                let i = offset(&[K, S, Q, P], &[k, 0, q, p]);
                freq[i] = ((p + 1) as f32 * f0 + 0.1).min(20_000.0);
                sigma_int[i] = if q == 0 {
                    6.0 + 0.05 * (p + 1) as f32
                } else {
                    0.4
                };
                sigma_damped[i] = 30.0;
                // The bridge's coupling rate y0 γ²/2 must be comparable to the 6 1/s decay of
                // the vertical modes for the resonance tests to hear it (at γ = 10 it is 0.1 1/s,
                // 1.6 % of the decay); 60 stays below the passivity cap sqrt(1.8 σ / y0) ≈ 73.
                bridge_gamma[i] = if q == 0 { 60.0 } else { 6.0 };
                breath[i] = -200.0;
            }
        }
    }
    let mut model = BTreeMap::new();
    model.insert("key.n_strings".into(), u8s(&[K], &[1; K]));
    // Every key has a damper: undamped treble keys count as coupled (T-056 D3) and would
    // switch the bridge on for a single struck note, which several tests below rule out.
    model.insert("key.has_damper".into(), u8s(&[K], &[1; K]));
    model.insert("key.modal_mass_kg".into(), f32s(&[K], &[0.01; K]));
    model.insert("key.hammer_mass_kg".into(), f32s(&[K], &[0.008; K]));
    model.insert("key.felt_k".into(), f32s(&[K], &[1.0e9; K]));
    model.insert("key.felt_p".into(), f32s(&[K], &[2.5; K]));
    model.insert("key.felt_alpha".into(), f32s(&[K], &[0.05; K]));
    model.insert("key.strike_pos".into(), f32s(&[K], &[0.12; K]));
    model.insert("key.width_ratio".into(), f32s(&[K], &[0.01; K]));
    model.insert("key.pol_angle".into(), f32s(&[K], &[0.25; K]));
    model.insert("key.uc_felt_scale".into(), f32s(&[K], &[0.75; K]));
    model.insert("string.n_partials".into(), u16s(&[K, S], &n_partials));
    model.insert("partial.freq_hz".into(), f32s(&[K, S, Q, P], &freq));
    model.insert("partial.sigma_int".into(), f32s(&[K, S, Q, P], &sigma_int));
    model.insert(
        "partial.sigma_damped".into(),
        f32s(&[K, S, Q, P], &sigma_damped),
    );
    model.insert(
        "partial.bridge_gamma".into(),
        f32s(&[K, S, Q, P], &bridge_gamma),
    );
    model.insert(
        "soundboard.freq_hz".into(),
        f32s(
            &[M],
            &[50.0, 125.0, 300.0, 500.0, 900.0, 1500.0, 3000.0, 6000.0],
        ),
    );
    model.insert("soundboard.sigma".into(), f32s(&[M], &[12.0; M]));
    model.insert("soundboard.bridge_mu".into(), f32s(&[M], &[0.0; M]));
    model.insert(
        "soundboard.out_gain".into(),
        f32s(&[C, M, 2], &[0.1; C * M * 2]),
    );
    model.insert("attack.velocities".into(), f32s(&[2], &[40.0, 100.0]));
    model.insert("attack.keys".into(), u8s(&[AK], &[36, 60, 96]));
    model.insert(
        "attack.band_hz".into(),
        f32s(&[AB], &[100.0, 1000.0, 8000.0]),
    );
    model.insert(
        "attack.power_db".into(),
        f32s(&[2, AK, C, AB, AT], &[-40.0; 2 * AK * C * AB * AT]),
    );
    model.insert(
        "noise.band_hz".into(),
        f32s(&[AB], &[100.0, 1000.0, 8000.0]),
    );
    model.insert("noise.release_keys".into(), u8s(&[AK], &[36, 60, 96]));
    model.insert(
        "noise.release_power_db".into(),
        f32s(&[AK, C, AB, 4], &[-50.0; AK * C * AB * 4]),
    );
    model.insert(
        "noise.pedal_down_power_db".into(),
        f32s(&[C, AB, 5], &[-55.0; C * AB * 5]),
    );
    model.insert(
        "noise.pedal_up_power_db".into(),
        f32s(&[C, AB, 4], &[-58.0; C * AB * 4]),
    );
    model.insert(
        "noise.pedal_breath_excite_db".into(),
        f32s(&[K, S, Q, P], &breath),
    );
    Fixture {
        model,
        manifest: PHYS_V10_MANIFEST.parse().unwrap(),
        generate_table: true,
    }
}

/// A small measured-modal model at v10 (for the `strings`-forbidden test).
fn measured_v10() -> Fixture {
    let np: Vec<u16> = (0..K)
        .flat_map(|k| {
            std::iter::repeat_n(
                if k < 20 {
                    4
                } else if k < 70 {
                    3
                } else {
                    2
                },
                3,
            )
        })
        .collect();
    let mut f = vec![0.0f32; K * 3 * P];
    let mut d = f.clone();
    let mut dd = vec![0.0f32; K * 3 * P];
    let mut e = vec![0.0f32; 2 * K * 3 * P];
    let mut g = vec![0.0f32; C * K * 3 * P * 2];
    for k in 0..K {
        for s in 0..3 {
            for p in 0..usize::from(np[k * 3 + s]) {
                let f0 = 27.5 * 2f32.powf(k as f32 / 12.0);
                let i = offset(&[K, 3, 1, P], &[k, s, 0, p]);
                f[i] = (p + 1) as f32 * f0 + 0.1 * (s + 1) as f32;
                d[i] = 0.5 + 0.1 * (p + 1) as f32 + 0.2 * (s + 1) as f32;
                dd[offset(&[K, 3, P], &[k, s, p])] = d[i].max(23.0);
                for (l, base) in [-20.0f32, -10.0].into_iter().enumerate() {
                    e[offset(&[2, K, 3, 1, P], &[l, k, s, 0, p])] = base - 3.0 * (p + 1) as f32;
                }
                for (c, (re, im)) in [(0.5, 0.1), (0.4, -0.2)].into_iter().enumerate() {
                    g[offset(&[C, K, 3, 1, P, 2], &[c, k, s, 0, p, 0])] = re;
                    g[offset(&[C, K, 3, 1, P, 2], &[c, k, s, 0, p, 1])] = im;
                }
            }
        }
    }
    let keys: Vec<f32> = (21..=108).map(|k| k as f32).collect();
    let contact: Vec<f32> = (0..2 * K)
        .map(|i| 0.004 - 0.00003 * (i % K) as f32)
        .collect();
    let mut model = BTreeMap::new();
    model.insert(
        "key.has_damper".into(),
        u8s(
            &[K],
            &(0..K).map(|k| u8::from(k + 21 < 90)).collect::<Vec<_>>(),
        ),
    );
    model.insert("key.contact_s".into(), f32s(&[2, K], &contact));
    model.insert("string.n_partials".into(), u16s(&[K, 3], &np));
    model.insert("partial.freq_hz".into(), f32s(&[K, 3, 1, P], &f));
    model.insert("partial.decay".into(), f32s(&[K, 3, 1, P], &d));
    model.insert("partial.damped_decay".into(), f32s(&[K, 3, P], &dd));
    model.insert("partial.excite_db".into(), f32s(&[2, K, 3, 1, P], &e));
    model.insert("partial.out_gain".into(), f32s(&[C, K, 3, 1, P, 2], &g));
    model.insert("velocity.layers".into(), f32s(&[2], &[40.0, 100.0]));
    model.insert("curve.cents_et.knots".into(), f32s(&[K], &keys));
    model.insert("curve.cents_et.values".into(), f32s(&[K], &[0.0; K]));
    Fixture {
        model,
        manifest: MEASURED_V10_MANIFEST.parse().unwrap(),
        generate_table: true,
    }
}

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

// -----------------------------------------------------------------------------------------
// Models and engines
// -----------------------------------------------------------------------------------------

fn uncoupled_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        uncoupled_v10()
            .model()
            .expect("uncoupled v10 fixture loads")
    })
}

fn committed_physical() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir("models/piano/salamander-c5-physical/2026-12-10"))
            .expect("committed coupled physical model loads")
    })
}

/// Strings and soundboard only: no knock and no mechanical noises.
fn string_data() -> PhysicalModelData {
    let mut m = PhysicalModelData::new(uncoupled_model()).expect("engine layout");
    m.attack = None;
    m.noises = None;
    m
}

fn string_engine(rate: f64) -> PianoEngine {
    let mut e = PianoEngine::from_physical(string_data());
    e.prepare(rate, 512);
    e
}

// -----------------------------------------------------------------------------------------
// Rendering and measurements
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
/// their samples; everything on the "audio thread" runs with allocation forbidden.
fn render_with(e: &mut PianoEngine, block: usize, len: usize, events: &[(usize, Event)]) -> Stereo {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let mut next = 0;
    let mut pos = 0;
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        assert_no_alloc(|| {
            while next < events.len() && events[next].0 < end {
                let at = events[next].0.max(start);
                e.render(&mut left[start..at], &mut right[start..at]);
                e.event(events[next].1);
                start = at;
                next += 1;
            }
            e.render(&mut left[start..end], &mut right[start..end]);
        });
        pos = end;
    }
    [left, right]
}

fn render(e: &mut PianoEngine, len: usize, events: &[(usize, Event)]) -> Stereo {
    render_with(e, 256, len, events)
}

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

fn assert_bits(got: &Stereo, want: &Stereo, what: &str) {
    for c in 0..2 {
        let same = got[c]
            .iter()
            .zip(&want[c])
            .all(|(a, b)| a.to_bits() == b.to_bits());
        assert!(
            same && got[c].len() == want[c].len(),
            "{what}: channel {c} is not bit-identical"
        );
    }
}

fn key_index(midi: u8) -> usize {
    usize::from(midi - FIRST_MIDI)
}

fn sounding(e: &PianoEngine, midi: u8) -> bool {
    e.key_states().nth(key_index(midi)).expect("key").sounding
}

// -----------------------------------------------------------------------------------------
// 1. The format-v10 manifest
// -----------------------------------------------------------------------------------------

#[test]
fn parse_manifest_accepts_8_9_10_and_refuses_other_versions() {
    for v in [7, 11, 0, 12] {
        let mut fx = uncoupled_v10();
        fx.manifest.insert("format_version".into(), v.into());
        match parse_manifest(&fx.manifest_text()) {
            Err(Error::Invalid(msg)) => {
                assert!(
                    msg.contains("format_version"),
                    "version {v}: refused for another reason: {msg}"
                );
            }
            other => panic!("version {v}: expected Invalid, got {other:?}"),
        }
    }
    for v in [8, 9, 10] {
        let mut fx = uncoupled_v10();
        fx.manifest.insert("format_version".into(), v.into());
        if v < 10 {
            fx.manifest.remove("strings");
        }
        let m = parse_manifest(&fx.manifest_text())
            .unwrap_or_else(|e| panic!("version {v} must load: {e}"));
        assert_eq!(m.format_version, v);
    }
}

#[test]
fn uncoupled_v10_loads_and_reads_back() {
    let m = uncoupled_model();
    assert!(m.manifest().is_physical());
    assert_eq!(m.manifest().format_version, 10);
    assert_eq!(
        m.manifest().physical().unwrap().strings,
        PhysicalStrings::Uncoupled
    );
    // the public default is Coupled
    assert_eq!(PhysicalStrings::default(), PhysicalStrings::Coupled);
    // the engine's own copy of the model carries the strings mode
    assert_eq!(string_data().strings, PhysicalStrings::Uncoupled);
    assert_eq!(
        PhysicalModelData::new(committed_physical())
            .unwrap()
            .strings,
        PhysicalStrings::Coupled
    );
}

#[test]
fn coupled_is_the_default_at_every_version() {
    // v10 without the field and v10 with an explicit "coupled" both load as coupled
    for strings in [None, Some("coupled")] {
        let mut fx = uncoupled_v10();
        match strings {
            Some(s) => fx.manifest.insert("strings".into(), s.into()),
            None => fx.manifest.remove("strings"),
        };
        let m = fx.model().expect("coupled v10 loads");
        assert_eq!(
            m.manifest().physical().unwrap().strings,
            PhysicalStrings::Coupled
        );
    }
    // v8 and v9 coupled models still load (the field must not exist there)
    for v in [8, 9] {
        let mut fx = uncoupled_v10();
        fx.manifest.remove("strings");
        fx.manifest.insert("format_version".into(), v.into());
        let m = fx
            .model()
            .unwrap_or_else(|e| panic!("coupled v{v} loads: {e}"));
        assert_eq!(m.manifest().format_version, v);
        assert_eq!(
            m.manifest().physical().unwrap().strings,
            PhysicalStrings::Coupled
        );
    }
}

#[test]
fn strings_rules_are_refused() {
    // `strings` at v8 and v9: the field postdates those versions
    for v in [8, 9] {
        let mut fx = uncoupled_v10();
        fx.manifest.insert("format_version".into(), v.into());
        let err = fx.model().expect_err("strings at v8/v9 must be refused");
        assert!(
            err.to_string().contains("strings"),
            "version {v}: refused for another reason: {err}"
        );
    }
    // forbidden on measured-modal, even at v10
    let mut fx = measured_v10();
    fx.manifest.insert("strings".into(), "uncoupled".into());
    let err = fx
        .model()
        .expect_err("[strings] accepted on measured-modal");
    assert!(
        err.to_string().contains("strings"),
        "refused for another reason: {err}"
    );
    // unknown values and wrong types
    for bad in ["", "free", "Coupled"] {
        let mut fx = uncoupled_v10();
        fx.manifest.insert("strings".into(), bad.into());
        let err = fx.model().expect_err("unknown strings value accepted");
        assert!(
            err.to_string().contains("strings"),
            "value {bad:?}: refused for another reason: {err}"
        );
    }
    for bad in [toml::Value::Integer(1), toml::Value::Boolean(true)] {
        let mut fx = uncoupled_v10();
        fx.manifest.insert("strings".into(), bad.clone());
        let err = fx.model().expect_err("non-string strings value accepted");
        assert!(
            err.to_string().contains("strings"),
            "value {bad:?}: refused for another reason: {err}"
        );
    }
    // uncoupled requires coupled_soundboard_modes = 0 (and so an all-zero bridge mu)
    let mut fx = uncoupled_v10();
    fx.manifest
        .insert("coupled_soundboard_modes".into(), 2.into());
    let mu: Vec<f32> = (0..M).map(|m| if m < 2 { 0.25 } else { 0.0 }).collect();
    fx.model
        .insert("soundboard.bridge_mu".into(), f32s(&[M], &mu));
    let err = fx
        .model()
        .expect_err("uncoupled with coupled board modes accepted");
    assert!(
        err.to_string().contains("uncoupled")
            || err.to_string().contains("coupled_soundboard_modes"),
        "refused for another reason: {err}"
    );
}

#[test]
fn board_response_and_fitted_for_board_follow_the_version() {
    fn with_board_response(fx: &mut Fixture) {
        fx.manifest.insert(
            "board_response".into(),
            toml::from_str("rate_hz = 48000\nseconds = 0.01\n").unwrap(),
        );
        let ir: Vec<f32> = (0..480)
            .flat_map(|t| {
                let v = 0.001 * (-(t as f32) / 48.0).exp();
                [v, v]
            })
            .collect();
        fx.model
            .insert("board_response.ir".into(), f32s(&[480, 2], &ir));
    }
    // valid at v9 and v10, refused at v8
    for v in [9, 10] {
        let mut fx = uncoupled_v10();
        fx.manifest.insert("format_version".into(), v.into());
        if v < 10 {
            fx.manifest.remove("strings");
        }
        with_board_response(&mut fx);
        fx.manifest["attack"]
            .as_table_mut()
            .unwrap()
            .insert("fitted_for_board".into(), "modal".into());
        let m = fx
            .model()
            .unwrap_or_else(|e| panic!("v{v} with a board response: {e}"));
        assert!(m.board_response().is_some());
    }
    for (what, gate) in [("board_response", 0), ("fitted_for_board", 1)] {
        let mut fx = uncoupled_v10();
        fx.manifest.remove("strings");
        fx.manifest.insert("format_version".into(), 8.into());
        if gate == 0 {
            with_board_response(&mut fx);
        } else {
            fx.manifest["attack"]
                .as_table_mut()
                .unwrap()
                .insert("fitted_for_board".into(), "modal".into());
        }
        let err = fx.model().expect_err("v8 accepts a v9-only field");
        assert!(
            err.to_string().contains(what),
            "{what}: refused for another reason: {err}"
        );
    }
}

// -----------------------------------------------------------------------------------------
// 2. Uncoupled dynamics
// -----------------------------------------------------------------------------------------

#[test]
fn uncoupled_engine_plays_and_decays() {
    let mut e = string_engine(RATE);
    assert_eq!(e.sample_rate(), RATE);
    assert_eq!(e.sympathetic_amount(), 1.0); // the default
    let out = render(&mut e, samples(RATE, 1.2), &[(0, note_on(60, 100.0))]);
    assert_finite(&out, "uncoupled note");
    assert!(peak(&out) > 0.0, "the uncoupled note is silent");
    assert!(
        rms(&out, RATE, 0.8, 1.2) < rms(&out, RATE, 0.0, 0.2),
        "the uncoupled note does not decay"
    );
}

#[test]
fn bridge_admittance_is_unused_without_sympathetic() {
    // With the sympathetic bridge off, y0 must not enter the uncoupled path at all: the
    // rendered waveform is bit-identical to the same model with y0 = 0.
    let run = |y0: f64| {
        let mut data = string_data();
        data.soundboard.y0 = y0;
        let mut e = PianoEngine::from_physical(data);
        e.prepare(RATE, 512);
        e.set_sympathetic_amount(0.0);
        render(&mut e, samples(RATE, 0.4), &[(0, note_on(60, 100.0))])
    };
    assert_bits(&run(0.002), &run(0.0), "y0 changed the uncoupled sound");
}

#[test]
fn simultaneous_strikes_superpose_without_sympathetic() {
    // Striking C3 and C4 in the same sample, inside hammer contact, is the sum of the two
    // single strikes (no cross-key bridge coupling and no cross-key hammer interaction).
    let len = samples(RATE, 0.3);
    let mut e = string_engine(RATE);
    e.set_sympathetic_amount(0.0);
    let both = render(
        &mut e,
        len,
        &[(0, note_on(48, 100.0)), (0, note_on(60, 90.0))],
    );
    let a = render(&mut string_engine(RATE), len, &[(0, note_on(48, 100.0))]);
    let b = render(&mut string_engine(RATE), len, &[(0, note_on(60, 90.0))]);
    let sum: Stereo = [0, 1].map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| x + y).collect());
    assert!(peak(&sum) > 0.0);
    assert_close(&both, &sum, 1e-5, "simultaneous strikes");
}

#[test]
fn one_string_decays_in_two_stages() {
    // The fixture's vertical polarisation decays at 6 1/s, the horizontal at 0.4 1/s: a fast
    // prompt decay followed by a slow aftersound tail.
    let mut e = string_engine(RATE);
    e.set_sympathetic_amount(0.0);
    let out = render(&mut e, samples(RATE, 1.5), &[(0, note_on(60, 100.0))]);
    assert_finite(&out, "two-stage decay");
    let (early, late) = (rms(&out, RATE, 0.05, 0.2), rms(&out, RATE, 0.8, 1.2));
    assert!(
        late < 0.4 * early,
        "no two-stage decay: late {late} of early {early}"
    );
    assert!(late > 1e-3 * early, "the aftersound is missing");
}

#[test]
fn una_corda_softens_only_the_felt() {
    // n_strings = 1: the soft pedal cannot drop a string, so it acts only through the felt.
    let run = |uc_felt_scale: f64, soft: f32| {
        let mut data = string_data();
        for key in &mut data.keys {
            key.hammer.uc_felt_scale = uc_felt_scale;
        }
        let mut e = PianoEngine::from_physical(data);
        e.prepare(RATE, 512);
        let events = [(0, Event::Soft(soft)), (0, note_on(60, 90.0))];
        render(&mut e, samples(RATE, 0.3), &events)
    };
    let (open, corda) = (run(0.75, 0.0), run(0.75, 1.0));
    assert_finite(&corda, "una corda");
    assert!(
        rms(&corda, RATE, 0.0, 0.1) < rms(&open, RATE, 0.0, 0.1),
        "the soft pedal does not soften the felt"
    );
    // with the felt scale neutralised, the soft pedal does nothing at all
    assert_bits(
        &run(1.0, 1.0),
        &run(1.0, 0.0),
        "the soft pedal changed more than the felt",
    );
}

#[test]
fn sympathetic_amount_is_clamped() {
    let mut e = string_engine(RATE);
    for (given, kept) in [(f32::NAN, 0.0), (-1.0, 0.0), (0.5, 0.5), (3.0, 2.0)] {
        e.set_sympathetic_amount(given);
        assert_eq!(e.sympathetic_amount(), kept, "amount {given}");
    }
}

#[test]
fn out_of_range_velocities_are_safe() {
    for velocity in [0.0, -0.5] {
        let out = render(
            &mut string_engine(RATE),
            4800,
            &[(0, Event::NoteOn { key: 60, velocity })],
        );
        assert_eq!(peak(&out), 0.0, "velocity {velocity}");
    }
    let nan = render(
        &mut string_engine(RATE),
        4800,
        &[(
            0,
            Event::NoteOn {
                key: 60,
                velocity: f32::NAN,
            },
        )],
    );
    assert_finite(&nan, "NaN velocity");
}

// -----------------------------------------------------------------------------------------
// 3. The self-term-subtracted sympathetic bridge
// -----------------------------------------------------------------------------------------

#[test]
fn held_keys_resonate_without_sounding() {
    // C3 is struck under the pedal and released; C4 (whose fundamental matches C3's second
    // partial) is held silently undamped and builds up energy through the bridge without ever
    // reporting itself as sounding.
    let mut e = string_engine(RATE);
    let events = [
        (0, Event::Sustain(1.0)),
        (0, note_on(48, 110.0)),
        (samples(RATE, 0.2), note_off(48)),
    ];
    let out = render(&mut e, samples(RATE, 0.3), &events);
    assert_finite(&out, "sympathetic resonance");
    assert!(e.is_active());
    assert!(
        sounding(&e, 48),
        "the released-but-sustained key still sounds"
    );
    assert!(!sounding(&e, 60), "a resonating held key reports sounding");
    // muting C3 leaves C4 ringing: active, but nothing sounds
    assert_no_alloc(|| e.choke(48));
    let tail = render(&mut e, samples(RATE, 0.4), &[]);
    assert_finite(&tail, "resonant tail");
    assert!(
        peak(&tail) > 0.0,
        "the resonating key was lost with the mute"
    );
    assert!(!sounding(&e, 48) && !sounding(&e, 60));
    assert!(e.is_active(), "the engine went inactive while C4 rings");
}

#[test]
fn sympathetic_resonance_grows_with_the_amount_and_is_gated() {
    // The tail left in C4 after C3 is muted grows with the sympathetic amount, and with the
    // bridge off nothing is left but C3's own decay.
    let run = |amount: f32| {
        let mut e = string_engine(RATE);
        e.set_sympathetic_amount(amount);
        let events = [
            (0, Event::Sustain(1.0)),
            (0, note_on(48, 110.0)),
            (samples(RATE, 0.2), note_off(48)),
        ];
        render(&mut e, samples(RATE, 0.3), &events);
        assert_no_alloc(|| e.choke(48));
        render(&mut e, samples(RATE, 0.4), &[])
    };
    let (off, on, loud) = (run(0.0), run(1.0), run(2.0));
    assert_finite(&on, "sympathetic on");
    let level = |x: &Stereo| rms(x, RATE, 0.15, 0.4);
    assert!(
        level(&on) > 2.0 * level(&off),
        "no sympathetic resonance: on {}, off {}",
        level(&on),
        level(&off)
    );
    assert!(
        level(&loud) > level(&on),
        "the amount does not scale the resonance: {} vs {}",
        level(&loud),
        level(&on)
    );
    // with one struck key and every other key damped, the bridge stays off: the render does
    // not depend on the amount at all
    let single = |amount: f32| {
        let mut e = string_engine(RATE);
        e.set_sympathetic_amount(amount);
        render(&mut e, samples(RATE, 0.3), &[(0, note_on(60, 100.0))])
    };
    assert_bits(
        &single(1.0),
        &single(0.0),
        "the bridge ran on a single note",
    );
}

#[test]
fn extreme_bridge_gamma_hits_the_passivity_cap() {
    // A huge bridge_gamma saturates the 0.9 passivity cap: the render stays bounded and
    // decays, even at sympathetic_amount = 2.0.
    let mut data = string_data();
    for key in &mut data.keys {
        for mode in &mut key.modes {
            mode.bridge_gamma = 1.0e9;
        }
    }
    // The radiated force is `Σ γ w`, so it scales with the (huge) γ itself: the bound is
    // taken against a single note of the same model, not of the default one.
    let mut one = PianoEngine::from_physical(data.clone());
    one.prepare(RATE, 512);
    let single = peak(&render(
        &mut one,
        samples(RATE, 0.1),
        &[(0, note_on(60, 127.0))],
    ));
    let mut e = PianoEngine::from_physical(data);
    e.prepare(RATE, 512);
    e.set_sympathetic_amount(2.0);
    let events = [
        (0, Event::Sustain(1.0)),
        (0, note_on(36, 120.0)),
        (0, note_on(43, 115.0)),
        (0, note_on(48, 110.0)),
        (samples(RATE, 0.1), note_off(36)),
        (samples(RATE, 0.1), note_off(43)),
    ];
    let out = render(&mut e, samples(RATE, 1.0), &events);
    assert_finite(&out, "huge bridge_gamma");
    assert!(peak(&out) > 0.0, "the chord is silent");
    assert!(
        peak(&out) < 200.0 * single,
        "passivity cap exceeded: {} against a single note's {single}",
        peak(&out)
    );
    assert!(
        rms(&out, RATE, 0.6, 1.0) < rms(&out, RATE, 0.1, 0.3),
        "the capped chord does not decay"
    );
}

// -----------------------------------------------------------------------------------------
// 4. Engine invariants
// -----------------------------------------------------------------------------------------

#[test]
fn output_does_not_depend_on_the_block_size() {
    // Hammer contact (with a re-strike inside it), sustain and sympathetic resonance, bass
    // phantoms, half pedal and releases.
    let events = [
        (0, Event::Sustain(0.5)), // half pedal
        (0, note_on(21, 100.0)),  // bass with phantom longitudinal modes
        (0, note_on(36, 110.0)),
        (100, note_on(60, 100.0)),
        (160, note_on(60, 110.0)), // re-strike during hammer contact
        (1500, Event::Sustain(1.0)),
        (2000, Event::Sostenuto(true)),
        (2500, note_off(60)),
        (3500, Event::Soft(1.0)),
        (3600, note_on(69, 90.0)),
        (5000, Event::Sustain(0.0)),
        (6500, Event::Sostenuto(false)),
    ];
    let len = 8000;
    let want = render_with(&mut string_engine(RATE), 1, len, &events);
    assert_finite(&want, "block 1");
    for block in [64, 513] {
        let got = render_with(&mut string_engine(RATE), block, len, &events);
        assert_close(&got, &want, 1e-5, &format!("block {block}"));
    }
}

#[test]
fn four_threads_match_one_thread() {
    // RealTimePool: the pool clamps its worker count; the engine's threaded path matches.
    let pool = RealTimePool::new(4).expect("pool");
    assert_eq!(pool.threads(), 4);
    drop(pool);

    let mut events = vec![(0, Event::Sustain(1.0))];
    events.extend((21u8..61).map(|k| (0, note_on(k, 90.0))));
    events.push((samples(RATE, 0.15), Event::Sustain(0.5)));
    events.push((samples(RATE, 0.25), Event::Sustain(0.0)));
    events.sort_by_key(|(at, _)| *at);
    let len = samples(RATE, 0.3);
    let want = render(&mut string_engine(RATE), len, &events);
    let mut e = string_engine(RATE);
    e.set_threads(4).expect("set_threads");
    e.set_parallel_min_work(1);
    let got = render(&mut e, len, &events);
    assert_close(&got, &want, 1e-5, "four threads against one");
}

#[test]
fn events_and_empty_buffers_never_allocate() {
    let mut e = string_engine(RATE);
    assert_no_alloc(|| {
        for key in [0, 20, 109, 255] {
            e.event(note_on(key, 100.0));
            e.event(note_off(key));
            e.choke(key);
        }
        e.event(Event::Sustain(0.5));
        e.event(Event::Soft(1.0));
        e.event(Event::Sostenuto(true));
        e.event(Event::AllNotesOff);
        e.render(&mut [], &mut []);
    });
    assert!(!e.is_active());
    assert_eq!(peak(&render(&mut e, 1024, &[])), 0.0);
    // an empty render between a strike and its sound changes nothing
    e.event(note_on(60, 90.0));
    assert_no_alloc(|| e.render(&mut [], &mut []));
    let got = render(&mut e, 2400, &[]);
    let want = render(&mut string_engine(RATE), 2400, &[(0, note_on(60, 90.0))]);
    assert_close(&got, &want, 1e-5, "empty buffer");
}

#[test]
fn quality_levels_all_render() {
    fn with_level(level: QualityLevel) -> Settings {
        Settings {
            quality: QualitySettings {
                level,
                custom: QualityProfile::ULTRA,
            },
            ..Settings::default()
        }
    }
    let events = [
        (0, Event::Sustain(1.0)),
        (0, note_on(48, 110.0)),
        (0, note_on(55, 90.0)),
    ];
    let len = samples(RATE, 0.2);
    let mut outputs = Vec::new();
    for level in [
        QualityLevel::Ultra,
        QualityLevel::High,
        QualityLevel::Medium,
        QualityLevel::Low,
    ] {
        let mut e = PianoEngine::from_physical(string_data());
        e.prepare_with_settings(RATE, with_level(level));
        let out = render(&mut e, len, &events);
        assert_finite(&out, "quality");
        assert!(peak(&out) > 0.0, "{level:?} is silent");
        outputs.push(out);
    }
    assert!(
        rel_error(&outputs[3], &outputs[0]) > 1e-6,
        "Low culls nothing against Ultra"
    );
}

#[test]
fn live_a4_change_applies_while_ringing() {
    check_live_change("a4", |r| r.set_a4_hz(450.0));
}

#[test]
fn live_note_edit_applies_while_ringing() {
    check_live_change("note edits", |r| {
        let mut edits = NoteEdits::default();
        assert!(edits.set(60, NoteField::Tune, 50.0));
        r.set_note_edits(&edits);
    });
}

/// Changes a setting under a ringing note and waits for the worker's swap to become audible.
fn check_live_change(what: &str, change: impl FnOnce(&SettingsRequests)) {
    const BLOCK: usize = 96; // 2 ms
    let start = |requests: &Arc<SettingsRequests>| {
        let mut e = string_engine(RATE);
        e.activate(RATE, requests.clone()).expect("activate");
        render_with(&mut e, BLOCK, 4800, &[(0, note_on(60, 90.0))]);
        e
    };
    let requests = Arc::new(SettingsRequests::default());
    let mut e = start(&requests);
    let mut reference = start(&Arc::new(SettingsRequests::default()));
    let before = render_with(&mut e, BLOCK, 960, &[]);
    let same = render_with(&mut reference, BLOCK, 960, &[]);
    assert_close(&before, &same, 1e-4, what);

    change(&requests);
    let began = Instant::now();
    let mut heard: Stereo = [before[0].clone(), before[1].clone()];
    loop {
        // The target is about 50 ms; the bound leaves room for loaded debug builds.
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{what}: never applied"
        );
        sleep(Duration::from_millis(2));
        let got = render_with(&mut e, BLOCK, BLOCK, &[]);
        let old = render_with(&mut reference, BLOCK, BLOCK, &[]);
        for c in 0..2 {
            heard[c].extend_from_slice(&got[c]);
        }
        if peak(&difference(&got, &old)) > 1e-4 * peak(&before) {
            break;
        }
    }
    let after = render_with(&mut e, BLOCK, 2400, &[]);
    for c in 0..2 {
        heard[c].extend_from_slice(&after[c]);
    }
    assert_finite(&heard, what);
    assert!(peak(&after) > 0.0, "{what}: the ringing note was lost");
}

// -----------------------------------------------------------------------------------------
// 5. Variants and coexistence
// -----------------------------------------------------------------------------------------

#[test]
fn variants_render_and_refuse() {
    fn variant_engine(model: &PianoModelV8, text: &str) -> PianoEngine {
        let variant = resolve_tool_variant(text).expect("variant");
        let mut e = PianoEngine::with_variant(model, &variant).expect("engine");
        e.prepare(RATE, 513);
        e
    }
    let events = [
        (0, Event::Sustain(1.0)),
        (0, note_on(21, 110.0)),
        (0, note_on(60, 100.0)),
        (samples(RATE, 0.1), note_off(60)),
    ];
    let len = samples(RATE, 0.3);
    // board-conv needs a [board_response] this model does not have
    let convolution = "board-conv".parse::<EngineVariant>().unwrap();
    assert!(matches!(
        PianoEngine::with_variant(uncoupled_model(), &convolution),
        Err(VariantError::MissingBoardResponse)
    ));
    // attack-t063 needs a model with an attack grid
    let mut fx = uncoupled_v10();
    fx.manifest.remove("attack");
    for name in [
        "attack.velocities",
        "attack.keys",
        "attack.band_hz",
        "attack.power_db",
    ] {
        fx.model.remove(name);
    }
    let without_attack = fx.model().expect("uncoupled model without an attack loads");
    assert!(without_attack.attack().is_none());
    let t063 = resolve_tool_variant("attack-t063").expect("variant");
    assert!(matches!(
        PianoEngine::with_variant(&without_attack, &t063),
        Err(VariantError::MissingAttackGrid)
    ));

    // every playable variant renders, block-independently, and really is a different engine
    for text in ["fitted", "board-ff", "no-phantom", "no-attack"] {
        let want = render_with(
            &mut variant_engine(uncoupled_model(), text),
            1,
            len,
            &events,
        );
        assert_finite(&want, text);
        assert!(peak(&want) > 0.0, "{text} is silent");
        for block in [64, 513] {
            let got = render_with(
                &mut variant_engine(uncoupled_model(), text),
                block,
                len,
                &events,
            );
            assert_close(&got, &want, 1e-5, &format!("{text}, block {block}"));
        }
    }
    let fitted = render(
        &mut variant_engine(uncoupled_model(), "fitted"),
        len,
        &events,
    );
    let muted = render(
        &mut variant_engine(uncoupled_model(), "no-attack"),
        len,
        &events,
    );
    assert!(rel_error(&muted, &fitted) > 1e-5, "no-attack mutes nothing");
}

#[test]
fn coupled_physical_models_stay_coupled() {
    // The committed coupled model has no `strings` field: it reads back as Coupled and plays.
    let m = committed_physical();
    assert!(matches!(
        m.manifest().physical().unwrap().strings,
        PhysicalStrings::Coupled
    ));
    assert_eq!(
        PhysicalModelData::new(m).unwrap().strings,
        PhysicalStrings::Coupled
    );
    let mut e = PianoEngine::new(m).expect("engine");
    e.prepare(RATE, 512);
    let out = render(&mut e, samples(RATE, 0.3), &[(0, note_on(60, 90.0))]);
    assert_finite(&out, "coupled model");
    assert!(peak(&out) > 0.0, "the coupled model is silent");
    // and the coupled engine still couples: y0 reaches the strings with the bridge on
    let mut data = PhysicalModelData::new(m).unwrap();
    data.attack = None;
    data.noises = None;
    let mut coupled = PianoEngine::from_physical(data.clone());
    coupled.prepare(RATE, 512);
    let events = [(0, Event::Sustain(1.0)), (0, note_on(48, 110.0))];
    let len = samples(RATE, 0.5);
    let with = render(&mut coupled, len, &events);
    data.soundboard.y0 = 0.0;
    let mut flat = PianoEngine::from_physical(data);
    flat.prepare(RATE, 512);
    let without = render(&mut flat, len, &events);
    assert!(
        rel_error(&with, &without) > 1e-5,
        "y0 does nothing in the coupled engine"
    );
}

#[test]
fn review_regressions_layout_hash_f1_merge_coeff_and_extreme_y0() {
    use instruments_piano::dsp::physical::{
        PhantomMode, PhantomModelData, PhantomParity, PhysicalCoeffSet,
    };
    use instruments_piano::dsp::{QualityProfile, QualitySettings};

    let base_data = || {
        let mut d = PhysicalModelData::new(uncoupled_model()).unwrap();
        d.attack = None;
        d.noises = None;
        d
    };

    // 1. Layout hash changes when sympathetic prefix membership swaps while counts stay equal.
    let mut data = base_data();
    // Put partial 1 at 1100 Hz and partial 2 at 800 Hz on key 0 so changing cutoff swaps which
    // single mode sits in the sympathetic prefix.
    for m in &mut data.keys[0].modes {
        if m.pol_idx == 0 && m.partial == 1 {
            m.freq_hz = 1100.0;
        } else if m.pol_idx == 0 && m.partial == 2 {
            m.freq_hz = 800.0;
        } else if m.pol_idx == 0 {
            m.freq_hz = 5000.0;
        }
    }
    let s1 = Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                sympathetic_partials: 1,
                sympathetic_fmax_hz: 4000.0,
                ..QualityProfile::ULTRA
            },
        },
        ..Default::default()
    };
    let s2 = Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                sympathetic_partials: 2,
                sympathetic_fmax_hz: 1000.0,
                ..QualityProfile::ULTRA
            },
        },
        ..Default::default()
    };
    let c1 = PhysicalCoeffSet::build(&data, RATE, &s1, None, None, None);
    let c2 = PhysicalCoeffSet::build(&data, RATE, &s2, None, None, None);
    assert_ne!(
        c1.layout_hash, c2.layout_hash,
        "post-sort prefix swap must change layout_hash"
    );

    // 2. Phantom slope still finds f1 even when partial 2 is sorted into the prefix before partial 1.
    let mut ph_data = base_data();
    for m in &mut ph_data.keys[0].modes {
        if m.pol_idx == 0 && m.partial == 1 {
            m.freq_hz = 4200.0;
        } else if m.pol_idx == 0 && m.partial == 2 {
            m.freq_hz = 2000.0;
        }
    }
    let mut ph_keys = vec![Vec::new(); K];
    ph_keys[0].push(PhantomMode {
        freq_hz: 150.0,
        sigma: 5.0,
        gain: 1e-3,
        parity: PhantomParity::Even,
    });
    ph_data.phantom = Some(PhantomModelData {
        max_partial_hz: 5000.0,
        dc_block_hz: 15.0,
        keys: ph_keys,
    });
    let cp = PhysicalCoeffSet::build(&ph_data, RATE, &Settings::default(), None, None, None);
    let slopes = cp.phantom.slope_spans[0].clone();
    assert!(
        slopes.len() >= 2,
        "partial 2 sorted ahead of partial 1 must still be included in phantom slopes"
    );

    // 3. Merged 2-string partial with string-0 bridge_gamma == 0 must not join the bridge.
    let mut two = base_data();
    two.keys[0].n_strings = 2;
    let mut modes = Vec::new();
    for m in &two.keys[0].modes {
        let mut s0 = *m;
        s0.string_idx = 0;
        if s0.partial == 2 {
            s0.bridge_gamma = 0.0;
        }
        let mut s1 = *m;
        s1.string_idx = 1;
        s1.bridge_gamma = 50.0;
        modes.push(s0);
        modes.push(s1);
    }
    two.keys[0].modes = modes;
    let sm = Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                separate_string_partials: 1,
                sympathetic_partials: 2,
                ..QualityProfile::ULTRA
            },
        },
        ..Default::default()
    };
    let cm = PhysicalCoeffSet::build(&two, RATE, &sm, None, None, None);
    let prefix_symp = cm.symp_mode[cm.spans[0].start..cm.spans[0].start + cm.symp_len[0]]
        .iter()
        .filter(|&&v| v)
        .count();
    assert_eq!(
        prefix_symp, 1,
        "only partial 1 (with string-0 gamma > 0) may join the sympathetic bridge"
    );

    // 4. Extreme y0 stays finite (no Inf * 0 NaN on padding lanes).
    let mut big_y = base_data();
    big_y.soundboard.y0 = 1e76;
    let mut e = PianoEngine::from_physical(big_y);
    e.prepare(RATE, 64);
    let out = render(
        &mut e,
        samples(RATE, 0.05),
        &[(0, Event::Sustain(1.0)), (0, note_on(48, 127.0))],
    );
    assert_finite(&out, "extreme y0 = 1e76");

    // 5. RealTimePool::run_bound_with handles an empty job slice without panicking.
    #[derive(Debug)]
    struct EmptyJob;
    impl instruments_dsp::parallel::Job for EmptyJob {
        fn run(&self) {}
    }
    let pool = instruments_dsp::parallel::RealTimePool::new(2).expect("pool");
    let empty: [Arc<EmptyJob>; 0] = [];
    assert_eq!(pool.run_bound_with(&empty, || 42), 42);
}

#[test]
fn committed_uncoupled_model_matches_julia_golden() {
    use instruments_piano::model_file::{EventKind, PianoGolden};
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical-uncoupled/2026-12-13");
    let m = PianoModelV8::load(&dir).expect("committed uncoupled v10 model loads");
    assert_eq!(m.manifest().format_version, 10);
    assert_eq!(
        m.manifest().physical().unwrap().strings,
        PhysicalStrings::Uncoupled
    );
    let g = PianoGolden::load(&dir, &m).expect("golden loads");
    let spec = m.manifest().golden.as_ref().expect("golden spec");
    let n = g.output().shape()[0];
    let want_l: Vec<f32> = (0..n).map(|i| g.output().at(&[i, 0])).collect();
    let want_r: Vec<f32> = (0..n).map(|i| g.output().at(&[i, 1])).collect();
    let want = [want_l, want_r];
    let events: Vec<(usize, Event)> = g
        .events()
        .iter()
        .map(|ev| {
            let e = match ev.kind {
                EventKind::NoteOn => Event::NoteOn {
                    key: ev.key,
                    velocity: ev.velocity / 127.0,
                },
                EventKind::NoteOff => Event::NoteOff { key: ev.key },
                EventKind::PedalDown => Event::Sustain(1.0),
                EventKind::PedalUp => Event::Sustain(0.0),
                EventKind::SustainTravel => Event::Sustain(ev.velocity),
                EventKind::SoftTravel => Event::Soft(ev.velocity),
                EventKind::Sostenuto => Event::Sostenuto(ev.velocity >= 0.5),
            };
            (ev.sample as usize, e)
        })
        .collect();
    use instruments_piano::dsp::{QualityLevel, QualityProfile, QualitySettings, Settings};
    let no_cull = Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                disable_culling: true,
                ..QualityProfile::ULTRA
            },
        },
        ..Settings::default()
    };
    for &block in &spec.block_sizes {
        let mut e = PianoEngine::new(&m).expect("engine");
        e.prepare_with_settings(f64::from(spec.rate_hz), no_cull);
        assert!(e.effective_quality().disable_culling);
        assert_eq!(e.oversample_factor(), 1);
        let got = render_with(&mut e, block, n, &events);
        assert_close(
            &got,
            &want,
            spec.max_abs_error_rel_peak as f32,
            &format!("committed uncoupled golden block {block}"),
        );
    }
    let mut e4 = PianoEngine::new(&m).expect("engine");
    e4.prepare_with_settings(f64::from(spec.rate_hz), no_cull);
    assert!(e4.effective_quality().disable_culling);
    e4.set_threads(4).expect("4 threads");
    let got4 = render_with(&mut e4, 64, n, &events);
    assert_close(
        &got4,
        &want,
        spec.max_abs_error_rel_peak as f32,
        "committed uncoupled golden 4 threads",
    );
}

#[test]
fn pulse_tensor_is_exclusive_to_coupled_v11() {
    let mut fx = uncoupled_v10();
    fx.manifest.remove("strings");
    let mut data = vec![1.; 88 * 17 * 480];
    fx.model
        .insert("hammer.pulse".into(), f32s(&[88, 17, 480], &data));
    assert!(fx.model().is_err());
    fx.manifest.insert("format_version".into(), 11.into());
    fx.model().unwrap();
    for value in [-1., f32::NAN, f32::INFINITY] {
        data[0] = value;
        fx.model
            .insert("hammer.pulse".into(), f32s(&[88, 17, 480], &data));
        assert!(fx.model().is_err());
    }
    data[0] = 1.;
    fx.model
        .insert("hammer.pulse".into(), f32s(&[480, 17, 88], &data));
    assert!(fx.model().is_err());
    fx.model.remove("hammer.pulse");
    assert!(fx.model().is_err());
}
