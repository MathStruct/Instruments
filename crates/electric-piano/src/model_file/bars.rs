//! `format = "electric-piano"`, `model = "bar-pickup"`: struck bars, each with a pickup.

use std::collections::BTreeMap;
use std::path::Path;

use instruments_model_format::{
    Fit, GoldenSpec, GoldenVectors, MODEL_FILE, Result, Source, TensorEntry, decode_manifest,
    invalid, read_file, read_manifest,
};
use serde::Deserialize;

use super::{Common, Keys, Rule, Stage, Value, check_format, golden, open, rule, tables};

const MAX_MODES: usize = 8;

/// The force pulse of the hammer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Hammer {
    /// Half a sine over the contact time.
    #[serde(rename = "half-sine")]
    HalfSine,
}

/// The pickup's curve over the tip's position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Curve {
    /// `(1 + u²)^(-3/2)`, `u` the distance from `rest` in widths.
    #[serde(rename = "bell-3/2")]
    Bell,
}

/// A strike with MIDI velocity `v` has `r = (v/127)^exponent` of the hardest one's impulse and
/// `r^(-contact_exponent)` times its contact.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Velocity {
    pub exponent: f64,
    pub contact_exponent: f64,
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
    pub max_modes: usize,
    pub hammer: Hammer,
    pub pickup: Curve,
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

/// One mode of a bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mode {
    pub freq_hz: f64,
    pub t60_s: f64,
    /// Velocity at the tip per unit of the hammer's impulse.
    pub amp: f64,
}

/// One key. The tip's position, `rest` and the widths share one unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub modes: Vec<Mode>,
    /// Contact time (s) and impulse of the hardest strike.
    pub contact_s: f64,
    pub impulse: f64,
    /// Decay (1/s) the damper adds; 0 without one.
    pub damper_rate: f64,
    pub rest: f64,
    /// Width of the pickup's curve below and above `rest`.
    pub width: f64,
    pub width_far: f64,
    pub gain: f64,
}

/// A validated bar piano.
#[derive(Debug, Clone, PartialEq)]
pub struct BarModel {
    pub manifest: Manifest,
    pub bars: Vec<Bar>,
}

/// Longest contact of a strike with velocity 1, s.
const SOFTEST_CONTACT: f64 = 1.0;

const MODES: &str = "bar.n_modes";
const RULES: &[Rule] = &[
    rule("bar.freq_hz", 0.0, 20_000.0),
    rule("bar.t60_s", 0.0, 1000.0),
    rule("bar.amp", -1e6, 1e6),
    rule("hammer.contact_s", 1e-5, 0.05),
    rule("hammer.impulse", 1e-9, 1e9),
    rule("damper.rate", 0.0, 1e4),
    rule("pickup.rest", -1e3, 1e3),
    rule("pickup.width", 1e-6, 1e3),
    rule("pickup.width_far", 1e-6, 1e3),
    rule("pickup.gain", 0.0, 1e3),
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
        if !(v.exponent > 0.0
            && v.exponent <= 5.0
            && (0.0..=1.0).contains(&v.contact_exponent)
            && (1..=MAX_MODES).contains(&self.max_modes))
        {
            return invalid!("velocity or max_modes out of range");
        }
        Ok(())
    }
}

impl Bar {
    /// What is wrong with it, if anything.
    fn fault(&self) -> Option<&'static str> {
        let rising = self.modes.is_sorted_by(|a, b| a.freq_hz < b.freq_hz);
        if self.modes[0].freq_hz < 10.0 || !rising {
            return Some("frequencies must rise from at least 10 Hz");
        }
        if self.modes.iter().any(|m| m.t60_s < 1e-3) {
            return Some("a decay is shorter than 1 ms");
        }
        if self.modes[0].amp <= 0.0 {
            return Some("the first mode is not struck");
        }
        let swings = |m: &Mode| {
            let decay = 1000_f64.ln() / m.t60_s;
            (std::f64::consts::TAU * m.freq_hz).powi(2) + decay * decay
                > (decay + self.damper_rate).powi(2)
        };
        if !self.modes.iter().all(swings) {
            return Some("the damper stops a mode without a swing");
        }
        None
    }
}

impl BarModel {
    /// Validates a manifest and the bytes of `model.safetensors`.
    pub fn from_bytes(manifest: &str, tensors: &[u8]) -> Result<Self> {
        check_format(manifest, "electric-piano", "bar-pickup")?;
        let manifest: Manifest = decode_manifest(manifest)?;
        manifest.check()?;
        let file = open(tensors, &manifest.tensors)?;
        let (keys, max) = (manifest.keys.count, manifest.max_modes);
        let used = file.take::<u8>(MODES, &[Some(keys)])?;
        let t = tables(&file, RULES, &[MODES], keys, |name| {
            name.starts_with("bar.").then_some(max)
        })?;
        let mut bars = Vec::with_capacity(keys);
        for (k, &n) in used.data().iter().enumerate() {
            let midi = usize::from(manifest.keys.first_midi) + k;
            let n = usize::from(n);
            if !(1..=max).contains(&n) {
                return invalid!("key {midi} has {n} modes");
            }
            let row = |name: &str| t[name][k].as_slice();
            let (freq, t60, amp) = (row("bar.freq_hz"), row("bar.t60_s"), row("bar.amp"));
            if [freq, t60, amp]
                .iter()
                .any(|r| r[n..].iter().any(|&x| x != 0.0))
            {
                return invalid!("key {midi}: values beyond its modes must be 0");
            }
            let bar = Bar {
                modes: (0..n)
                    .map(|i| Mode {
                        freq_hz: freq[i],
                        t60_s: t60[i],
                        amp: amp[i],
                    })
                    .collect(),
                contact_s: row("hammer.contact_s")[0],
                impulse: row("hammer.impulse")[0],
                damper_rate: row("damper.rate")[0],
                rest: row("pickup.rest")[0],
                width: row("pickup.width")[0],
                width_far: row("pickup.width_far")[0],
                gain: row("pickup.gain")[0],
            };
            let v = manifest.velocity;
            if bar.contact_s * 127_f64.powf(v.exponent * v.contact_exponent) > SOFTEST_CONTACT {
                return invalid!("key {midi}: at velocity 1 the hammer touches for over a second");
            }
            if let Some(fault) = bar.fault() {
                return invalid!("key {midi}: {fault}");
            }
            bars.push(bar);
        }
        Ok(Self { manifest, bars })
    }

    /// Reads and validates a model directory with its golden vectors, if it has any.
    pub fn load(dir: &Path) -> Result<(Self, Option<GoldenVectors>)> {
        let model = Self::from_bytes(&read_manifest(dir)?, &read_file(dir.join(MODEL_FILE))?)?;
        let golden = golden(dir, model.manifest.golden.as_ref(), model.manifest.keys)?;
        Ok((model, golden))
    }

    /// Impulse and contact time (s) of a strike on key `index` with MIDI velocity up to 127. Below
    /// 1 it counts as 1: the contact would grow without end.
    pub fn strike(&self, index: usize, velocity: f64) -> (f64, f64) {
        let v = self.manifest.velocity;
        let r = (velocity.max(1.0) / 127.0).powf(v.exponent);
        let bar = &self.bars[index];
        (bar.impulse * r, bar.contact_s * r.powf(-v.contact_exponent))
    }
}
