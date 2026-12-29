use std::{
    io,
    path::Path,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU8, Ordering::Relaxed},
    },
    time::Duration,
};

use instruments_dsp::{parallel::ExternalPoolHandle, room::RoomTail};
use instruments_instrument::{
    Engine, Instrument, InstrumentInfo, ModelCapabilities, ModelEntry, ModelSource,
    presets::ApplyReport,
};
use instruments_params::{EditLimits, ModelId, ParamStore, ParamTable, Snapshot};
use instruments_tuning::MtsClient;

use crate::{
    PianoEngine, dsp::ExternalTuning, model, model_file::PianoModelV8, params::*, presets,
};

pub struct Piano {
    readouts: std::sync::Mutex<crate::dsp::readouts::ReadoutCache>,
    model: RwLock<LoadedPianoModel>,
    params: Arc<SharedParams>,
    room_tail: AtomicU8,
}

#[derive(Clone)]
pub struct LoadedPianoModel {
    pub entry: ModelEntry,
    pub model: Arc<PianoModelV8>,
}

fn describe(
    m: &crate::model_file::PianoManifest,
    path: Option<&Path>,
    size_bytes: u64,
) -> ModelEntry {
    use crate::model_file::{FittedBoard, ManifestKind, PhysicalStrings};
    let id = ModelId {
        name: m.name.clone(),
        version: m.model_version.clone(),
    };
    let variant = path
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .unwrap_or(&m.name);
    let label = match &m.kind {
        ManifestKind::Physical(p) if p.strings == PhysicalStrings::Uncoupled => {
            "physical (uncoupled)"
        }
        ManifestKind::Physical(_)
            if m.attack
                .as_ref()
                .is_some_and(|a| a.fitted_for_board == FittedBoard::Convolution) =>
        {
            "physical (conv)"
        }
        ManifestKind::Physical(_) if m.format_version == 11 => "physical (pulse)",
        ManifestKind::Physical(_) => "physical",
        ManifestKind::Measured(_)
            if m.name.contains("student")
                || variant.contains("student")
                || m.sources
                    .iter()
                    .any(|s| s.author.as_deref().is_some_and(|a| a.contains("teacher"))) =>
        {
            "measured-modal (student)"
        }
        ManifestKind::Measured(_) => "measured-modal",
    };
    let multi = m.is_physical() && m.max_strings > 1;
    let capabilities = ModelCapabilities {
        per_note_edits: true,
        per_string_edits: multi,
        real_una_corda: multi,
        extended_key_range: m.keys.count > 88,
        mechanical_noises: m.noises.is_some(),
        sympathetic_resonance: true,
        live_capable: true,
        key_range: None,
        live_latency_samples: 0,
        offline_latency_samples: if m.is_physical() {
            instruments_dsp::resample::Decimator::LATENCY_HOST_SAMPLES as u32
        } else {
            0
        },
    };
    let (key, source) = match path {
        None => (
            format!("builtin:{}:{}", id.name, id.version),
            ModelSource::Embedded,
        ),
        Some(p) => (
            match p.to_str() {
                Some(path) => format!("path:{path}"),
                None => format!("native:{:02x?}", p.as_os_str().as_encoded_bytes()),
            },
            ModelSource::UserDir(p.to_owned()),
        ),
    };
    let display_name = if variant != m.name && variant.starts_with(&m.name) {
        format!("{variant} {}", id.version)
    } else {
        format!("{} {}", id.name, id.version)
    };
    ModelEntry {
        key,
        id,
        source,
        display_name,
        kind: m.model.clone(),
        kind_label: label.into(),
        capabilities,
        size_bytes,
        license: m.license.clone(),
        sources_summary: m
            .sources
            .iter()
            .map(|s| {
                s.attribution
                    .clone()
                    .unwrap_or_else(|| format!("{} ({})", s.name, s.license))
            })
            .collect::<Vec<_>>()
            .join("; "),
    }
}
impl Piano {
    pub fn from_model(model: &'static PianoModelV8, params: SharedParams) -> Self {
        Self::with_external(model, params, || Arc::new(MtsClient::new()))
    }

    #[doc(hidden)]
    pub fn with_external(
        model: &'static PianoModelV8,
        params: SharedParams,
        external: impl FnOnce() -> Arc<dyn ExternalTuning>,
    ) -> Self {
        let shared = model::shared()
            .ok()
            .filter(|v| std::ptr::eq(v.as_ref(), model));
        let entry = describe(
            model.manifest(),
            None,
            if shared.is_some() {
                model::TENSORS.len() as u64
            } else {
                0
            },
        );
        Self::build(
            LoadedPianoModel {
                entry,
                model: shared.cloned().unwrap_or_else(|| Arc::new(model.clone())),
            },
            params,
            external,
        )
    }

    fn build(
        model: LoadedPianoModel,
        params: SharedParams,
        external: impl FnOnce() -> Arc<dyn ExternalTuning>,
    ) -> Self {
        if params.recompute.external().is_none() {
            params.recompute.set_external(external());
        }
        Self {
            model: RwLock::new(model),
            readouts: Default::default(),
            params: Arc::new(params),
            room_tail: AtomicU8::new(RoomTail::Full as u8),
        }
    }

    /// Control-thread snapshot. The callback uses its own prepared engine.
    pub fn model(&self) -> Arc<PianoModelV8> {
        self.model.read().unwrap().model.clone()
    }

    /// Control-thread inspection snapshot for a selected piano key.
    pub fn physical_values(&self, note: u8) -> Option<crate::dsp::readouts::PhysicalValues> {
        self.readouts
            .lock()
            .unwrap()
            .get(self.model(), &self.params, note)
    }

    pub fn params(&self) -> &Arc<SharedParams> {
        &self.params
    }
}

impl Instrument for Piano {
    const INFO: InstrumentInfo = InstrumentInfo {
        id: "piano",
        name: "Piano",
        description: "Modal piano fitted to the Salamander Grand Piano (work in progress)",
        preset_extension: "inpiano",
        factory_presets: presets::FACTORY_PRESETS,
    };
    const GAIN: usize = GAIN;
    const PARAMETERS: ParamTable = PARAMETERS;
    const EDIT_LIMITS: EditLimits = EDIT_LIMITS;
    const NOTE_FIELDS: ParamTable = NOTE_FIELDS;
    const STRING_FIELDS: ParamTable = STRING_FIELDS;
    const LEGACY_STATE: &'static [&'static [u32]] = LEGACY_STATE;
    const BARE_STATE: bool = true;
    const QUALITY: Option<usize> = Some(QUALITY_LEVEL);
    const ROOM: Option<usize> = Some(ROOM);
    const ROOM_ENGINE: Option<usize> = Some(ROOM_ENGINE);

    type Engine = PianoEngine;
    type LoadedModel = LoadedPianoModel;
    fn embedded_models() -> Vec<ModelEntry> {
        model::model()
            .map(|m| vec![describe(m.manifest(), None, model::TENSORS.len() as u64)])
            .unwrap_or_default()
    }
    fn inspect_model_directory(path: &Path) -> Result<ModelEntry, String> {
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        let text = crate::model_file::read_manifest(&path).map_err(|e| e.to_string())?;
        let m = crate::model_file::parse_manifest(&text).map_err(|e| e.to_string())?;
        let meta = path
            .join("model.safetensors")
            .metadata()
            .map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("Missing model.safetensors".into());
        }
        Ok(describe(&m, Some(&path), meta.len()))
    }
    fn load_model(&self, entry: &ModelEntry) -> Result<LoadedPianoModel, String> {
        let model = match &entry.source {
            ModelSource::Embedded => model::shared()?.clone(),
            ModelSource::UserDir(path) | ModelSource::ExplicitPath(path) => {
                Arc::new(PianoModelV8::load(path).map_err(|e| e.to_string())?)
            }
        };
        let path = match &entry.source {
            ModelSource::Embedded => None,
            ModelSource::UserDir(p) | ModelSource::ExplicitPath(p) => Some(p.as_path()),
        };
        let size = match path {
            Some(p) => p
                .join("model.safetensors")
                .metadata()
                .map_err(|e| e.to_string())?
                .len(),
            None => model::TENSORS.len() as u64,
        };
        let mut actual = describe(model.manifest(), path, size);
        actual.source = entry.source.clone();
        if actual != *entry {
            return Err("Model changed since discovery".into());
        }
        Ok(LoadedPianoModel {
            entry: actual,
            model,
        })
    }
    fn active_model(&self) -> ModelEntry {
        self.model.read().unwrap().entry.clone()
    }
    fn set_loaded_model(&self, loaded: LoadedPianoModel) {
        *self.model.write().unwrap() = loaded
    }
    fn engine_for_model(&self, loaded: &LoadedPianoModel) -> Result<Self::Engine, String> {
        PianoEngine::new(&loaded.model).map_err(|e| e.to_string())
    }
    fn param_disabled_reason(&self, index: usize) -> Option<&'static str> {
        let cells = self.store().cells();
        let mts = cells[MTS].value() >= 0.5
            && self
                .params
                .recompute
                .external()
                .is_some_and(|e| e.has_master());
        let model = self.model();
        disabled_reason(
            index,
            |i| cells[i].value(),
            mts,
            self.params.scala.has_mapping(),
            Some(&model),
            self.params.recompute.is_offline(),
        )
    }

    fn new() -> Result<Self, String> {
        Ok(Self::from_model(model::model()?, SharedParams::default()))
    }

    fn with_model_directory(path: &Path) -> Result<Self, String> {
        let mut entry = Self::inspect_model_directory(path)?;
        if let ModelSource::UserDir(p) = entry.source {
            entry.source = ModelSource::ExplicitPath(p)
        }
        let model = PianoModelV8::load(path).map_err(|error| error.to_string())?;
        Ok(Self::build(
            LoadedPianoModel {
                entry,
                model: Arc::new(model),
            },
            SharedParams::default(),
            || Arc::new(MtsClient::new()),
        ))
    }

    fn store(&self) -> &ParamStore {
        &self.params.store
    }

    fn sync_params(&self) {
        self.params.sync_recompute();
    }

    fn param_changed(&self, index: usize) {
        self.params.update_recompute(index);
    }

    fn restore_string_edits(&self, records: &[instruments_params::StringRecord]) {
        let (strings, _) = string_edits_from(records, string_counts(&self.model()).as_ref());
        self.params.recompute.set_string_edits(&strings);
    }
    fn snapshot(&self) -> Snapshot {
        presets::export_snapshot(&self.params, &self.model())
    }

    fn apply(&self, snapshot: &Snapshot) -> Result<(ApplyReport, Vec<String>), String> {
        presets::apply_snapshot(&self.params, &self.model(), snapshot)
    }

    fn set_offline(&self, offline: bool, wait: Duration) {
        self.params.recompute.set_offline_sync(offline, wait);
    }

    fn worker_failed(&self) -> bool {
        self.params.recompute.worker_failed()
    }

    fn set_room_tail(&self, tail: RoomTail) -> Result<(), String> {
        if tail == RoomTail::Ssm {
            return Err("ssm is a room engine, not a convolution tail".into());
        }
        self.room_tail.store(tail as u8, Relaxed);
        Ok(())
    }

    fn notice(&self) -> Option<&'static str> {
        self.params
            .stretch_unavailable(&self.model())
            .then_some(STRETCH_WARNING)
    }

    fn attribution(&self) -> Option<String> {
        Some(model::attribution(&self.model()))
    }

    fn validate_preset(snapshot: &Snapshot) -> Result<(), String> {
        if let Some(files) = &snapshot.tuning {
            crate::tuning::parse(files)?;
        }
        Ok(())
    }

    fn accepts_key(&self, key: u8) -> bool {
        !self.params.is_filtered(key)
    }

    fn shape_velocity(&self, velocity: f32) -> f32 {
        let cells = self.params.store.cells();
        crate::shape_velocity(
            velocity,
            cells[VELOCITY_CURVE].applied_value(),
            cells[HARDEST_TOUCH].applied_value(),
        )
    }

    fn engine(&self) -> Result<Self::Engine, String> {
        self.engine_for_model(&self.model.read().unwrap())
    }
}

impl Engine for PianoEngine {
    type Instrument = Piano;
    fn active_voices(&self) -> u32 {
        self.active_keys() as u32
    }
    fn active_partials(&self) -> u32 {
        self.active_resonators() as u32
    }
    fn latency_samples(&self) -> u32 {
        PianoEngine::latency_samples(self) as u32
    }

    fn activate(
        &mut self,
        piano: &Piano,
        sample_rate: f64,
        _max_block: usize,
    ) -> Result<(), String> {
        let tail = match piano.room_tail.load(Relaxed) {
            value if value == RoomTail::Cut60 as u8 => RoomTail::Cut60,
            value if value == RoomTail::Cut40 as u8 => RoomTail::Cut40,
            _ => RoomTail::Full,
        };
        self.set_room_tail(tail);
        self.activate(sample_rate, piano.params.recompute.clone())
            .map_err(|error| error.to_string())?;
        let (enabled, db) = piano.params.room_settings();
        self.set_room_engine(piano.params.room_is_ssm());
        self.initialize_room(enabled, db);
        Ok(())
    }

    fn begin_block(&mut self) {
        self.begin_block();
    }
    fn end_block(&mut self) {
        self.end_block();
    }
    fn choke(&mut self, key: u8) {
        self.choke(key);
    }
    fn set_gain(&mut self, gain: f32) {
        self.set_gain(gain);
    }
    fn sustain_engaged(&self) -> bool {
        self.sustain_engaged()
    }
    fn set_sustain(&mut self, travel: f32, engaged: bool) {
        self.set_sustain(travel, engaged);
    }
    fn release_silent(&mut self, key: u8) {
        self.release_silent(key);
    }
    fn caught(&self, key: u8) -> bool {
        self.caught(key)
    }
    fn rings_released(&self, key: u8) -> bool {
        self.rings_released(key)
    }
    fn threads(&self) -> usize {
        self.threads()
    }
    fn set_threads(&mut self, threads: usize) -> io::Result<()> {
        self.set_threads(threads)
    }
    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.render_segment(left, right);
    }
    fn render_segment_with_external(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        handle: &ExternalPoolHandle,
        request: impl FnMut(usize) -> bool,
    ) {
        self.render_segment_with_external(left, right, handle, request);
    }
    fn initialize_params(&mut self, piano: &Piano) {
        piano.params.apply_sympathetic(self);
        piano.params.apply_noises(self);
    }
    fn apply_params(&mut self, piano: &Piano) {
        piano.params.apply_pedal_settings(self);
        piano.params.apply_sympathetic(self);
        piano.params.apply_noises(self);
        piano.params.apply_strike_variation(self);
        piano.params.apply_room(self);
    }
    fn param_changed(&mut self, piano: &Piano, index: usize) {
        if matches!(index, HALF_PEDAL_START | HALF_PEDAL_END | SOFT_DEPTH) {
            piano.params.apply_pedal_settings(self);
        }
        if index == SYMPATHETIC {
            piano.params.apply_sympathetic(self);
        }
        if matches!(index, RELEASE_NOISE | PEDAL_NOISE) {
            piano.params.apply_noises(self);
        }
        if index == STRIKE_VARIATION {
            piano.params.apply_strike_variation(self);
        }
        if matches!(index, ROOM | ROOM_LEVEL | ROOM_ENGINE) {
            piano.params.apply_room(self);
        }
    }
}
