//! T-015, T-042, T-050, T-035, T-063: the v8 piano model file. A small valid model built in memory loads; every validation
//! rule refuses one broken fixture with `Error::Invalid` (or `Error::Manifest` for schema
//! errors); the committed `salamander-c5` model and its golden vectors load. The `[phantom]`
//! rules of `physical` are covered by `piano_v8_phantom_spec.rs`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use instruments_model_format::{Error, Result};
use instruments_piano::model_file::{EventKind, PianoGolden, PianoModelV8};
use safetensors::Dtype;
use safetensors::tensor::TensorView;

const K: usize = 88;
const S: usize = 3;
const Q: usize = 1;
const P: usize = 4;
const V: usize = 2;
const C: usize = 2;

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
    golden: BTreeMap<String, Tensor>,
    manifest: toml::Table,
    /// Write the manifest's [tensors] table from the model (false: keep `manifest["tensors"]`).
    generate_table: bool,
}

const MANIFEST: &str = r#"
format = "piano-modal"
format_version = 8
model = "measured-modal"
name = "small"
model_version = "2026-12-01"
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
tasks = ["T-015"]
[golden]
rate_hz = 48000
seconds = 0.01
max_abs_error_rel_peak = 1e-4
block_sizes = [1, 64, 513]
[attack]
kind = "noise_bands"
step_s = 0.01
"#;

/// The attack's sizes in the fixture: K' keys, B bands, T points (as the Julia test's).
const AK: usize = 3;
const AB: usize = 3;
const AT: usize = 5;

impl Fixture {
    /// The same small piano as the Julia tests (`training/test/pianomodelfile.jl`).
    fn small() -> Self {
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
        let mut f = vec![0.0f32; K * S * Q * P];
        let mut d = f.clone();
        let mut dd = vec![0.0f32; K * S * P];
        let mut e = vec![0.0f32; V * K * S * Q * P];
        let mut g = vec![0.0f32; C * K * S * Q * P * 2];
        for k in 0..K {
            for s in 0..S {
                for p in 0..usize::from(np[k * S + s]) {
                    let f0 = 27.5 * 2f32.powf(k as f32 / 12.0);
                    let i = offset(&[K, S, Q, P], &[k, s, 0, p]);
                    f[i] = (p + 1) as f32 * f0 + 0.1 * (s + 1) as f32;
                    d[i] = 0.5 + 0.1 * (p + 1) as f32 + 0.2 * (s + 1) as f32;
                    dd[offset(&[K, S, P], &[k, s, p])] = d[i].max(23.0);
                    for (l, base) in [-20.0f32, -10.0].into_iter().enumerate() {
                        e[offset(&[V, K, S, Q, P], &[l, k, s, 0, p])] = base - 3.0 * (p + 1) as f32;
                    }
                    for (c, (re, im)) in [(0.5, 0.1), (0.4, -0.2)].into_iter().enumerate() {
                        g[offset(&[C, K, S, Q, P, 2], &[c, k, s, 0, p, 0])] = re;
                        g[offset(&[C, K, S, Q, P, 2], &[c, k, s, 0, p, 1])] = im;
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
        let contact: Vec<f32> = (0..V * K)
            .map(|i| 0.004 - 0.00003 * (i % K) as f32)
            .collect();
        model.insert("key.contact_s".into(), f32s(&[V, K], &contact));
        model.insert("string.n_partials".into(), u16s(&[K, S], &np));
        model.insert("partial.freq_hz".into(), f32s(&[K, S, Q, P], &f));
        model.insert("partial.decay".into(), f32s(&[K, S, Q, P], &d));
        model.insert("partial.damped_decay".into(), f32s(&[K, S, P], &dd));
        model.insert("partial.excite_db".into(), f32s(&[V, K, S, Q, P], &e));
        model.insert("partial.out_gain".into(), f32s(&[C, K, S, Q, P, 2], &g));
        model.insert("velocity.layers".into(), f32s(&[V], &[40.0, 100.0]));
        model.insert("curve.cents_et.knots".into(), f32s(&[K], &keys));
        model.insert("curve.cents_et.values".into(), f32s(&[K], &[0.0; K]));
        model.insert("attack.keys".into(), u8s(&[AK], &[36, 60, 96]));
        model.insert(
            "attack.band_hz".into(),
            f32s(&[AB], &[100.0, 1000.0, 8000.0]),
        );
        let mut power = Vec::with_capacity(V * AK * C * AB * AT);
        for v in 1..=V {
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
        model.insert("attack.power_db".into(), f32s(&[V, AK, C, AB, AT], &power));
        let mut golden = BTreeMap::new();
        golden.insert("events.sample".into(), u32s(&[4], &[0, 0, 100, 200]));
        golden.insert("events.kind".into(), u8s(&[4], &[3, 1, 2, 4]));
        golden.insert("events.key".into(), u8s(&[4], &[0, 60, 60, 0]));
        golden.insert("events.velocity".into(), f32s(&[4], &[0.0, 64.5, 0.0, 0.0]));
        golden.insert("output".into(), f32s(&[480, 2], &[0.0; 960]));
        Self {
            model,
            golden,
            manifest: MANIFEST.parse().unwrap(),
            generate_table: true,
        }
    }

    fn set_f32(&mut self, name: &str, idx: &[usize], x: f32) {
        let t = self.model.get_mut(name).unwrap();
        let o = 4 * offset(&t.shape, idx);
        t.bytes[o..o + 4].copy_from_slice(&x.to_le_bytes());
    }

    fn set_golden_u8(&mut self, name: &str, i: usize, x: u8) {
        self.golden.get_mut(name).unwrap().bytes[i] = x;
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

    fn golden(&self) -> Result<PianoGolden> {
        let model = self.model()?;
        PianoGolden::from_bytes(&serialize(&self.golden), model.manifest())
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

#[test]
fn small_model_loads() {
    let fx = Fixture::small();
    let m = fx.model().unwrap();
    let dm = m.measured().unwrap();
    let mm = m.manifest().measured().unwrap();
    assert_eq!(m.manifest().max_partials, P);
    assert_eq!(dm.out_gain().shape(), &[C, K, S, Q, P, 2]);
    assert_eq!(m.n_partials().at(&[0, 0]), 4);
    assert_eq!(m.n_partials().at(&[87, 2]), 2);
    // A0, partial 2, string 1: 2 · 27.5 + 0.1
    assert!((m.freq_hz().at(&[0, 0, 0, 1]) - 55.1).abs() < 1e-4);
    assert_eq!(dm.out_gain().at(&[1, 5, 2, 0, 0, 1]), -0.2);
    assert_eq!(
        dm.excite_db().row(&[1, 0, 0, 0]),
        &[-13.0, -16.0, -19.0, -22.0]
    );
    assert_eq!(dm.velocity_layers().data(), &[40.0, 100.0]);
    assert_eq!(dm.contact_s().shape(), &[V, K]);
    assert_eq!(dm.contact_s().at(&[1, 0]), 0.004);
    assert_eq!(m.curves()["cents_et"].knots.len(), K);
    // T-035: the tilt's slope, linear between the knots and held outside them
    let e = &mm.excitation;
    assert_eq!(e.below_first_layer_tilt_pivot_octaves, 0.25);
    for (midi, s) in [
        (21.0, 0.1),
        (36.0, 0.1),
        (48.0, 0.2),
        (60.0, 0.3),
        (75.0, 0.15),
        (90.0, 0.0),
        (108.0, 0.0),
    ] {
        assert!(
            (e.tilt_at(midi) - s).abs() < 1e-12,
            "MIDI {midi}: {}",
            e.tilt_at(midi)
        );
    }
    assert_eq!(PianoModelV8::key_index(21), Some(0));
    assert_eq!(PianoModelV8::key_index(109), None);
    let g = fx.golden().unwrap();
    assert_eq!(g.events().len(), 4);
    assert_eq!(g.events()[1].kind, EventKind::NoteOn);
    assert_eq!(g.events()[1].velocity, 64.5);
    assert_eq!(g.output().shape(), &[480, 2]);
    // T-063: the attack
    assert_eq!(m.manifest().attack.as_ref().unwrap().step_s, 0.01);
    let a = m.attack().unwrap();
    assert_eq!(a.keys().data(), &[36, 60, 96]);
    assert_eq!(a.power_db().shape(), &[V, AK, C, AB, AT]);
    // v 2, key 1, channel 2, band 3, point 4 (1-based): −40 − 6 − 1 − 2 − 3 − 8
    assert_eq!(a.power_db().at(&[1, 0, 1, 2, 3]), -60.0);
}

#[test]
fn a_model_without_attack_loads() {
    let mut fx = Fixture::small();
    fx.manifest.remove("attack");
    for name in ["attack.keys", "attack.band_hz", "attack.power_db"] {
        fx.model.remove(name);
    }
    assert!(fx.model().unwrap().attack().is_none());
}

type Mutation = fn(&mut Fixture);

/// Each must be refused; the bool says whether it is a schema error (`Error::Manifest`).
const BROKEN: &[(&str, bool, Mutation)] = &[
    ("missing tensor", false, |f| {
        f.model.remove("partial.decay");
    }),
    ("wrong dtype", false, |f| {
        f.model
            .insert("key.has_damper".into(), f32s(&[K], &[1.0; K]));
    }),
    ("wrong shape", false, |f| {
        f.model
            .insert("velocity.layers".into(), f32s(&[3], &[40.0, 80.0, 100.0]));
    }),
    ("unexpected tensor", false, |f| {
        f.model
            .insert("partial.extra".into(), f32s(&[3], &[0.0; 3]));
    }),
    ("curve without values", false, |f| {
        f.model.remove("curve.cents_et.values");
    }),
    ("manifest/header mismatch", false, |f| {
        let mut m: toml::Table = f.manifest_text().parse().unwrap();
        m["tensors"]["velocity.layers"]["shape"] = toml::Value::Array(vec![3.into()]);
        f.manifest = m;
        f.generate_table = false;
    }),
    ("wrong format", false, |f| {
        f.manifest.insert("format".into(), "piano".into());
    }),
    ("wrong version", false, |f| {
        f.manifest.insert("format_version".into(), 0.into());
    }),
    ("version 1", false, |f| {
        f.manifest.insert("format_version".into(), 1.into());
    }),
    ("version 2", false, |f| {
        f.manifest.insert("format_version".into(), 2.into());
    }),
    ("version 3", false, |f| {
        f.manifest.insert("format_version".into(), 3.into());
    }),
    ("version 4", false, |f| {
        f.manifest.insert("format_version".into(), 4.into());
    }),
    ("version 5", false, |f| {
        f.manifest.insert("format_version".into(), 5.into());
    }),
    ("version 6", false, |f| {
        f.manifest.insert("format_version".into(), 6.into());
    }),
    ("version 7", false, |f| {
        f.manifest.insert("format_version".into(), 7.into());
    }),
    // T-063: the attack
    ("attack table without tensors", false, |f| {
        f.model.remove("attack.power_db");
    }),
    ("attack tensors without table", false, |f| {
        f.manifest.remove("attack");
    }),
    ("attack kind", false, |f| {
        f.manifest["attack"]["kind"] = "sample".into();
    }),
    ("attack step 0", false, |f| {
        f.manifest["attack"]["step_s"] = 0.0.into();
    }),
    ("attack step too long", false, |f| {
        f.manifest["attack"]["step_s"] = 0.5.into();
    }),
    ("attack unknown field", true, |f| {
        f.manifest["attack"]
            .as_table_mut()
            .unwrap()
            .insert("seed".into(), 1.into());
    }),
    ("attack shape", false, |f| {
        f.model.insert(
            "attack.power_db".into(),
            f32s(&[V, 2, C, AB, AT], &[0.0; V * 2 * C * AB * AT]),
        );
    }),
    ("attack one point", false, |f| {
        f.model.insert(
            "attack.power_db".into(),
            f32s(&[V, AK, C, AB, 1], &[0.0; V * AK * C * AB]),
        );
    }),
    ("attack keys dtype", false, |f| {
        f.model
            .insert("attack.keys".into(), f32s(&[AK], &[36.0, 60.0, 96.0]));
    }),
    ("attack keys not increasing", false, |f| {
        f.model.get_mut("attack.keys").unwrap().bytes[1] = 36;
    }),
    ("attack key off the keyboard", false, |f| {
        f.model.get_mut("attack.keys").unwrap().bytes[0] = 20;
    }),
    ("attack band at Nyquist", false, |f| {
        f.set_f32("attack.band_hz", &[2], 24000.0)
    }),
    ("attack bands not increasing", false, |f| {
        f.set_f32("attack.band_hz", &[1], 100.0)
    }),
    ("attack NaN", false, |f| {
        f.set_f32("attack.power_db", &[0, 1, 0, 1, 2], f32::NAN)
    }),
    ("attack too loud", false, |f| {
        f.set_f32("attack.power_db", &[1, 0, 1, 0, 0], 61.0)
    }),
    ("negative slope below the first layer", false, |f| {
        f.manifest["excitation"]["below_first_layer_db_per_velocity"] = (-0.1).into();
    }),
    ("v3 manifest without the tilt", true, |f| {
        let e = f.manifest["excitation"].as_table_mut().unwrap();
        e.remove("below_first_layer_tilt_knots");
        e.remove("below_first_layer_tilt_db_per_octave_per_velocity");
        e.remove("below_first_layer_tilt_pivot_octaves");
    }),
    ("negative tilt", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"][1] =
            (-0.01).into();
    }),
    ("NaN tilt", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"][0] =
            f64::NAN.into();
    }),
    ("tilt values not one per knot", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"]
            .as_array_mut()
            .unwrap()
            .pop();
    }),
    ("no tilt knots", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_knots"] = toml::Value::Array(vec![]);
        f.manifest["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"] =
            toml::Value::Array(vec![]);
    }),
    ("tilt knots not increasing", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_knots"][1] = 36.0.into();
    }),
    ("tilt knot outside the keyboard", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_knots"][2] = 109.0.into();
    }),
    // review (Codex, 2026-12-04): values large enough to overflow the engine's f32 tables
    ("huge tilt", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_db_per_octave_per_velocity"][1] =
            1e40.into();
    }),
    ("huge level slope", false, |f| {
        f.manifest["excitation"]["below_first_layer_db_per_velocity"] = 1e40.into();
    }),
    ("pivot beyond the partials", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_pivot_octaves"] = 30.0.into();
    }),
    ("negative pivot", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_pivot_octaves"] = (-0.5).into();
    }),
    ("Inf pivot", false, |f| {
        f.manifest["excitation"]["below_first_layer_tilt_pivot_octaves"] = f64::INFINITY.into();
    }),
    ("old slope field", true, |f| {
        let e = f.manifest["excitation"].as_table_mut().unwrap();
        e.remove("below_first_layer_db_per_velocity");
        e.insert("below_first_layer_db_per_decade".into(), 40.0.into());
    }),
    ("impulse excitation", false, |f| {
        f.manifest["excitation"]
            .as_table_mut()
            .unwrap()
            .insert("kind".into(), "impulse".into());
    }),
    ("missing contact", false, |f| {
        f.model.remove("key.contact_s");
    }),
    ("contact shape", false, |f| {
        f.model
            .insert("key.contact_s".into(), f32s(&[K], &[0.002; K]));
    }),
    ("contact 0", false, |f| {
        f.set_f32("key.contact_s", &[1, 5], 0.0)
    }),
    ("contact too long", false, |f| {
        f.set_f32("key.contact_s", &[0, 5], 0.02)
    }),
    ("contact NaN", false, |f| {
        f.set_f32("key.contact_s", &[0, 87], f32::NAN)
    }),
    ("wrong model kind", false, |f| {
        f.manifest.insert("model".into(), "waveguide".into());
    }),
    ("unknown field", true, |f| {
        f.manifest.insert("status".into(), "draft".into());
    }),
    ("unknown sub-field", true, |f| {
        f.manifest["damper"]
            .as_table_mut()
            .unwrap()
            .insert("rule".into(), "prose".into());
    }),
    ("missing field", true, |f| {
        f.manifest.remove("fit");
    }),
    ("wrong key count", false, |f| {
        f.manifest["keys"]
            .as_table_mut()
            .unwrap()
            .insert("count".into(), 87.into());
    }),
    ("components count", false, |f| {
        f.manifest.insert(
            "components".into(),
            toml::Value::Array(vec!["a".into(), "b".into()]),
        );
    }),
    ("excitation kind", false, |f| {
        f.manifest["excitation"]
            .as_table_mut()
            .unwrap()
            .insert("kind".into(), "pulse".into());
    }),
    ("no licence", false, |f| {
        f.manifest.insert("license".into(), "".into());
    }),
    ("n_partials 0", false, |f| {
        let t = f.model.get_mut("string.n_partials").unwrap();
        t.bytes[2 * offset(&[K, S], &[4, 0])..][..2].copy_from_slice(&0u16.to_le_bytes());
    }),
    ("n_partials > P", false, |f| {
        let t = f.model.get_mut("string.n_partials").unwrap();
        t.bytes[2 * offset(&[K, S], &[4, 0])..][..2].copy_from_slice(&5u16.to_le_bytes());
    }),
    ("NaN gain", false, |f| {
        f.set_f32("partial.out_gain", &[0, 2, 0, 0, 0, 1], f32::NAN)
    }),
    ("Inf excitation", false, |f| {
        f.set_f32("partial.excite_db", &[1, 2, 0, 0, 0], f32::INFINITY)
    }),
    ("decay <= 0", false, |f| {
        f.set_f32("partial.decay", &[9, 1, 0, 0], 0.0)
    }),
    ("damped below free", false, |f| {
        f.set_f32("partial.damped_decay", &[9, 1, 0], 0.1)
    }),
    ("frequency at Nyquist", false, |f| {
        f.set_f32("partial.freq_hz", &[87, 0, 0, 0], 24000.0)
    }),
    ("non-zero invalid partial", false, |f| {
        f.set_f32("partial.excite_db", &[0, 87, 0, 0, 3], -3.0)
    }),
    ("layers not increasing", false, |f| {
        f.model
            .insert("velocity.layers".into(), f32s(&[V], &[100.0, 40.0]));
    }),
    ("layer above 127", false, |f| {
        f.model
            .insert("velocity.layers".into(), f32s(&[V], &[40.0, 128.0]));
    }),
    ("has_damper 2", false, |f| {
        f.model.get_mut("key.has_damper").unwrap().bytes[0] = 2
    }),
];

/// Golden fixtures that must be refused (the model itself is valid).
const BROKEN_GOLDEN: &[(&str, Mutation)] = &[
    ("golden kind", |f| f.set_golden_u8("events.kind", 1, 8)),
    ("golden key", |f| f.set_golden_u8("events.key", 1, 10)),
    ("golden velocity", |f| {
        f.golden
            .insert("events.velocity".into(), f32s(&[4], &[0.0; 4]));
    }),
    ("golden order", |f| {
        f.golden
            .insert("events.sample".into(), u32s(&[4], &[0, 300, 100, 200]));
    }),
    ("golden old dtype", |f| {
        f.golden.insert(
            "events.sample".into(),
            f32s(&[4], &[0.0, 0.0, 100.0, 200.0]),
        );
    }),
    ("golden output shape", |f| {
        f.golden
            .insert("output".into(), f32s(&[479, 2], &[0.0; 958]));
    }),
    ("golden event beyond output", |f| {
        f.golden
            .insert("events.sample".into(), u32s(&[4], &[0, 0, 100, 480]));
    }),
    ("golden unexpected tensor", |f| {
        f.golden.insert("events".into(), f32s(&[4], &[0.0; 4]));
    }),
    ("golden without table", |f| {
        f.manifest.remove("golden");
    }),
];

/// What each refusal's message must contain (so a fixture cannot pass by tripping another rule).
const EXPECT: &[(&str, &str)] = &[
    ("missing tensor", "missing tensor `partial.decay`"),
    ("wrong dtype", "`key.has_damper` has dtype F32"),
    (
        "wrong shape",
        "`velocity.layers` has shape [3], expected [2]",
    ),
    ("unexpected tensor", "unexpected tensor `partial.extra`"),
    (
        "curve without values",
        "missing tensor `curve.cents_et.values`",
    ),
    ("manifest/header mismatch", "[tensors] table"),
    ("wrong format", "format must be"),
    ("wrong version", "format_version must be 8, 9, 10 or 11"),
    ("version 1", "format_version must be 8, 9, 10 or 11"),
    ("version 2", "format_version must be 8, 9, 10 or 11"),
    ("version 3", "format_version must be 8, 9, 10 or 11"),
    ("version 4", "format_version must be 8, 9, 10 or 11"),
    ("version 5", "format_version must be 8, 9, 10 or 11"),
    ("version 6", "format_version must be 8, 9, 10 or 11"),
    ("version 7", "format_version must be 8, 9, 10 or 11"),
    (
        "attack table without tensors",
        "missing tensor `attack.power_db`",
    ),
    (
        "attack tensors without table",
        "without [attack] in the manifest",
    ),
    ("attack kind", "attack.kind"),
    ("attack step 0", "attack.step_s"),
    ("attack step too long", "attack.step_s"),
    ("attack unknown field", "unknown field `seed`"),
    ("attack shape", "`attack.power_db` has shape"),
    ("attack one point", "at least 2 time points"),
    ("attack keys dtype", "`attack.keys` has dtype F32"),
    (
        "attack keys not increasing",
        "attack.keys must be strictly increasing",
    ),
    (
        "attack key off the keyboard",
        "attack.keys must be strictly increasing",
    ),
    ("attack band at Nyquist", "attack.band_hz"),
    ("attack bands not increasing", "attack.band_hz"),
    ("attack NaN", "attack.power_db must be finite"),
    ("attack too loud", "attack.power_db must be finite"),
    (
        "negative slope below the first layer",
        "below_first_layer_db_per_velocity must be finite and in [0, 10]",
    ),
    ("v3 manifest without the tilt", "below_first_layer_tilt"),
    (
        "negative tilt",
        "below_first_layer_tilt_db_per_octave_per_velocity must be one finite value in [0, 10] per knot",
    ),
    (
        "NaN tilt",
        "below_first_layer_tilt_db_per_octave_per_velocity must be one finite value in [0, 10] per knot",
    ),
    (
        "tilt values not one per knot",
        "below_first_layer_tilt_db_per_octave_per_velocity must be one finite value in [0, 10] per knot",
    ),
    (
        "no tilt knots",
        "below_first_layer_tilt_knots must be a non-empty",
    ),
    (
        "tilt knots not increasing",
        "below_first_layer_tilt_knots must be a non-empty",
    ),
    (
        "tilt knot outside the keyboard",
        "below_first_layer_tilt_knots must be a non-empty",
    ),
    (
        "huge tilt",
        "below_first_layer_tilt_db_per_octave_per_velocity must be one finite value in [0, 10] per knot",
    ),
    (
        "huge level slope",
        "below_first_layer_db_per_velocity must be finite and in [0, 10]",
    ),
    (
        "pivot beyond the partials",
        "below_first_layer_tilt_pivot_octaves must be finite and in [0, log2(max_partials)]",
    ),
    (
        "negative pivot",
        "below_first_layer_tilt_pivot_octaves must be finite and in [0, log2(max_partials)]",
    ),
    (
        "Inf pivot",
        "below_first_layer_tilt_pivot_octaves must be finite and in [0, log2(max_partials)]",
    ),
    ("old slope field", "below_first_layer_db_per_decade"),
    (
        "impulse excitation",
        "excitation.kind must be \"hann_contact\"",
    ),
    ("missing contact", "missing tensor `key.contact_s`"),
    (
        "contact shape",
        "`key.contact_s` has shape [88], expected [2, 88]",
    ),
    ("contact 0", "key.contact_s at layer 2, key 26 is 0"),
    (
        "contact too long",
        "key.contact_s at layer 1, key 26 is 0.02",
    ),
    ("contact NaN", "key.contact_s at layer 1, key 108 is NaN"),
    ("wrong model kind", "model must be"),
    ("unknown field", "status"),
    ("unknown sub-field", "rule"),
    ("missing field", "fit"),
    ("wrong key count", "keys must be"),
    ("components count", "components must name"),
    ("excitation kind", "excitation.kind"),
    ("no licence", "license"),
    ("n_partials 0", "string.n_partials"),
    ("n_partials > P", "string.n_partials"),
    (
        "NaN gain",
        "partial.out_gain at key 23, string 1, partial 1",
    ),
    (
        "Inf excitation",
        "partial.excite_db at key 23, string 1, partial 1",
    ),
    ("decay <= 0", "partial.decay at key 30, string 2, partial 1"),
    (
        "damped below free",
        "partial.damped_decay at key 30, string 2, partial 1",
    ),
    (
        "frequency at Nyquist",
        "partial.freq_hz at key 108, string 1, partial 1",
    ),
    (
        "non-zero invalid partial",
        "invalid partial at key 108, string 1, partial 4",
    ),
    ("layers not increasing", "velocity.layers"),
    ("layer above 127", "velocity.layers"),
    ("has_damper 2", "key.has_damper"),
    ("golden kind", "has kind 8"),
    ("golden key", "has key 10"),
    ("golden velocity", "has velocity 0"),
    ("golden order", "time order"),
    ("golden old dtype", "`events.sample` has dtype F32"),
    ("golden output shape", "`output` has shape [479, 2]"),
    ("golden event beyond output", "beyond the output"),
    ("golden unexpected tensor", "unexpected tensor `events`"),
    ("golden without table", "without a [golden] table"),
];

fn expect(what: &str) -> &'static str {
    EXPECT
        .iter()
        .find(|(w, _)| *w == what)
        .unwrap_or_else(|| panic!("no EXPECT for {what}"))
        .1
}

#[test]
fn rejects_excitation_that_overflows_at_the_soft_endpoint() {
    let mut fx = Fixture::small();
    let excitation = fx.manifest["excitation"].as_table_mut().unwrap();
    excitation.insert(
        "below_first_layer_tilt_db_per_octave_per_velocity".into(),
        vec![10.0, 10.0, 10.0].into(),
    );
    excitation.insert("below_first_layer_tilt_pivot_octaves".into(), 2.0.into());
    fx.set_f32("velocity.layers", &[0], 80.0);

    let Err(error) = fx.model() else {
        panic!("accepted overflowing excitation")
    };
    let error = error.to_string();
    assert!(
        error.contains("excitation exceeds the f32 amplitude limit"),
        "{error}"
    );
}

#[test]
fn broken_models_are_refused() {
    for &(what, schema, mutate) in BROKEN {
        let mut fx = Fixture::small();
        mutate(&mut fx);
        let msg = match fx.model() {
            Ok(_) => panic!("{what}: accepted"),
            Err(Error::Manifest(e)) if schema => e.to_string(),
            Err(Error::Invalid(msg)) if !schema => msg,
            Err(e) => panic!("{what}: wrong kind of error: {e}"),
        };
        assert!(
            msg.contains(expect(what)),
            "{what}: refused for another reason: {msg}"
        );
    }
}

#[test]
fn broken_golden_files_are_refused() {
    for &(what, mutate) in BROKEN_GOLDEN {
        let mut fx = Fixture::small();
        mutate(&mut fx);
        match fx.golden() {
            Err(Error::Invalid(msg)) => {
                assert!(
                    msg.contains(expect(what)),
                    "{what}: refused for another reason: {msg}"
                )
            }
            other => panic!("{what}: expected Invalid, got {other:?}"),
        }
    }
}

#[test]
fn malformed_safetensors_is_refused() {
    let fx = Fixture::small();
    let mut bytes = serialize(&fx.model);
    bytes.truncate(bytes.len() - 1);
    assert!(matches!(
        PianoModelV8::from_bytes(&fx.manifest_text(), &bytes),
        Err(Error::SafeTensors { .. })
    ));
}

fn salamander() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../models/piano/salamander-c5/2026-12-18")
}

#[test]
fn committed_salamander_model_loads() {
    let dir = salamander();
    let m = PianoModelV8::load(&dir).unwrap();
    let man = m.manifest();
    let mm = man.measured().unwrap();
    let dm = m.measured().unwrap();
    assert_eq!(
        (man.name.as_str(), man.max_strings, man.polarisations),
        ("salamander-c5", 4, 1)
    );
    assert_eq!(
        (man.max_partials, mm.velocity_layers, man.channels),
        (105, 6, 2) // T-109: the low bass up to 5 kHz, 105 partials at A0
    );
    assert_eq!(dm.excite_db().shape(), &[6, 88, 4, 1, 105]);
    // T-062's fast fourth component: partials 1–2 at most, at C3 (MIDI 48) both
    let np = m.n_partials();
    assert!((0..88).all(|k| np.at(&[k, 3]) <= 2));
    assert_eq!(np.at(&[27, 3]), 2);
    // T-064: Salamander v1 and v2 as layers of their own below T-038's four
    assert_eq!(
        dm.velocity_layers().data(),
        &[13.5, 30.5, 40.0, 60.5, 92.5, 124.0]
    );
    // A0's fundamental: 27.5 Hz within its stretch (a few cents)
    let f = m.freq_hz().at(&[0, 0, 0, 0]);
    assert!((f / 27.5 - 1.0).abs() < 0.01, "A0 f1 = {f}");
    // no dampers from F#6 (MIDI 90) up
    assert_eq!(m.has_damper().at(&[68]), 1);
    assert_eq!(m.has_damper().at(&[69]), 0);
    // fitted dampers (T-039): damped T60 of about 1–3 s, and the law's curves
    assert!(!m.manifest().damper.placeholder);
    assert_eq!(m.manifest().damper.damped_t60_s, None);
    let t60 = 3.0 * 10f32.ln() / dm.damped_decay().at(&[39, 1, 0]); // C4, slow component, partial 1
    assert!((1.0..3.0).contains(&t60), "C4 damped T60 = {t60}");
    assert_eq!(m.curves().len(), 8);
    // hammer contact (T-042's law): 4 ms at A0 to 1 ms at C8, longer for the quietest fitted
    // layer (v4, index 2; T-064's v1 and v2 below it hold its contact)
    let tc = dm.contact_s();
    assert_eq!(tc.shape(), &[6, 88]);
    assert!(tc.at(&[2, 0]) > tc.at(&[5, 0]) && tc.at(&[3, 0]) > tc.at(&[3, 87]));
    assert!(tc.at(&[0, 0]) == tc.at(&[2, 0]) && tc.at(&[1, 0]) == tc.at(&[2, 0]));
    assert!(
        (0.0025..=0.005).contains(&tc.at(&[3, 0])),
        "A0 {}",
        tc.at(&[3, 0])
    );
    assert!(
        (0.0007..=0.0015).contains(&tc.at(&[3, 87])),
        "C8 {}",
        tc.at(&[3, 87])
    );

    let g = PianoGolden::load(&dir, &m).unwrap();
    assert_eq!(g.events().len(), 25); // T-035 added two soft notes below the first layer
    assert_eq!(g.output().shape(), &[96000, 2]);
    assert_eq!(g.spec().block_sizes, vec![1, 64, 513]);
    // T-063: the attack, 30 sampled keys, 28 third-octave bands, 0.5 s in 10 ms steps
    let a = m.attack().expect("the attack");
    assert_eq!(a.power_db().shape(), &[6, 30, 2, 28, 51]);
    assert_eq!(m.manifest().attack.as_ref().unwrap().step_s, 0.01);
    let peak = g.output().data().iter().fold(0f32, |a, x| a.max(x.abs()));
    // 1.08 since T-062 (the fast component gives back the bass's early fundamental, P-007;
    // 0.85 before), 1.11 with T-063's attack, 1.20 with T-109's fast partial 1 at the top keys
    assert!((1.0..1.3).contains(&peak), "golden peak {peak}");
}

#[test]
fn missing_directory_is_an_io_error() {
    assert!(matches!(
        PianoModelV8::load(&salamander().join("nope")),
        Err(Error::Io { .. })
    ));
}

#[test]
fn mechanical_noise_tables_are_optional_and_validated() {
    fn fixture() -> Fixture {
        let mut f = Fixture::small();
        f.manifest.insert(
            "noises".into(),
            toml::Value::Table(
                toml::from_str(
                    r#"
kind = "noise_bands"
step_s = 0.01
release_vel_track = 0.82
release_hold_decay_db_per_s = 2.0
release_max_hold_decay_db = 20.0
pedal_breath_rise_s = 0.02
"#,
                )
                .unwrap(),
            ),
        );
        f.model
            .insert("noise.band_hz".into(), f.model["attack.band_hz"].clone());
        f.model
            .insert("noise.release_keys".into(), u8s(&[2], &[36, 96]));
        f.model.insert(
            "noise.release_power_db".into(),
            f32s(&[2, C, AB, 2], &[-40.0; 2 * C * AB * 2]),
        );
        for name in ["noise.pedal_down_power_db", "noise.pedal_up_power_db"] {
            f.model
                .insert(name.into(), f32s(&[C, AB, 2], &[-40.0; C * AB * 2]));
        }
        let shape = f.model["partial.freq_hz"].shape.clone();
        f.model.insert(
            "noise.pedal_breath_excite_db".into(),
            f32s(&shape, &vec![0.0; shape.iter().product()]),
        );
        f
    }
    assert!(Fixture::small().model().unwrap().noises().is_none());
    let f = fixture();
    let m = f.model().unwrap();
    let n = m.noises().unwrap();
    assert_eq!(n.band_hz(), m.attack().unwrap().band_hz());
    assert_eq!(n.release_keys().data(), &[36, 96]);
    assert_eq!(n.release_power_db().shape(), &[2, C, AB, 2]);
    assert_eq!(n.pedal_down_power_db().shape(), &[C, AB, 2]);
    assert_eq!(n.pedal_up_power_db().shape(), &[C, AB, 2]);
    assert_eq!(n.pedal_breath_excite_db().shape(), m.freq_hz().shape());

    let broken: &[Mutation] = &[
        |f| {
            f.manifest.remove("noises");
        },
        |f| {
            f.manifest["noises"]["kind"] = "samples".into();
        },
        |f| {
            f.manifest["noises"]["step_s"] = 0.0.into();
        },
        |f| {
            f.manifest["noises"]["release_vel_track"] = 1.01.into();
        },
        |f| {
            f.manifest["noises"]["release_hold_decay_db_per_s"] = (-1.0).into();
        },
        |f| {
            f.manifest["noises"]["release_max_hold_decay_db"] = 61.0.into();
        },
        |f| {
            f.manifest["noises"]["pedal_breath_rise_s"] = 0.21.into();
        },
        |f| {
            f.manifest["noises"]
                .as_table_mut()
                .unwrap()
                .insert("extra".into(), true.into());
        },
        |f| {
            f.model.remove("noise.pedal_up_power_db");
        },
        |f| f.set_f32("noise.band_hz", &[0], 101.0),
        |f| {
            f.model
                .insert("noise.release_keys".into(), u8s(&[2], &[60, 59]));
        },
        |f| {
            f.model
                .insert("noise.release_keys".into(), u8s(&[2], &[20, 96]));
        },
        |f| {
            f.model.insert(
                "noise.release_power_db".into(),
                f32s(&[2, C, AB, 1], &[0.0; 2 * C * AB]),
            );
        },
        |f| f.set_f32("noise.release_power_db", &[1, 0, 0, 0], f32::NAN),
        |f| f.set_f32("noise.pedal_down_power_db", &[0, 0, 0], f32::INFINITY),
        |f| f.set_f32("noise.pedal_up_power_db", &[0, 0, 0], 61.0),
        |f| f.set_f32("noise.pedal_breath_excite_db", &[0, 0, 0, 0], 61.0),
        |f| f.set_f32("noise.pedal_breath_excite_db", &[87, 2, 0, 2], -200.0),
    ];
    for (i, mutate) in broken.iter().enumerate() {
        let mut f = fixture();
        mutate(&mut f);
        assert!(f.model().is_err(), "accepted invalid noise case {i}");
    }
}

const PHYS_MANIFEST: &str = r#"
format = "piano-modal"
format_version = 8
model = "physical"
name = "small-phys"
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
tasks = ["T-058", "T-067"]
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
"#;

fn physical_fixture() -> Fixture {
    const PS: usize = 3;
    const PQ: usize = 2;
    const PP: usize = 4;
    const PM: usize = 8;
    const PMC: usize = 2;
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
    let mut n_partials = vec![0u16; K * PS];
    let mut freq = vec![0.0f32; K * PS * PQ * PP];
    let mut sigma_int = vec![0.0f32; K * PS * PQ * PP];
    let mut sigma_damped = vec![0.0f32; K * PS * PQ * PP];
    let mut bridge_gamma = vec![0.0f32; K * PS * PQ * PP];
    let mut breath = vec![0.0f32; K * PS * PQ * PP];
    for k in 0..K {
        let ns = usize::from(n_strings[k]);
        for s in 0..ns {
            let np = if k < 40 { 4 } else { 2 };
            n_partials[k * PS + s] = np as u16;
            let f0 = 27.5 * 2.0f32.powf(k as f32 / 12.0);
            for q in 0..PQ {
                for p in 0..np {
                    let idx = offset(&[K, PS, PQ, PP], &[k, s, q, p]);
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
    model.insert("string.n_partials".into(), u16s(&[K, PS], &n_partials));
    model.insert("partial.freq_hz".into(), f32s(&[K, PS, PQ, PP], &freq));
    model.insert(
        "partial.sigma_int".into(),
        f32s(&[K, PS, PQ, PP], &sigma_int),
    );
    model.insert(
        "partial.sigma_damped".into(),
        f32s(&[K, PS, PQ, PP], &sigma_damped),
    );
    model.insert(
        "partial.bridge_gamma".into(),
        f32s(&[K, PS, PQ, PP], &bridge_gamma),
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
    model.insert("attack.keys".into(), u8s(&[3], &[36, 60, 96]));
    model.insert(
        "attack.band_hz".into(),
        f32s(&[3], &[100.0, 1000.0, 8000.0]),
    );
    model.insert(
        "attack.power_db".into(),
        f32s(&[2, 3, C, 3, 5], &[-40.0; 2 * 3 * C * 3 * 5]),
    );
    model.insert("noise.band_hz".into(), f32s(&[3], &[100.0, 1000.0, 8000.0]));
    model.insert("noise.release_keys".into(), u8s(&[3], &[36, 60, 96]));
    model.insert(
        "noise.release_power_db".into(),
        f32s(&[3, C, 3, 4], &[-50.0; 3 * C * 3 * 4]),
    );
    model.insert(
        "noise.pedal_down_power_db".into(),
        f32s(&[C, 3, 5], &[-55.0; C * 3 * 5]),
    );
    model.insert(
        "noise.pedal_up_power_db".into(),
        f32s(&[C, 3, 4], &[-58.0; C * 3 * 4]),
    );
    model.insert(
        "noise.pedal_breath_excite_db".into(),
        f32s(&[K, PS, PQ, PP], &breath),
    );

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

    Fixture {
        model,
        golden,
        manifest: PHYS_MANIFEST.parse().unwrap(),
        generate_table: true,
    }
}

#[test]
fn physical_v8_model_loads_and_refuses_invalid() {
    let fx = physical_fixture();
    let m = fx.model().unwrap();
    assert!(m.manifest().is_physical());
    assert!(m.measured().is_none());
    let pm = m.manifest().physical().unwrap();
    let dp = m.physical().unwrap();
    assert_eq!((pm.soundboard_modes, pm.coupled_soundboard_modes), (8, 2));
    assert_eq!(dp.n_strings().at(&[0]), 1);
    assert_eq!(dp.n_strings().at(&[10]), 2);
    assert_eq!(dp.n_strings().at(&[39]), 3);
    assert_eq!(
        m.attack().unwrap().velocities().unwrap().data(),
        &[40.0, 100.0]
    );
    let g = fx.golden().unwrap();
    assert_eq!(g.events()[0].kind, EventKind::SoftTravel);
    assert_eq!(g.events()[2].kind, EventKind::SustainTravel);
    assert_eq!(g.events()[3].kind, EventKind::Sostenuto);

    let broken: &[Mutation] = &[
        |f| {
            f.manifest
                .insert("excitation".into(), toml::Value::Table(toml::Table::new()));
        },
        |f| {
            f.manifest.insert("polarisations".into(), 1.into());
        },
        |f| {
            f.manifest
                .insert("coupled_soundboard_modes".into(), 9.into());
        },
        |f| {
            f.manifest["velocity"]["v_max"] = 0.05.into();
        },
        |f| {
            f.manifest["bridge"]["y0"] = (-0.1).into();
        },
        |f| {
            f.model.get_mut("key.n_strings").unwrap().bytes[0] = 0;
        },
        |f| f.set_f32("key.felt_p", &[0], 1.0),
        |f| f.set_f32("key.strike_pos", &[0], 0.5),
        |f| f.set_f32("key.uc_felt_scale", &[0], 1.1),
        |f| {
            let mut np = vec![0u16; K * 3];
            for i in 0..K * 3 {
                let b = &f.model["string.n_partials"].bytes[2 * i..2 * i + 2];
                np[i] = u16::from_le_bytes([b[0], b[1]]);
            }
            np[1] = 1; // key 0 has 1 string, so string 2 must be 0
            f.model
                .insert("string.n_partials".into(), u16s(&[K, 3], &np));
        },
        |f| f.set_f32("partial.freq_hz", &[0, 1, 0, 0], 100.0),
        |f| f.set_f32("partial.sigma_damped", &[0, 0, 0, 0], 0.05),
        |f| f.set_f32("soundboard.bridge_mu", &[2], 0.1),
        |f| {
            f.model.remove("attack.velocities");
        },
        |f| {
            f.model
                .insert("attack.velocities".into(), f32s(&[2], &[100.0, 40.0]));
        },
    ];
    for (i, mutate) in broken.iter().enumerate() {
        let mut f = physical_fixture();
        mutate(&mut f);
        assert!(f.model().is_err(), "accepted invalid physical case {i}");
    }

    let mut bad_g = physical_fixture();
    bad_g.golden.insert(
        "events.velocity".into(),
        f32s(&[6], &[1.0, 80.0, 1.5, 1.0, 0.0, 0.0]),
    );
    assert!(bad_g.golden().is_err(), "accepted sustain travel > 1");
}

#[test]
fn committed_physical_salamander_model_loads() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical/2026-12-10");
    let m = PianoModelV8::load(&dir).expect("committed physical v8 model loads");
    let man = m.manifest();
    assert!(man.is_physical());
    assert_eq!(
        (
            man.name.as_str(),
            man.max_strings,
            man.polarisations,
            man.max_partials,
            man.channels
        ),
        ("salamander-c5-physical", 3, 2, 60, 2)
    );
    let pm = man.physical().unwrap();
    assert_eq!(
        (pm.soundboard_modes, pm.coupled_soundboard_modes),
        (334, 11)
    );
    let dp = m.physical().unwrap();
    assert_eq!(dp.n_strings().at(&[0]), 1);
    assert_eq!(dp.n_strings().at(&[10]), 2);
    assert_eq!(dp.n_strings().at(&[39]), 3);
    assert!(m.attack().is_some());
    assert!(m.noises().is_some());
    let g = PianoGolden::load(&dir, &m).expect("committed physical golden loads");
    assert_eq!(g.events().len(), 27);
    assert_eq!(g.output().shape(), &[96000, 2]);
    let peak = g.output().data().iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(peak > 0.5 && peak < 5.0, "physical golden peak {peak}");
}

#[test]
fn v9_board_response_validation() {
    fn v9(physical: bool) -> Fixture {
        let mut f = if physical {
            physical_fixture()
        } else {
            Fixture::small()
        };
        f.manifest.insert("format_version".into(), 9.into());
        f
    }

    assert!(v9(true).model().unwrap().board_response().is_none());
    let board: toml::Table = "rate_hz = 48000\nseconds = 0.000041666666666666665"
        .parse()
        .unwrap();
    let mut f = v9(false);
    f.manifest
        .insert("board_response".into(), board.clone().into());
    assert!(f.model().is_err());

    let mut f = v9(true);
    f.manifest.insert("board_response".into(), board.into());
    assert!(f.model().is_err());
    for (shape, samples) in [
        (vec![4], vec![0.0; 4]),
        (vec![1, 2], vec![0.0; 2]),
        (vec![2, 1], vec![0.0; 2]),
        (vec![0, 2], vec![]),
        (vec![2, 2], vec![0.0, f32::NAN, 0.0, 0.0]),
    ] {
        f.model
            .insert("board_response.ir".into(), f32s(&shape, &samples));
        assert!(f.model().is_err(), "{shape:?} {samples:?}");
    }
    f.model
        .insert("board_response.ir".into(), f32s(&[2, 2], &[1.0; 4]));
    assert_eq!(
        f.model().unwrap().board_response().unwrap().shape(),
        &[2, 2]
    );
    for rate in [
        toml::Value::from(0),
        toml::Value::from(-1),
        toml::Value::from(48000.5),
    ] {
        f.manifest["board_response"]
            .as_table_mut()
            .unwrap()
            .insert("rate_hz".into(), rate);
        assert!(f.model().is_err());
    }
}

#[test]
fn v9_convolution_attack_requires_board_response() {
    let mut f = physical_fixture();
    f.manifest.insert("format_version".into(), 9.into());
    f.manifest["attack"]
        .as_table_mut()
        .unwrap()
        .insert("fitted_for_board".into(), "convolution".into());
    assert!(matches!(
        f.model(),
        Err(Error::Invalid(message))
            if message == "attack.fitted_for_board = \"convolution\" requires [board_response]"
    ));
}

#[test]
fn v9_physical_attack_board_metadata() {
    use instruments_piano::model_file::FittedBoard;

    let mut f = physical_fixture();
    assert_eq!(
        f.model()
            .unwrap()
            .manifest()
            .attack
            .as_ref()
            .unwrap()
            .fitted_for_board,
        FittedBoard::Modal
    );
    f.manifest.insert("format_version".into(), 9.into());
    f.manifest.insert(
        "board_response".into(),
        toml::Table::from_iter([
            ("rate_hz".into(), 48000.into()),
            ("seconds".into(), (2.0 / 48000.0).into()),
        ])
        .into(),
    );
    f.model
        .insert("board_response.ir".into(), f32s(&[2, 2], &[1.0; 4]));
    for (value, board) in [
        ("modal", FittedBoard::Modal),
        ("convolution", FittedBoard::Convolution),
    ] {
        f.manifest["attack"]
            .as_table_mut()
            .unwrap()
            .insert("fitted_for_board".into(), value.into());
        assert_eq!(
            f.model()
                .unwrap()
                .manifest()
                .attack
                .as_ref()
                .unwrap()
                .fitted_for_board,
            board
        );
    }
    f.manifest["attack"]
        .as_table_mut()
        .unwrap()
        .insert("fitted_for_board".into(), "feed-forward".into());
    assert!(f.model().is_err());
}

#[test]
fn no_mechanical_noise_controls_without_tables() {
    use instruments_instrument::Instrument;
    use instruments_piano::{
        Piano,
        params::{PEDAL_NOISE, RELEASE_NOISE},
    };
    let mut fx = Fixture::small();
    fx.manifest.remove("golden");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("manifest.toml"), fx.manifest_text()).unwrap();
    std::fs::write(dir.path().join("model.safetensors"), serialize(&fx.model)).unwrap();
    let piano = Piano::with_model_directory(dir.path()).unwrap();
    assert!(!piano.active_model().capabilities.mechanical_noises);
    for index in [PEDAL_NOISE, RELEASE_NOISE] {
        assert_eq!(
            piano.param_disabled_reason(index),
            Some("reason.no_mechanical_noises")
        );
    }
}
