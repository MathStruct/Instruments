//! `format = "electric-clavichord"`, `model = "string-tangent"`: a string per key, struck and held
//! against an anvil by the key's tip, damped by yarn on its short side.

use std::collections::BTreeMap;
use std::path::Path;

use instruments_model_format::{
    Fit, GoldenSpec, GoldenVectors, MODEL_FILE, Result, Source, TensorEntry, decode_manifest,
    finite_pos, invalid, nonempty, read_file, read_manifest,
};
use serde::Deserialize;

use super::{Common, Keys, Rule, Stage, Value, check_format, golden, open, rule, tables};

/// The key's speed for MIDI velocity `v`: `min + (max - min) (v/127)^exponent`; `lift` upwards.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Velocity {
    pub exponent: f64,
    pub min_m_s: f64,
    pub max_m_s: f64,
    pub lift_m_s: f64,
}

impl Velocity {
    pub fn speed(&self, velocity: f64) -> f64 {
        self.min_m_s + (self.max_m_s - self.min_m_s) * (velocity / 127.0).powf(self.exponent)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickupName {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub model: String,
    pub name: String,
    pub model_version: String,
    pub units: String,
    pub keys: Keys,
    /// Dashpots that stand for the yarn.
    pub yarn_points: usize,
    pub pickups: Vec<PickupName>,
    pub velocity: Velocity,
    pub stages: Vec<Stage>,
    pub license: String,
    pub sources: Vec<Source>,
    pub values: Vec<Value>,
    pub fit: Fit,
    #[serde(default)]
    pub golden: Option<GoldenSpec>,
    pub tensors: BTreeMap<String, TensorEntry>,
}

/// A pickup under one string.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pickup {
    /// From the tailpiece.
    pub distance_m: f64,
    /// Negative if wound or poled the other way round.
    pub gain: f64,
}

/// One key: the whole string from pin to tailpiece, its yarn and the key's tip. Names and
/// meaning are those of `StiffString` and `Tip` in `ClavinetString.jl`.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub length_m: f64,
    /// Where the tip meets the string, from the pin.
    pub anvil_m: f64,
    pub tension_n: f64,
    pub mass_kg_m: f64,
    pub bending_n_m2: f64,
    /// Decay `loss + loss2 k²` (1/s) of the mode with wavenumber `k`.
    pub loss: f64,
    pub loss2: f64,
    pub yarn_rate: f64,
    pub yarn_from_m: f64,
    pub yarn_to_m: f64,
    pub tip_depth_m: f64,
    pub tip_press_m: f64,
    pub tip_n_m: f64,
    pub anvil_n_m: f64,
    pub tip_rest_m: f64,
    /// In the order of the manifest's `[[pickups]]`.
    pub pickups: Vec<Pickup>,
}

/// A validated electric clavichord.
#[derive(Debug, Clone, PartialEq)]
pub struct StringModel {
    pub manifest: Manifest,
    pub keys: Vec<Key>,
}

const RULES: &[Rule] = &[
    rule("string.length_m", 0.02, 5.0),
    rule("string.anvil_m", 1e-3, 5.0),
    rule("string.tension_n", 0.1, 5000.0),
    rule("string.mass_kg_m", 1e-5, 0.5),
    rule("string.bending_n_m2", 0.0, 1.0),
    rule("string.loss", 0.0, 1000.0),
    rule("string.loss2", 0.0, 1.0),
    rule("yarn.rate", 0.0, 1e4),
    rule("yarn.from_m", 0.0, 5.0),
    rule("yarn.to_m", 0.0, 5.0),
    rule("tip.depth_m", 1e-6, 0.05),
    rule("tip.press_m", 0.0, 0.05),
    rule("tip.tip_n_m", 1.0, 1e8),
    rule("tip.anvil_n_m", 1.0, 1e8),
    rule("tip.rest_m", 0.0, 0.05),
    rule("pickup.distance_m", 0.0, 5.0),
    rule("pickup.gain", -1e3, 1e3),
];

impl Manifest {
    fn check(&self) -> Result<()> {
        Common {
            units: &self.units,
            texts: [&self.name, &self.model_version],
            keys: self.keys,
            stages: &self.stages,
            license: &self.license,
            sources: &self.sources,
            values: &self.values,
            fit: &self.fit,
            golden: self.golden.as_ref(),
        }
        .check()?;
        let v = self.velocity;
        let speeds = [v.min_m_s, v.max_m_s, v.lift_m_s];
        if !(v.exponent > 0.0 && v.exponent <= 5.0)
            || !speeds.into_iter().all(finite_pos)
            || v.min_m_s > v.max_m_s
            || self.yarn_points > 64
        {
            return invalid!("velocity or yarn_points out of range");
        }
        let mut names: Vec<_> = self.pickups.iter().map(|p| p.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        if self.pickups.is_empty()
            || names.len() != self.pickups.len()
            || !names.into_iter().all(nonempty)
        {
            return invalid!("pickups need names, each its own");
        }
        Ok(())
    }
}

impl Key {
    /// Pitch of the held string without its stiffness.
    pub fn ideal_hz(&self) -> f64 {
        (self.tension_n / self.mass_kg_m).sqrt() / (2.0 * (self.length_m - self.anvil_m))
    }

    /// What is wrong with it, if anything.
    fn fault(&self) -> Option<&'static str> {
        if self.anvil_m >= self.length_m {
            return Some("the anvil lies beyond the string");
        }
        if self.yarn_from_m > self.yarn_to_m || self.yarn_to_m > self.anvil_m {
            return Some("the yarn must lie between pin and anvil");
        }
        let speaking = self.length_m - self.anvil_m;
        if self.pickups.iter().any(|p| p.distance_m > speaking) {
            return Some("a pickup lies outside the speaking length");
        }
        if !(10.0..=20_000.0).contains(&self.ideal_hz()) {
            return Some("the string would sound outside 10 Hz to 20 kHz");
        }
        None
    }
}

impl StringModel {
    /// Validates a manifest and the bytes of `model.safetensors`.
    pub fn from_bytes(manifest: &str, tensors: &[u8]) -> Result<Self> {
        check_format(manifest, "electric-clavichord", "string-tangent")?;
        let manifest: Manifest = decode_manifest(manifest)?;
        manifest.check()?;
        let file = open(tensors, &manifest.tensors)?;
        let t = tables(&file, RULES, &[], manifest.keys.count, |name| {
            name.starts_with("pickup.")
                .then_some(manifest.pickups.len())
        })?;
        let mut keys = Vec::with_capacity(manifest.keys.count);
        for k in 0..manifest.keys.count {
            let one = |name: &str| t[name][k][0];
            let key = Key {
                length_m: one("string.length_m"),
                anvil_m: one("string.anvil_m"),
                tension_n: one("string.tension_n"),
                mass_kg_m: one("string.mass_kg_m"),
                bending_n_m2: one("string.bending_n_m2"),
                loss: one("string.loss"),
                loss2: one("string.loss2"),
                yarn_rate: one("yarn.rate"),
                yarn_from_m: one("yarn.from_m"),
                yarn_to_m: one("yarn.to_m"),
                tip_depth_m: one("tip.depth_m"),
                tip_press_m: one("tip.press_m"),
                tip_n_m: one("tip.tip_n_m"),
                anvil_n_m: one("tip.anvil_n_m"),
                tip_rest_m: one("tip.rest_m"),
                pickups: std::iter::zip(&t["pickup.distance_m"][k], &t["pickup.gain"][k])
                    .map(|(&distance_m, &gain)| Pickup { distance_m, gain })
                    .collect(),
            };
            if let Some(fault) = key.fault() {
                let midi = usize::from(manifest.keys.first_midi) + k;
                return invalid!("key {midi}: {fault}");
            }
            keys.push(key);
        }
        Ok(Self { manifest, keys })
    }

    /// Reads and validates a model directory with its golden vectors, if it has any.
    pub fn load(dir: &Path) -> Result<(Self, Option<GoldenVectors>)> {
        let model = Self::from_bytes(&read_manifest(dir)?, &read_file(dir.join(MODEL_FILE))?)?;
        let golden = golden(dir, model.manifest.golden.as_ref(), model.manifest.keys)?;
        Ok((model, golden))
    }
}
