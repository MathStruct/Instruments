//! Reads the electric pianos' model files (docs/architecture/electric-piano-model-file.md):
//! physical values per key, written by `EPianoModelFile.jl`. The rules are the same there; keep
//! the two equal.

use std::collections::BTreeMap;
use std::path::Path;

use instruments_model_format::{
    EventKind, Fit, GOLDEN_FILE, GoldenEvent, GoldenSpec, GoldenVectors, MODEL_FILE, Result,
    Source, TensorEntry, TensorFile, check_golden_file, check_sources, invalid, is_label, nonempty,
    read_file,
};
use serde::Deserialize;

pub mod bars;
pub mod strings;

pub use bars::{Bar, BarModel, Mode};
pub use strings::{Key, Pickup, StringModel};

/// The version of both formats that this crate reads.
pub const FORMAT_VERSION: u32 = 1;
/// The rate of the golden vectors.
pub const GOLDEN_RATE: u32 = 48_000;
const MAX_STAGES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keys {
    pub first_midi: u8,
    pub count: usize,
}

impl Keys {
    fn check(self) -> Result<()> {
        let end = self.count.checked_add(usize::from(self.first_midi));
        if self.count == 0 || end.is_none_or(|end| end > 128) {
            return invalid!("the keys must be 1 to 128 within MIDI 0 to 127");
        }
        Ok(())
    }

    pub fn range(self) -> std::ops::RangeInclusive<u8> {
        self.first_midi..=self.first_midi + (self.count - 1) as u8
    }

    /// The place of a MIDI key in the model's tables.
    pub fn index(self, midi: u8) -> Option<usize> {
        self.range()
            .contains(&midi)
            .then(|| usize::from(midi - self.first_midi))
    }
}

/// Where a value of the model comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Sourced,
    Derived,
    Estimate,
    Fitted,
}

/// One entry of `[[values]]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Value {
    pub name: String,
    pub value: String,
    pub status: Status,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StageKind {
    OnePoleLowpass,
    OnePoleHighpass,
}

/// One linear stage after the sum of all keys, in order.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub kind: StageKind,
    pub corner_hz: f64,
}

/// What both manifests share, checked. `format` and `model` have been compared already.
struct Common<'a> {
    units: &'a str,
    texts: [&'a str; 2],
    keys: Keys,
    stages: &'a [Stage],
    license: &'a str,
    sources: &'a [Source],
    values: &'a [Value],
    fit: &'a Fit,
    golden: Option<&'a GoldenSpec>,
}

impl Common<'_> {
    fn check(&self) -> Result<()> {
        if self.units != "SI" || !self.texts.iter().all(|t| is_label(t)) {
            return invalid!("units must be SI, name and model_version of 1 to 1024 bytes");
        }
        self.keys.check()?;
        if self.stages.len() > MAX_STAGES {
            return invalid!("at most {MAX_STAGES} stages");
        }
        if !self
            .stages
            .iter()
            .all(|s| (1.0..=1e5).contains(&s.corner_hz))
        {
            return invalid!("a stage's corner must be within 1 Hz to 100 kHz");
        }
        check_sources(self.license, self.sources)?;
        let named = |s: &Source| {
            let optional = [&s.author, &s.url, &s.sha256, &s.attribution];
            optional.into_iter().flatten().all(|t| nonempty(t))
        };
        if !self.sources.iter().all(named) {
            return invalid!("a source's fields must not be empty");
        }
        let filled = |v: &Value| nonempty(&v.name) && nonempty(&v.value) && nonempty(&v.source);
        if self.values.is_empty() || !self.values.iter().all(filled) {
            return invalid!("every value needs a name, a value and a source");
        }
        self.fit.check()?;
        if self.fit.loss.is_some_and(|x| !x.is_finite()) {
            return invalid!("fit.loss must be finite");
        }
        if self.golden.is_some_and(|g| g.rate_hz != GOLDEN_RATE) {
            return invalid!("golden.rate_hz must be {GOLDEN_RATE}");
        }
        self.golden.map_or(Ok(()), GoldenSpec::check)
    }
}

/// Compares the version first, so that another version is refused for that, not for its fields.
fn check_format(manifest: &str, format: &str, model: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct Head {
        format: String,
        format_version: u32,
        model: String,
    }
    let head: Head = instruments_model_format::decode_manifest(manifest)?;
    if head.format != format || head.format_version != FORMAT_VERSION || head.model != model {
        return invalid!(
            "expected {format} {FORMAT_VERSION} ({model}), found {} {} ({})",
            head.format,
            head.format_version,
            head.model
        );
    }
    Ok(())
}

/// A tensor of `f64` with the bounds that each of its values must keep.
struct Rule {
    name: &'static str,
    min: f64,
    max: f64,
}

const fn rule(name: &'static str, min: f64, max: f64) -> Rule {
    Rule { name, min, max }
}

/// Every tensor of `rules` as rows of `width(name)` values per key. `extra` names those that are
/// read elsewhere; anything else in the file is refused.
fn tables(
    file: &TensorFile<'_>,
    rules: &[Rule],
    extra: &[&str],
    keys: usize,
    width: impl Fn(&str) -> Option<usize>,
) -> Result<BTreeMap<&'static str, Vec<Vec<f64>>>> {
    for name in file.names() {
        if !extra.contains(&name) && !rules.iter().any(|r| r.name == name) {
            return invalid!("{MODEL_FILE}: unexpected tensor `{name}`");
        }
    }
    let mut out = BTreeMap::new();
    for r in rules {
        let columns = width(r.name);
        let shape: Vec<_> = std::iter::once(keys).chain(columns).map(Some).collect();
        let tensor = file.take::<f64>(r.name, &shape)?;
        // NaN is in no range.
        if !tensor.data().iter().all(|x| (r.min..=r.max).contains(x)) {
            return invalid!("tensor `{}` holds a value out of range", r.name);
        }
        let rows = tensor
            .data()
            .chunks_exact(columns.unwrap_or(1))
            .map(<[f64]>::to_vec)
            .collect();
        out.insert(r.name, rows);
    }
    Ok(out)
}

/// The tensors named in the manifest are those of the file.
fn open<'a>(bytes: &'a [u8], tensors: &BTreeMap<String, TensorEntry>) -> Result<TensorFile<'a>> {
    let file = TensorFile::parse(MODEL_FILE, bytes)?;
    file.check_header(tensors)?;
    Ok(file)
}

/// The golden vectors of the model in `dir`, if it has any.
fn golden(dir: &Path, spec: Option<&GoldenSpec>, keys: Keys) -> Result<Option<GoldenVectors>> {
    check_golden_file(dir, spec.is_some())?;
    let Some(spec) = spec else { return Ok(None) };
    let bytes = read_file(dir.join(GOLDEN_FILE))?;
    let golden = GoldenVectors::from_bytes(&bytes, spec.clone(), 1, keys.range())?;
    // Stricter than the shared reader: only what an electric piano's events can be.
    let mut before: Option<&GoldenEvent> = None;
    for (i, e) in golden.events().iter().enumerate() {
        let strike = e.kind == EventKind::NoteOn;
        let pedal = matches!(e.kind, EventKind::PedalDown | EventKind::PedalUp);
        if !strike && !pedal && e.kind != EventKind::NoteOff {
            return invalid!("golden event {} has a kind of the piano's", i + 1);
        }
        if (pedal && e.key != 0) || (!strike && e.velocity != 0.0) {
            return invalid!("golden event {}: key or velocity must be 0", i + 1);
        }
        if !strike && before.is_some_and(|b| b.sample == e.sample && b.kind == EventKind::NoteOn) {
            return invalid!("golden event {}: at one sample, strikes come last", i + 1);
        }
        before = Some(e);
    }
    Ok(Some(golden))
}
