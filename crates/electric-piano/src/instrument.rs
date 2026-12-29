//! The *Electric Piano* as an [`Instrument`]: models, parameters, state (E-013). A thin layer over
//! [`BarEngine`], which knows nothing of it.

use std::{
    io,
    path::Path,
    sync::{
        Arc, PoisonError, RwLock,
        atomic::{AtomicU16, Ordering::Relaxed},
    },
    time::Duration,
};

use instruments_dsp::{
    Event, Processor, half_band::HalfBand, low_rate, parallel::ExternalPoolHandle,
};
use instruments_instrument::{
    Engine, Instrument, InstrumentInfo, ModelCapabilities, ModelEntry, ModelSource,
    presets::ApplyReport,
};
use instruments_model_format::{MODEL_FILE, read_file, read_manifest};
use instruments_params::{EditLimits, ModelId, ParamStore, ParamTable, Snapshot};

use crate::bars::BarEngine;
use crate::model::{self, BUILT_IN};
use crate::model_file::{BarModel, Keys};
use crate::{params, presets};

/// Sample rates in hertz that the instrument takes. Below `ENGINE_RATE` the engine runs at a
/// multiple of the rate, see [`low_rate`].
const MIN_RATE: f64 = 1_000.0;
const ENGINE_RATE: f64 = 22_050.0;
const MAX_RATE: f64 = 1_536_000.0;

/// A model with its place in the catalogue.
#[derive(Clone)]
pub struct Loaded {
    entry: ModelEntry,
    model: Arc<BarModel>,
}

impl Loaded {
    /// From a folder: manifest and tensors, without the golden vectors.
    fn open(path: &Path) -> Result<Self, String> {
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        let manifest = read_manifest(&path).map_err(|e| e.to_string())?;
        let tensors = read_file(path.join(MODEL_FILE)).map_err(|e| e.to_string())?;
        let model = BarModel::from_bytes(&manifest, &tensors).map_err(|e| e.to_string())?;
        let m = &model.manifest;
        let entry = describe(
            &model,
            match path.to_str() {
                Some(path) => format!("path:{path}"),
                None => format!("native:{:02x?}", path.as_os_str().as_encoded_bytes()),
            },
            format!("{} {}", m.name, m.model_version),
            ModelSource::UserDir(path),
            tensors.len(),
        );
        Ok(Self {
            entry,
            model: Arc::new(model),
        })
    }

    fn built_in(built_in: &model::BuiltIn) -> Result<Self, String> {
        let model = built_in.model()?;
        let m = &model.manifest;
        let entry = describe(
            model,
            format!("builtin:{}:{}", m.name, m.model_version),
            built_in.display_name.into(),
            ModelSource::Embedded,
            built_in.tensors.len(),
        );
        Ok(Self {
            entry,
            model: Arc::clone(model),
        })
    }
}

fn describe(
    model: &BarModel,
    key: String,
    display_name: String,
    source: ModelSource,
    bytes: usize,
) -> ModelEntry {
    let m = &model.manifest;
    let sources = m.sources.iter().map(|s| {
        let whole = || format!("{} ({})", s.name, s.license);
        s.attribution.clone().unwrap_or_else(whole)
    });
    ModelEntry {
        key,
        id: ModelId {
            name: m.name.clone(),
            version: m.model_version.clone(),
        },
        display_name,
        kind: m.model.clone(),
        kind_label: "physical".into(),
        license: m.license.clone(),
        sources_summary: sources.collect::<Vec<_>>().join("; "),
        capabilities: ModelCapabilities {
            live_capable: true,
            // below 88.2 kHz, none above
            live_latency_samples: HalfBand::DOWN_DELAY,
            offline_latency_samples: HalfBand::DOWN_DELAY,
            key_range: Some((m.keys.first_midi, m.keys.count as u8)),
            ..Default::default()
        },
        size_bytes: bytes as u64,
        source,
    }
}

/// The *Electric Piano* with its model and parameters.
pub struct ElectricPiano {
    loaded: RwLock<Loaded>,
    /// The keys that can be played: the lowest in the low byte, their number above. The engine
    /// that sounds sets them too, so that they are right from its first block on.
    keys: Arc<AtomicU16>,
    store: ParamStore,
}

fn pack(keys: Keys) -> u16 {
    u16::from_le_bytes([keys.first_midi, keys.count as u8])
}

impl ElectricPiano {
    fn with(loaded: Loaded) -> Self {
        Self {
            keys: Arc::new(AtomicU16::new(pack(loaded.model.manifest.keys))),
            loaded: RwLock::new(loaded),
            store: ParamStore::new(params::PARAMETERS),
        }
    }

    fn loaded(&self) -> Loaded {
        let loaded = self.loaded.read().unwrap_or_else(PoisonError::into_inner);
        loaded.clone()
    }

    /// The model that plays. Off the audio thread.
    pub fn model(&self) -> Arc<BarModel> {
        self.loaded().model
    }

    pub(crate) const TITLE: &str = "Electric Piano";

    /// What an editor shows as its title.
    pub fn title(&self) -> String {
        format!("{} · {}", Self::TITLE, self.loaded().entry.display_name)
    }
}

impl Instrument for ElectricPiano {
    const INFO: InstrumentInfo = InstrumentInfo {
        id: "electric-piano",
        name: Self::TITLE,
        description: "Electric pianos with struck tines or reeds, computed from published values and recordings (work in progress)",
        preset_extension: "inelectricpiano",
        factory_presets: presets::FACTORY_PRESETS,
    };
    /// The two Tine Pianos are sounds to choose, not settings of one.
    const FACTORY_PRESETS_CHOOSE_MODEL: bool = true;
    const GAIN: usize = params::GAIN;
    const PARAMETERS: ParamTable = params::PARAMETERS;
    const EDIT_LIMITS: EditLimits = EditLimits {
        first_note: 0,
        last_note: 0,
        strings_per_note: 0,
        note_records: 0,
        string_records: 0,
    };

    type Engine = ElectricPianoEngine;
    type LoadedModel = Loaded;

    fn embedded_models() -> Vec<ModelEntry> {
        let models = BUILT_IN.iter().filter_map(|m| Loaded::built_in(m).ok());
        models.map(|loaded| loaded.entry).collect()
    }

    fn inspect_model_directory(path: &Path) -> Result<ModelEntry, String> {
        Ok(Loaded::open(path)?.entry)
    }

    fn load_model(&self, entry: &ModelEntry) -> Result<Loaded, String> {
        let mut loaded = match &entry.source {
            ModelSource::Embedded => BUILT_IN
                .iter()
                .filter_map(|m| Loaded::built_in(m).ok())
                .find(|loaded| loaded.entry.key == entry.key)
                .ok_or_else(|| format!("No built-in model {}", entry.key))?,
            ModelSource::UserDir(path) | ModelSource::ExplicitPath(path) => Loaded::open(path)?,
        };
        loaded.entry.source.clone_from(&entry.source);
        if loaded.entry != *entry {
            return Err("Model changed since discovery".into());
        }
        Ok(loaded)
    }

    fn active_model(&self) -> ModelEntry {
        self.loaded().entry
    }

    fn set_loaded_model(&self, loaded: Loaded) {
        let mut slot = self.loaded.write().unwrap_or_else(PoisonError::into_inner);
        self.keys.store(pack(loaded.model.manifest.keys), Relaxed);
        *slot = loaded;
    }

    fn engine_for_model(&self, loaded: &Loaded) -> Result<ElectricPianoEngine, String> {
        Ok(ElectricPianoEngine {
            bars: BarEngine::new((*loaded.model).clone()),
            keys: Arc::clone(&self.keys),
            factor: 1,
            a4: f32::NAN,
        })
    }

    fn new() -> Result<Self, String> {
        Ok(Self::with(Loaded::built_in(&BUILT_IN[0])?))
    }

    fn with_model_directory(path: &Path) -> Result<Self, String> {
        let mut loaded = Loaded::open(path)?;
        if let ModelSource::UserDir(path) = loaded.entry.source {
            loaded.entry.source = ModelSource::ExplicitPath(path);
        }
        Ok(Self::with(loaded))
    }

    fn store(&self) -> &ParamStore {
        &self.store
    }

    // The engine reads the parameters itself, once per block.
    fn sync_params(&self) {}
    fn param_changed(&self, _index: usize) {}

    fn snapshot(&self) -> Snapshot {
        self.store.snapshot(Some(self.loaded().entry.id))
    }

    fn apply(&self, snapshot: &Snapshot) -> Result<(ApplyReport, Vec<String>), String> {
        Self::validate_preset(snapshot)?;
        self.store.apply_snapshot(snapshot);
        let current = self.loaded().entry.id;
        let report = ApplyReport {
            model_mismatch: snapshot
                .model
                .clone()
                .filter(|saved| *saved != current)
                .map(|saved| (saved, current)),
            ..Default::default()
        };
        let warnings = report.warnings();
        Ok((report, warnings))
    }

    fn set_offline(&self, _offline: bool, _wait: Duration) {}

    fn attribution(&self) -> Option<String> {
        Some(model::attribution(&self.model()))
    }

    fn validate_preset(snapshot: &Snapshot) -> Result<(), String> {
        if snapshot.tuning.is_some() {
            return Err("The Electric Piano does not use Scala files yet".into());
        }
        Ok(())
    }

    fn accepts_key(&self, key: u8) -> bool {
        let [first, count] = self.keys.load(Relaxed).to_le_bytes();
        key.checked_sub(first).is_some_and(|k| k < count)
    }

    fn midi_address(&self, code: u8) -> Option<(u8, u8)> {
        self.accepts_key(code).then_some((0, code))
    }

    fn shape_velocity(&self, velocity: f32) -> f32 {
        velocity
    }

    fn engine(&self) -> Result<ElectricPianoEngine, String> {
        self.engine_for_model(&self.loaded())
    }
}

/// The bars behind the interface that all instruments share. Silent until activated.
pub struct ElectricPianoEngine {
    bars: BarEngine,
    /// [`ElectricPiano::keys`].
    keys: Arc<AtomicU16>,
    /// Samples of the engine for each of the host's.
    factor: usize,
    /// The tuning that the bars have, Hz.
    a4: f32,
}

impl ElectricPianoEngine {
    fn mask(&self, on: impl Fn(&BarEngine, u8) -> bool) -> u128 {
        let keys = self.bars.model().manifest.keys.range();
        let bits = keys.filter(|&key| on(&self.bars, key)).map(|key| 1 << key);
        bits.sum()
    }

    /// The MIDI keys that are down, as bits.
    pub fn held_keys(&self) -> u128 {
        self.mask(BarEngine::held)
    }

    /// The MIDI keys whose bars move, as bits.
    pub fn sounding_keys(&self) -> u128 {
        self.mask(BarEngine::sounds)
    }

    fn publish_keys(&self) {
        let keys = pack(self.bars.model().manifest.keys);
        self.keys.store(keys, Relaxed);
    }

    /// The models are tuned to A4 = 440 Hz.
    fn tune(&mut self, a4: f32) {
        if a4 == self.a4 {
            return;
        }
        self.a4 = a4;
        let cents = 1200.0 * (f64::from(a4) / 440.0).log2();
        for key in self.bars.model().manifest.keys.range() {
            self.bars.tune(key, cents);
        }
    }
}

impl Processor for ElectricPianoEngine {
    fn prepare(&mut self, sample_rate: f64, max_block: usize) {
        self.factor = low_rate::factor(sample_rate, ENGINE_RATE);
        let rate = sample_rate * self.factor as f64;
        self.bars.prepare(rate, max_block * self.factor);
    }

    fn reset(&mut self) {
        self.bars.reset();
    }

    fn event(&mut self, event: Event) {
        self.bars.event(event);
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        low_rate::render(self.factor, left, right, |l, r| self.bars.render(l, r));
    }

    fn is_active(&self) -> bool {
        self.bars.is_active()
    }
}

impl Engine for ElectricPianoEngine {
    type Instrument = ElectricPiano;

    fn activate(&mut self, _: &ElectricPiano, rate: f64, max_block: usize) -> Result<(), String> {
        if !(MIN_RATE..=MAX_RATE).contains(&rate) {
            return Err(format!("The Electric Piano cannot run at {rate} Hz"));
        }
        self.prepare(rate, max_block);
        Ok(())
    }

    fn active_voices(&self) -> u32 {
        self.bars.active_keys() as u32
    }

    fn latency_samples(&self) -> u32 {
        // Below ENGINE_RATE each output is the mean of `factor` samples, which is early by
        // (factor - 1) / 2 of them: (delay - (factor - 1) / 2) / factor, rounded.
        (2 * self.bars.latency_samples() + 1) / (2 * self.factor as u32)
    }

    fn begin_block(&mut self) {
        self.publish_keys();
    }
    fn end_block(&mut self) {}

    fn choke(&mut self, key: u8) {
        self.bars.choke(key);
    }

    fn set_gain(&mut self, gain: f32) {
        self.bars.set_gain(gain);
    }

    fn caught(&self, key: u8) -> bool {
        self.bars.caught(key)
    }

    fn rings_released(&self, key: u8) -> bool {
        self.bars.rings_released(key)
    }

    fn threads(&self) -> usize {
        1
    }

    /// The bars render on the calling thread; more threads change nothing.
    fn set_threads(&mut self, _threads: usize) -> io::Result<()> {
        Ok(())
    }

    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.publish_keys(); // the engine may have come in the middle of a block
        self.render(left, right);
    }

    fn render_segment_with_external(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        _handle: &ExternalPoolHandle,
        _request: impl FnMut(usize) -> bool,
    ) {
        self.render_segment(left, right);
    }

    fn initialize_params(&mut self, piano: &ElectricPiano) {
        self.apply_params(piano);
    }

    fn apply_params(&mut self, piano: &ElectricPiano) {
        self.tune(piano.store.cells()[params::A4].applied_value());
    }

    fn param_changed(&mut self, piano: &ElectricPiano, index: usize) {
        if index == params::A4 {
            self.apply_params(piano);
        }
    }
}
