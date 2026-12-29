//! E-008: the readers against models that Julia wrote (`e008_export.jl`), and what they refuse.
//! The refusals follow `training/test/epiano_model_file.jl`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use instruments_electric_piano::model_file::{BarModel, StringModel};
use instruments_model_format::EventKind;
use safetensors::{Dtype, SafeTensors, tensor::TensorView};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

type Tensors = BTreeMap<String, (Dtype, Vec<usize>, Vec<u8>)>;

/// A model that a test may spoil before it is read.
#[derive(Clone)]
struct Model {
    manifest: String,
    tensors: Tensors,
}

impl Model {
    fn open(name: &str) -> Self {
        let dir = fixture(name);
        let bytes = std::fs::read(dir.join("model.safetensors")).unwrap();
        let tensors = SafeTensors::deserialize(&bytes)
            .unwrap()
            .iter()
            .map(|(n, v)| {
                let tensor = (v.dtype(), v.shape().to_vec(), v.data().to_vec());
                (n.to_owned(), tensor)
            })
            .collect();
        Self {
            manifest: std::fs::read_to_string(dir.join("manifest.toml")).unwrap(),
            tensors,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let views = self
            .tensors
            .iter()
            .map(|(n, (d, s, b))| (n.as_str(), TensorView::new(*d, s.clone(), b).unwrap()));
        safetensors::serialize(views, None).unwrap()
    }

    fn replace(&mut self, from: &str, to: &str) {
        assert!(self.manifest.contains(from), "no `{from}` in the manifest");
        self.manifest = self.manifest.replacen(from, to, 1);
    }

    fn set(&mut self, name: &str, index: usize, x: f64) {
        let data = &mut self.tensors.get_mut(name).unwrap().2;
        data[8 * index..8 * (index + 1)].copy_from_slice(&x.to_le_bytes());
    }

    fn read_bars(&self) -> Result<(), String> {
        let read = BarModel::from_bytes(&self.manifest, &self.bytes());
        read.map(drop).map_err(|e| e.to_string())
    }

    fn read_strings(&self) -> Result<(), String> {
        let read = StringModel::from_bytes(&self.manifest, &self.bytes());
        read.map(drop).map_err(|e| e.to_string())
    }
}

/// Spoils a copy of the model and wants an error that says `why`.
fn refused(
    model: &Model,
    read: fn(&Model) -> Result<(), String>,
    why: &str,
    spoil: impl FnOnce(&mut Model),
) {
    let mut spoilt = model.clone();
    read(&spoilt).expect("the model is valid before it is spoilt");
    spoil(&mut spoilt);
    let error = read(&spoilt).expect_err(why);
    assert!(error.contains(why), "expected `{why}` in: {error}");
}

#[test]
fn bars_are_read_as_julia_wrote_them() {
    let (model, golden) = BarModel::load(&fixture("synthetic-bars")).unwrap();
    let golden = golden.expect("the fixture has golden vectors");
    assert_eq!(model.bars.len(), 3);
    assert_eq!(model.manifest.keys.index(62), Some(2));
    assert_eq!(model.manifest.keys.index(63), None);
    let first = model.bars[0].modes[0].freq_hz;
    assert!((first - 261.625_565).abs() < 1e-5, "{first}");
    assert_eq!(golden.output().shape(), [2400, 1]);
    let kinds: Vec<_> = golden.events().iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            EventKind::NoteOn,
            EventKind::PedalDown,
            EventKind::NoteOff,
            EventKind::PedalUp
        ]
    );
    // The hardest strike is the table's; a softer one is weaker and longer.
    let bar = &model.bars[1];
    assert_eq!(model.strike(1, 127.0), (bar.impulse, bar.contact_s));
    let (impulse, contact) = model.strike(1, 63.5);
    let v = model.manifest.velocity;
    assert!((impulse / bar.impulse - 0.5f64.powf(v.exponent)).abs() < 1e-12);
    let longer = 2f64.powf(v.exponent * v.contact_exponent);
    assert!((contact / bar.contact_s - longer).abs() < 1e-12);
}

#[test]
fn strings_are_read_as_julia_wrote_them() {
    let (model, golden) = StringModel::load(&fixture("synthetic-strings")).unwrap();
    assert!(golden.is_none());
    let names: Vec<_> = model.manifest.pickups.iter().map(|p| &p.name).collect();
    assert_eq!(names, ["bridge", "centre"]);
    for (i, key) in model.keys.iter().enumerate() {
        assert!((key.length_m - (0.5 - 0.1 * i as f64)).abs() < 1e-12);
        assert_eq!(key.anvil_m, 0.08);
        assert_eq!(key.tip_press_m, 1e-3);
        assert_eq!(key.pickups[1].distance_m, 0.1);
        assert_eq!(key.pickups[1].gain, 0.8);
    }
    // √(100 N / 1 g/m) over twice 0.42 m.
    assert!((model.keys[0].ideal_hz() - 376.462).abs() < 1e-3);
    let v = model.manifest.velocity;
    assert_eq!(v.speed(127.0), 4.0);
    assert!((v.speed(63.5) - (0.3 + 3.7 * 0.5f64.powf(1.5))).abs() < 1e-12);
}

#[test]
fn faults_that_both_formats_share_are_refused() {
    type Read = fn(&Model) -> Result<(), String>;
    for (name, model_name, read) in [
        ("synthetic-bars", "bar-pickup", Model::read_bars as Read),
        ("synthetic-strings", "string-tangent", Model::read_strings),
    ] {
        let model = Model::open(name);
        let replaced = |why: &str, from: &str, to: &str| {
            refused(&model, read, why, |m| m.replace(from, to));
        };
        replaced("expected", "format_version = 1", "format_version = 2");
        replaced("expected", "format = \"electric-", "format = \"other-");
        replaced("expected", model_name, "other");
        replaced("typo", "units = ", "typo = 1\nunits = ");
        replaced("units", "units = \"SI\"\n", "");
        replaced("license", "license = \"MIT\"", "license = \" \"");
        replaced("source", "name = \"made up for tests\"", "name = \"\"");
        replaced("guess", "\"estimate\"", "\"guess\"");
        replaced("shape", "count = 3", "count = 4");
        replaced("keys", "first_midi = 60", "first_midi = 126");
        replaced("keys", "count = 3", "count = 0");
        replaced("velocity", "exponent = 1.", "exponent = 100.");
        refused(&model, read, "tensor", |m| {
            m.tensors.remove("pickup.gain");
        });
        refused(&model, read, "tensor", |m| {
            let gain = m.tensors["pickup.gain"].clone();
            m.tensors.insert("extra".into(), gain);
        });
        // Named in both places, still not part of the format.
        refused(&model, read, "unexpected tensor `extra`", |m| {
            m.tensors
                .insert("extra".into(), (Dtype::U8, vec![1], vec![0]));
            m.manifest += "\n[tensors.extra]\ndtype = \"U8\"\nshape = [1]\n";
        });
        refused(&model, read, "pickup.gain", |m| {
            m.set("pickup.gain", 0, f64::NAN);
        });
        refused(&model, read, "pickup.gain", |m| {
            m.set("pickup.gain", 0, 1e9);
        });
        replaced(
            "must not be empty",
            "name = \"made up",
            "url = \"\"\nname = \"made up",
        );
        replaced("loss", "commit = ", "loss = nan\ncommit = ");
        let whole = model.bytes();
        for cut in [0, 7, whole.len() / 2, whole.len() - 1] {
            let read = |bytes: &[u8]| match name {
                "synthetic-bars" => BarModel::from_bytes(&model.manifest, bytes).is_ok(),
                _ => StringModel::from_bytes(&model.manifest, bytes).is_ok(),
            };
            assert!(read(&whole) && !read(&whole[..cut]), "{name} cut at {cut}");
        }
    }
}

#[test]
fn faults_of_bars_are_refused() {
    let model = Model::open("synthetic-bars");
    let width = model.tensors["bar.freq_hz"].1[1];
    let set = |why: &str, name: &str, index: usize, x: f64| {
        refused(&model, Model::read_bars, why, |m| m.set(name, index, x));
    };
    let count = |why: &str, n: u8| {
        refused(&model, Model::read_bars, why, |m| {
            m.tensors.get_mut("bar.n_modes").unwrap().2[1] = n;
        });
    };
    set("key 60: frequencies", "bar.freq_hz", 1, 1.0);
    set("key 61: a decay", "bar.t60_s", width, 0.0);
    set("key 60: the first mode", "bar.amp", 0, 0.0);
    set("pickup.width", "pickup.width", 2, 0.0);
    // Far above the first mode's 2π · 262 Hz.
    set("key 60: the damper", "damper.rate", 0, 5000.0);
    // Every contact grows with the soft strike's exponents.
    refused(&model, Model::read_bars, "key 60: at velocity 1", |m| {
        m.replace("contact_exponent = 0.2", "contact_exponent = 0.9");
    });
    count("key 61 has 0 modes", 0);
    count("key 61 has 9 modes", 9);
    count("key 61: values beyond its modes", 1);
    let replaced = |why: &str, from: &str, to: &str| {
        refused(&model, Model::read_bars, why, |m| m.replace(from, to));
    };
    replaced("golden", "block_sizes = [64]", "block_sizes = []");
    replaced("rate_hz", "rate_hz = 48000", "rate_hz = 44100");
    replaced("other", "bell-3/2", "other");
    replaced("fuzz", "one-pole-lowpass", "fuzz");
    let many = "[[stages]]\ncorner_hz = 100.0\nkind = \"one-pole-highpass\"\n\n".repeat(16);
    replaced("16 stages", "[[stages]]", &format!("{many}[[stages]]"));
    replaced("corner", "corner_hz = ", "corner_hz = 1000");
}

#[test]
fn faults_of_strings_are_refused() {
    let model = Model::open("synthetic-strings");
    let set = |why: &str, name: &str, index: usize, x: f64| {
        refused(&model, Model::read_strings, why, |m| m.set(name, index, x));
    };
    set("key 60: the anvil", "string.anvil_m", 0, 0.6);
    set("key 60: the yarn", "yarn.to_m", 0, 0.09);
    set("key 60: a pickup", "pickup.distance_m", 1, 0.45);
    set("string.tension_n", "string.tension_n", 0, 0.0);
    // √(100 N / 0.5 kg/m) over twice 4.92 m: 1.4 Hz.
    let why = "key 61: the string would sound";
    refused(&model, Model::read_strings, why, |m| {
        m.set("string.mass_kg_m", 1, 0.5);
        m.set("string.length_m", 1, 5.0);
    });
    let replaced = |why: &str, from: &str, to: &str| {
        refused(&model, Model::read_strings, why, |m| m.replace(from, to));
    };
    replaced("velocity", "min_m_s = 0.3", "min_m_s = 5.0");
    replaced("pickups", "\"centre\"", "\"bridge\"");
    replaced("yarn_points", "yarn_points = 8", "yarn_points = 65");
}

#[test]
fn golden_vectors_and_their_table_go_together() {
    let copy = |from: &str, files: &[&str]| {
        let dir = std::env::temp_dir().join(format!(
            "electric-piano-{}-{from}-{}",
            std::process::id(),
            files.len()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for file in files {
            std::fs::copy(fixture(from).join(file), dir.join(file)).unwrap();
        }
        dir
    };
    let dir = copy("synthetic-bars", &["manifest.toml", "model.safetensors"]);
    let error = BarModel::load(&dir).unwrap_err().to_string();
    assert!(error.contains("golden"), "{error}");
    std::fs::remove_dir_all(dir).unwrap();

    let dir = copy("synthetic-strings", &["manifest.toml", "model.safetensors"]);
    StringModel::load(&dir).unwrap();
    std::fs::copy(
        fixture("synthetic-bars").join("golden.safetensors"),
        dir.join("golden.safetensors"),
    )
    .unwrap();
    let error = StringModel::load(&dir).unwrap_err().to_string();
    assert!(error.contains("golden"), "{error}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn golden_events_that_no_electric_piano_has_are_refused() {
    let dir = std::env::temp_dir().join(format!("electric-piano-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for file in ["manifest.toml", "model.safetensors"] {
        std::fs::copy(fixture("synthetic-bars").join(file), dir.join(file)).unwrap();
    }
    let bytes = std::fs::read(fixture("synthetic-bars").join("golden.safetensors")).unwrap();
    let golden = SafeTensors::deserialize(&bytes).unwrap();
    // The fixture's events: strike, pedal down, key up, pedal up.
    let read = |tensor: &str, at: usize, new: &[u8]| {
        let mut spoilt: Tensors = golden
            .iter()
            .map(|(n, v)| (n.into(), (v.dtype(), v.shape().to_vec(), v.data().to_vec())))
            .collect();
        let data = &mut spoilt.get_mut(tensor).unwrap().2;
        data[at * new.len()..(at + 1) * new.len()].copy_from_slice(new);
        let model = Model {
            manifest: String::new(),
            tensors: spoilt,
        };
        std::fs::write(dir.join("golden.safetensors"), model.bytes()).unwrap();
        BarModel::load(&dir).map(drop).map_err(|e| e.to_string())
    };
    assert_eq!(read("events.key", 0, &[60]), Ok(()));
    for (why, tensor, at, new) in [
        ("kind", "events.kind", 1, &[5u8] as &[u8]),
        ("must be 0", "events.key", 1, &[60]),
        ("must be 0", "events.velocity", 2, &f32::NAN.to_le_bytes()),
        ("strikes come last", "events.sample", 1, &0u32.to_le_bytes()),
    ] {
        let error = read(tensor, at, new).expect_err(why);
        assert!(error.contains(why), "expected `{why}` in: {error}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_published_pianos_load_with_their_golden_vectors() {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/electric-piano");
    for (name, first, count) in [("tine-piano", 28, 73), ("reed-piano", 33, 64)] {
        let dir = models.join(format!("{name}-published/2026-12-26"));
        let (model, golden) = BarModel::load(&dir).unwrap();
        let keys = model.manifest.keys;
        assert_eq!((keys.first_midi, keys.count), (first, count));
        assert_eq!(model.manifest.license, "MIT");
        let a4 = &model.bars[keys.index(69).unwrap()];
        assert!((a4.modes[0].freq_hz - 440.0).abs() < 1e-9);
        let golden = golden.unwrap();
        assert_eq!(golden.output().shape(), [144_000, 1]);
        assert!(golden.output().data().iter().any(|x| x.abs() > 0.0));
        // Nine notes and one use of the pedal.
        assert_eq!(golden.events().len(), 20);
    }
}
