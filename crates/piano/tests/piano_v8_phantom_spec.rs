//! Spec-driven tests of T-060: format v8 (`PianoModelV8`) and the optional `[phantom]`
//! section of `model = "physical"` (longitudinal modes / phantom partials in the bass).
//!
//! Written from the specification before the implementation exists: this file has not been
//! compiled or executed. It mirrors `piano_v7.rs`'s fixture style and covers: versions 1–7
//! refused naming 8, `[phantom]` / `phantom.*` refused on `measured-modal`, valid physical
//! models with and without `[phantom]` loading and reading back, every `[phantom]` field and
//! tensor rule refused, and the committed v8 model directories loading.

use std::collections::BTreeMap;
use std::path::PathBuf;

use instruments_model_format::{Error, Result};
use instruments_piano::model_file::{PhantomSpec, PianoModelV8};
use safetensors::Dtype;
use safetensors::tensor::TensorView;

const K: usize = 88;
const S: usize = 3;
const Q: usize = 2;
const P: usize = 4;
const C: usize = 2;
const R: usize = 8; // max_modes of the fixture's [phantom]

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
    Tensor {
        dtype: Dtype::U8,
        shape: shape.to_vec(),
        bytes: v.to_vec(),
    }
}
fn u16s(shape: &[usize], v: &[u16]) -> Tensor {
    Tensor {
        dtype: Dtype::U16,
        shape: shape.to_vec(),
        bytes: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}
fn u32s(shape: &[usize], v: &[u32]) -> Tensor {
    Tensor {
        dtype: Dtype::U32,
        shape: shape.to_vec(),
        bytes: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

fn offset(shape: &[usize], idx: &[usize]) -> usize {
    idx.iter().zip(shape).fold(0, |acc, (&i, &n)| acc * n + i)
}

struct Fixture {
    model: BTreeMap<String, Tensor>,
    #[allow(dead_code)]
    golden: BTreeMap<String, Tensor>,
    manifest: toml::Table,
    /// Write the manifest's [tensors] table from the model (false: keep `manifest["tensors"]`).
    generate_table: bool,
}

const PHYS_V8_MANIFEST: &str = r#"
format = "piano-modal"
format_version = 8
model = "physical"
name = "small-phys-v8"
model_version = "2026-12-09"
units = "SI"
reference_rate_hz = 48000
max_strings = 3
polarisations = 2
max_partials = 4
channels = 2
channel_names = ["l", "r"]
soundboard_modes = 8
coupled_soundboard_modes = 2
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
tasks = ["T-060"]
[golden]
rate_hz = 48000
seconds = 0.01
max_abs_error_rel_peak = 1e-4
block_sizes = [1, 64, 513]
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
[phantom]
kind = "longitudinal_modes"
max_modes = 8
max_partial_hz = 8000.0
dc_block_hz = 20.0
"#;

const MEASURED_V8_MANIFEST: &str = r#"
format = "piano-modal"
format_version = 8
model = "measured-modal"
name = "small-v8"
model_version = "2026-12-09"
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
tasks = ["T-060"]
[golden]
rate_hz = 48000
seconds = 0.01
max_abs_error_rel_peak = 1e-4
block_sizes = [1, 64, 513]
[attack]
kind = "noise_bands"
step_s = 0.01
[noises]
kind = "noise_bands"
step_s = 0.01
release_vel_track = 0.82
release_hold_decay_db_per_s = 2.0
release_max_hold_decay_db = 12.0
pedal_breath_rise_s = 0.03
"#;

const AK: usize = 3;
const AB: usize = 3;
const AT: usize = 5;
const PM: usize = 8;
const PMC: usize = 2;

impl Fixture {
    fn set_f32(&mut self, name: &str, idx: &[usize], x: f32) {
        let t = self.model.get_mut(name).unwrap();
        let o = 4 * offset(&t.shape, idx);
        t.bytes[o..o + 4].copy_from_slice(&x.to_le_bytes());
    }

    fn set_u8(&mut self, name: &str, i: usize, x: u8) {
        self.model.get_mut(name).unwrap().bytes[i] = x;
    }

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

/// The phantom tensors of the fixture: keys 0..39 have 2 active modes, the rest 0; active
/// slots hold plausible values, inactive slots exact zeros.
fn phantom_tensors() -> Vec<(String, Tensor)> {
    let nm: Vec<u8> = (0..K).map(|k| if k < 40 { 2 } else { 0 }).collect();
    let mut freq = vec![0.0f32; K * R];
    let mut sigma = vec![0.0f32; K * R];
    let mut gain = vec![0.0f32; K * R];
    let mut parity = vec![0u8; K * R];
    for (k, &n) in nm.iter().enumerate() {
        for r in 0..usize::from(n) {
            let i = offset(&[K, R], &[k, r]);
            freq[i] = 50.0 * (k + 1) as f32 + 10.0 * (r + 1) as f32;
            sigma[i] = 0.5 + 0.1 * (r + 1) as f32;
            gain[i] = 0.1 * (r + 1) as f32;
            parity[i] = if r % 2 == 0 { 0 } else { 1 };
        }
    }
    vec![
        ("phantom.n_modes".into(), u8s(&[K], &nm)),
        ("phantom.freq_hz".into(), f32s(&[K, R], &freq)),
        ("phantom.sigma".into(), f32s(&[K, R], &sigma)),
        ("phantom.gain".into(), f32s(&[K, R], &gain)),
        ("phantom.parity".into(), u8s(&[K, R], &parity)),
    ]
}

/// The small physical model of `piano_v7.rs`'s `physical_fixture`, at format_version 8,
/// with or without the `[phantom]` section and its tensors.
fn physical_v8(with_phantom: bool) -> Fixture {
    let n_strings: Vec<u8> = (0..K)
        .map(|k| {
            if k < 8 {
                1
            } else if k < 20 {
                2
            } else {
                3
            }
        })
        .collect();
    let mut n_partials = vec![0u16; K * S];
    let mut freq = vec![0.0f32; K * S * Q * P];
    let mut sigma_int = vec![0.0f32; K * S * Q * P];
    let mut sigma_damped = vec![0.0f32; K * S * Q * P];
    let mut bridge_gamma = vec![0.0f32; K * S * Q * P];
    let mut breath = vec![0.0f32; K * S * Q * P];
    for k in 0..K {
        let ns = usize::from(n_strings[k]);
        for s in 0..ns {
            let np = if k < 40 { 4 } else { 2 };
            n_partials[k * S + s] = np as u16;
            let f0 = 27.5 * 2.0f32.powf(k as f32 / 12.0);
            for q in 0..Q {
                for p in 0..np {
                    let idx = offset(&[K, S, Q, P], &[k, s, q, p]);
                    freq[idx] = ((p + 1) as f32 * f0 + 0.1 * (s + 1) as f32).min(20000.0);
                    sigma_int[idx] = 0.2 + 0.05 * (p + 1) as f32;
                    sigma_damped[idx] = 6.0 + 0.1 * (p + 1) as f32;
                    bridge_gamma[idx] = if q == 0 { 10.0 } else { 1.5 };
                    breath[idx] = -200.0;
                }
            }
        }
    }
    let mut model = BTreeMap::new();
    model.insert("key.n_strings".into(), u8s(&[K], &n_strings));
    model.insert(
        "key.has_damper".into(),
        u8s(
            &[K],
            &(0..K).map(|k| u8::from(k + 21 < 90)).collect::<Vec<_>>(),
        ),
    );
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
            &[PM],
            &[50.0, 125.0, 300.0, 500.0, 900.0, 1500.0, 3000.0, 6000.0],
        ),
    );
    model.insert("soundboard.sigma".into(), f32s(&[PM], &[12.0; PM]));
    model.insert(
        "soundboard.bridge_mu".into(),
        f32s(
            &[PM],
            &(0..PM)
                .map(|m| if m < PMC { 0.25 } else { 0.0 })
                .collect::<Vec<_>>(),
        ),
    );
    model.insert(
        "soundboard.out_gain".into(),
        f32s(&[C, PM, 2], &[0.1; C * PM * 2]),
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
    if with_phantom {
        for (name, tensor) in phantom_tensors() {
            model.insert(name, tensor);
        }
    }

    let mut golden = BTreeMap::new();
    golden.insert(
        "events.sample".into(),
        u32s(&[6], &[0, 10, 50, 100, 150, 200]),
    );
    golden.insert("events.kind".into(), u8s(&[6], &[6, 1, 5, 7, 2, 5]));
    golden.insert("events.key".into(), u8s(&[6], &[0, 60, 0, 0, 60, 0]));
    golden.insert(
        "events.velocity".into(),
        f32s(&[6], &[1.0, 80.0, 0.5, 1.0, 0.0, 0.0]),
    );
    golden.insert("output".into(), f32s(&[480, 2], &[0.0; 960]));

    let mut manifest: toml::Table = PHYS_V8_MANIFEST.parse().unwrap();
    if !with_phantom {
        manifest.remove("phantom");
    }
    Fixture {
        model,
        golden,
        manifest,
        generate_table: true,
    }
}

/// The small measured-modal model of `piano_v7.rs`'s `Fixture::small`, at format_version 8.
fn measured_v8() -> Fixture {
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
                S,
            )
        })
        .collect();
    let mut f = vec![0.0f32; K * S * P];
    let mut d = f.clone();
    let mut dd = vec![0.0f32; K * S * P];
    let mut e = vec![0.0f32; 2 * K * S * P];
    let mut g = vec![0.0f32; C * K * S * P * 2];
    for k in 0..K {
        for s in 0..S {
            for p in 0..usize::from(np[k * S + s]) {
                let f0 = 27.5 * 2f32.powf(k as f32 / 12.0);
                let i = offset(&[K, S, 1, P], &[k, s, 0, p]);
                f[i] = (p + 1) as f32 * f0 + 0.1 * (s + 1) as f32;
                d[i] = 0.5 + 0.1 * (p + 1) as f32 + 0.2 * (s + 1) as f32;
                dd[offset(&[K, S, P], &[k, s, p])] = d[i].max(23.0);
                for (l, base) in [-20.0f32, -10.0].into_iter().enumerate() {
                    e[offset(&[2, K, S, 1, P], &[l, k, s, 0, p])] = base - 3.0 * (p + 1) as f32;
                }
                for (c, (re, im)) in [(0.5, 0.1), (0.4, -0.2)].into_iter().enumerate() {
                    g[offset(&[C, K, S, 1, P, 2], &[c, k, s, 0, p, 0])] = re;
                    g[offset(&[C, K, S, 1, P, 2], &[c, k, s, 0, p, 1])] = im;
                }
            }
        }
    }
    let keys: Vec<f32> = (21..=108).map(|k| k as f32).collect();
    let mut model = BTreeMap::new();
    model.insert(
        "key.has_damper".into(),
        u8s(
            &[K],
            &(0..K).map(|k| u8::from(k + 21 < 90)).collect::<Vec<_>>(),
        ),
    );
    let contact: Vec<f32> = (0..2 * K)
        .map(|i| 0.004 - 0.00003 * (i % K) as f32)
        .collect();
    model.insert("key.contact_s".into(), f32s(&[2, K], &contact));
    model.insert("string.n_partials".into(), u16s(&[K, S], &np));
    model.insert("partial.freq_hz".into(), f32s(&[K, S, 1, P], &f));
    model.insert("partial.decay".into(), f32s(&[K, S, 1, P], &d));
    model.insert("partial.damped_decay".into(), f32s(&[K, S, P], &dd));
    model.insert("partial.excite_db".into(), f32s(&[2, K, S, 1, P], &e));
    model.insert("partial.out_gain".into(), f32s(&[C, K, S, 1, P, 2], &g));
    model.insert("velocity.layers".into(), f32s(&[2], &[40.0, 100.0]));
    model.insert("curve.cents_et.knots".into(), f32s(&[K], &keys));
    model.insert("curve.cents_et.values".into(), f32s(&[K], &[0.0; K]));
    model.insert("attack.keys".into(), u8s(&[AK], &[36, 60, 96]));
    model.insert(
        "attack.band_hz".into(),
        f32s(&[AB], &[100.0, 1000.0, 8000.0]),
    );
    let mut power = Vec::with_capacity(2 * AK * C * AB * AT);
    for v in 1..=2 {
        for k in 1..=AK {
            for c in 1..=C {
                for b in 1..=AB {
                    for t in 1..=AT {
                        power.push(
                            -40.0
                                - 3.0 * v as f32
                                - k as f32
                                - c as f32
                                - b as f32
                                - 2.0 * t as f32,
                        );
                    }
                }
            }
        }
    }
    model.insert("attack.power_db".into(), f32s(&[2, AK, C, AB, AT], &power));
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
    let breath = vec![0.0f32; K * S * P];
    model.insert(
        "noise.pedal_breath_excite_db".into(),
        f32s(&[K, S, 1, P], &breath),
    );
    let mut golden = BTreeMap::new();
    golden.insert("events.sample".into(), u32s(&[4], &[0, 0, 100, 200]));
    golden.insert("events.kind".into(), u8s(&[4], &[3, 1, 2, 4]));
    golden.insert("events.key".into(), u8s(&[4], &[0, 60, 60, 0]));
    golden.insert("events.velocity".into(), f32s(&[4], &[0.0, 64.5, 0.0, 0.0]));
    golden.insert("output".into(), f32s(&[480, 2], &[0.0; 960]));
    Fixture {
        model,
        golden,
        manifest: MEASURED_V8_MANIFEST.parse().unwrap(),
        generate_table: true,
    }
}

type Mutation = fn(&mut Fixture);

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

// ---------------------------------------------------------------------------------------------
// Version and model-kind rules
// ---------------------------------------------------------------------------------------------

#[test]
fn versions_1_to_7_are_refused_naming_8() {
    for v in 1..=7i64 {
        let mut fx = physical_v8(true);
        fx.manifest.insert("format_version".into(), v.into());
        match fx.model() {
            Err(Error::Invalid(msg)) => {
                assert!(
                    msg.contains("must be 8, 9, 10 or 11"),
                    "version {v}: refused for another reason: {msg}"
                );
            }
            other => panic!("version {v}: expected Invalid, got {other:?}"),
        }
    }
}

#[test]
fn phantom_section_on_measured_modal_is_refused() {
    let mut fx = measured_v8();
    fx.manifest.insert(
        "phantom".into(),
        toml::from_str(
            r#"
kind = "longitudinal_modes"
max_modes = 8
max_partial_hz = 8000.0
dc_block_hz = 20.0
"#,
        )
        .unwrap(),
    );
    let err = fx
        .model()
        .expect_err("[phantom] accepted on measured-modal");
    assert!(
        err.to_string().contains("phantom"),
        "refused for another reason: {err}"
    );

    // phantom.* tensors on a measured-modal model are unexpected tensors
    let mut fx = measured_v8();
    let (name, tensor) = phantom_tensors().remove(0);
    fx.model.insert(name, tensor);
    let err = fx
        .model()
        .expect_err("phantom.* tensor accepted on measured-modal");
    assert!(
        err.to_string()
            .contains("unexpected tensor `phantom.n_modes`"),
        "refused for another reason: {err}"
    );
}

// ---------------------------------------------------------------------------------------------
// Valid v8 models
// ---------------------------------------------------------------------------------------------

#[test]
fn physical_v8_without_phantom_loads() {
    let fx = physical_v8(false);
    let m = fx.model().expect("physical v8 without [phantom] loads");
    assert!(m.manifest().is_physical());
    assert_eq!(m.manifest().format_version, 8);
    let pm = m.manifest().physical().unwrap();
    assert!(pm.phantom.is_none(), "phantom spec must be None");
    assert!(m.physical().unwrap().phantom().is_none());
}

#[test]
fn physical_v8_with_phantom_loads_and_reads_back() {
    let fx = physical_v8(true);
    let m = fx.model().expect("physical v8 with [phantom] loads");
    assert_eq!(m.manifest().format_version, 8);
    let pm = m.manifest().physical().unwrap();
    let spec = pm.phantom.as_ref().expect("phantom spec present");
    assert_eq!(
        *spec,
        PhantomSpec {
            kind: "longitudinal_modes".into(),
            max_modes: R,
            max_partial_hz: 8000.0,
            dc_block_hz: 20.0,
        }
    );
    let ph = m.physical().unwrap().phantom().expect("phantom tensors");
    assert_eq!(ph.spec(), spec);
    assert_eq!(ph.n_modes().shape(), &[K]);
    assert_eq!(ph.freq_hz().shape(), &[K, R]);
    assert_eq!(ph.sigma().shape(), &[K, R]);
    assert_eq!(ph.gain().shape(), &[K, R]);
    assert_eq!(ph.parity().shape(), &[K, R]);
    // key 0 has 2 modes, key 40 none
    assert_eq!(ph.n_modes().at(&[0]), 2);
    assert_eq!(ph.n_modes().at(&[40]), 0);
    // key 0, mode 0: 50 * 1 + 10 * 1 = 60 Hz, sigma 0.6, gain 0.1, parity 0
    assert!((ph.freq_hz().at(&[0, 0]) - 60.0).abs() < 1e-6);
    assert!((ph.sigma().at(&[0, 0]) - 0.6).abs() < 1e-6);
    assert!((ph.gain().at(&[0, 0]) - 0.1).abs() < 1e-6);
    assert_eq!(ph.parity().at(&[0, 0]), 0);
    // key 0, mode 1: parity 1
    assert_eq!(ph.parity().at(&[0, 1]), 1);
    // inactive slots are exact zeros
    assert_eq!(ph.freq_hz().at(&[0, 2]), 0.0);
    assert_eq!(ph.sigma().at(&[40, 0]), 0.0);
    assert_eq!(ph.gain().at(&[87, 7]), 0.0);
    assert_eq!(ph.parity().at(&[50, 3]), 0);
}

#[test]
fn measured_v8_without_phantom_loads() {
    let fx = measured_v8();
    let m = fx.model().expect("measured-modal v8 loads");
    assert!(m.manifest().measured().is_some());
    assert!(m.manifest().physical().is_none());
    assert_eq!(m.manifest().format_version, 8);
}

// ---------------------------------------------------------------------------------------------
// Every [phantom] rule refused
// ---------------------------------------------------------------------------------------------

#[test]
fn phantom_rules_are_refused() {
    let broken: &[(&str, Mutation)] = &[
        // tensor presence is exactly iff [phantom]
        ("phantom tensors without [phantom]", |f| {
            f.manifest.remove("phantom");
        }),
        ("[phantom] without tensors", |f| {
            for name in [
                "phantom.n_modes",
                "phantom.freq_hz",
                "phantom.sigma",
                "phantom.gain",
                "phantom.parity",
            ] {
                f.model.remove(name);
            }
        }),
        ("missing one phantom tensor", |f| {
            f.model.remove("phantom.sigma");
        }),
        // unknown fields
        ("unknown field in [phantom]", |f| {
            f.manifest["phantom"]
                .as_table_mut()
                .unwrap()
                .insert("extra".into(), true.into());
        }),
        ("missing [phantom] field", |f| {
            f.manifest["phantom"]
                .as_table_mut()
                .unwrap()
                .remove("dc_block_hz");
        }),
        // kind
        ("wrong kind", |f| {
            f.manifest["phantom"]["kind"] = "transverse_modes".into();
        }),
        // max_modes in 1..=8
        ("max_modes 0", |f| {
            f.manifest["phantom"]["max_modes"] = 0.into();
        }),
        ("max_modes 9", |f| {
            f.manifest["phantom"]["max_modes"] = 9.into();
        }),
        // max_partial_hz finite in (0, reference_rate_hz / 2)
        ("max_partial_hz 0", |f| {
            f.manifest["phantom"]["max_partial_hz"] = 0.0.into();
        }),
        ("max_partial_hz negative", |f| {
            f.manifest["phantom"]["max_partial_hz"] = (-1.0).into();
        }),
        ("max_partial_hz NaN", |f| {
            f.manifest["phantom"]["max_partial_hz"] = f64::NAN.into();
        }),
        ("max_partial_hz at Nyquist", |f| {
            f.manifest["phantom"]["max_partial_hz"] = 24000.0.into();
        }),
        // dc_block_hz finite in (0, 100]
        ("dc_block_hz 0", |f| {
            f.manifest["phantom"]["dc_block_hz"] = 0.0.into();
        }),
        ("dc_block_hz above 100", |f| {
            f.manifest["phantom"]["dc_block_hz"] = 100.5.into();
        }),
        ("dc_block_hz NaN", |f| {
            f.manifest["phantom"]["dc_block_hz"] = f64::NAN.into();
        }),
        // tensor dtypes and shapes
        ("n_modes wrong dtype", |f| {
            f.model
                .insert("phantom.n_modes".into(), f32s(&[K], &[0.0; K]));
        }),
        ("n_modes wrong shape", |f| {
            f.model
                .insert("phantom.n_modes".into(), u8s(&[K, 2], &[0; K * 2]));
        }),
        ("freq_hz wrong shape", |f| {
            f.model.insert(
                "phantom.freq_hz".into(),
                f32s(&[K, R - 1], &[0.0; K * (R - 1)]),
            );
        }),
        ("freq_hz wrong dtype", |f| {
            f.model
                .insert("phantom.freq_hz".into(), u8s(&[K, R], &[0; K * R]));
        }),
        ("parity wrong dtype", |f| {
            f.model
                .insert("phantom.parity".into(), f32s(&[K, R], &[0.0; K * R]));
        }),
        // n_modes within 0..=max_modes
        ("n_modes above max_modes", |f| {
            f.set_u8("phantom.n_modes", 0, 9)
        }),
        // active-slot values (key 0 has 2 active modes)
        ("active freq 0", |f| {
            f.set_f32("phantom.freq_hz", &[0, 0], 0.0)
        }),
        ("active freq negative", |f| {
            f.set_f32("phantom.freq_hz", &[0, 0], -50.0)
        }),
        ("active freq at Nyquist", |f| {
            f.set_f32("phantom.freq_hz", &[0, 0], 24000.0)
        }),
        ("active freq NaN", |f| {
            f.set_f32("phantom.freq_hz", &[0, 0], f32::NAN)
        }),
        ("active sigma 0", |f| {
            f.set_f32("phantom.sigma", &[0, 0], 0.0)
        }),
        ("active sigma NaN", |f| {
            f.set_f32("phantom.sigma", &[1, 1], f32::NAN)
        }),
        ("active gain negative", |f| {
            f.set_f32("phantom.gain", &[0, 0], -0.1)
        }),
        ("active gain NaN", |f| {
            f.set_f32("phantom.gain", &[1, 0], f32::NAN)
        }),
        ("active parity 2", |f| f.set_u8("phantom.parity", 0, 2)),
        // inactive slots (key 40 has 0 modes) must be exact zeros
        ("inactive freq non-zero", |f| {
            f.set_f32("phantom.freq_hz", &[40, 0], 100.0)
        }),
        ("inactive sigma non-zero", |f| {
            f.set_f32("phantom.sigma", &[40, 0], 1.0)
        }),
        ("inactive gain non-zero", |f| {
            f.set_f32("phantom.gain", &[40, 0], 0.5)
        }),
        ("inactive parity non-zero", |f| {
            f.set_u8("phantom.parity", 40 * R, 1)
        }),
    ];
    for &(what, mutate) in broken {
        let mut fx = physical_v8(true);
        mutate(&mut fx);
        match fx.model() {
            Err(e) => {
                assert!(
                    e.to_string().contains("phantom"),
                    "{what}: refused for another reason: {e}"
                );
            }
            Ok(_) => panic!("{what}: accepted"),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The committed v8 model directories
// ---------------------------------------------------------------------------------------------

#[test]
fn committed_v8_measured_model_loads_without_phantom() {
    let dir = repo_dir("models/piano/salamander-c5/2026-12-17");
    let m = PianoModelV8::load(&dir).expect("committed measured-modal v8 model loads");
    assert_eq!(m.manifest().format_version, 8);
    assert!(m.manifest().measured().is_some());
    assert!(m.manifest().physical().is_none());
}

#[test]
fn committed_v8_physical_model_loads_with_phantom() {
    let dir = repo_dir("models/piano/salamander-c5-physical/2026-12-10");
    let m = PianoModelV8::load(&dir).expect("committed physical v8 model loads");
    assert_eq!(m.manifest().format_version, 8);
    let pm = m.manifest().physical().expect("physical manifest");
    let spec = pm
        .phantom
        .as_ref()
        .expect("the committed model has [phantom]");
    assert_eq!(spec.kind, "longitudinal_modes");
    assert!((1..=8).contains(&spec.max_modes));
    assert!(spec.max_partial_hz > 0.0 && spec.max_partial_hz < 24000.0);
    assert!(spec.dc_block_hz > 0.0 && spec.dc_block_hz <= 100.0);
    let ph = m.physical().unwrap().phantom().expect("phantom tensors");
    assert_eq!(ph.spec(), spec);
    assert_eq!(ph.n_modes().shape(), &[88]);
    // at least the bass keys carry longitudinal modes
    assert!(
        (0..40).any(|k| ph.n_modes().at(&[k]) > 0),
        "no bass phantom modes"
    );
    // treble C6 (index 63) has none
    assert_eq!(ph.n_modes().at(&[84 - 21]), 0);
}
