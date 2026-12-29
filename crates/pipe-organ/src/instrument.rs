use std::{io, path::Path, sync::Arc, time::Duration};

use instruments_dsp::{Event, Processor, parallel::ExternalPoolHandle, room::RoomTail};
use instruments_instrument::{
    Engine, Instrument, InstrumentInfo, ModelCapabilities, ModelEntry, ModelSource,
    presets::ApplyReport,
};
use instruments_params::{EditLimits, ModelId, ParamStore, ParamTable, Snapshot};
use instruments_tuning::MtsClient;

use crate::{
    PipeOrganEngine,
    dsp::Settings,
    keys::{Division, FIRST_MIDI, decode},
    model,
    model_file::OrganModel,
    params, presets,
    tuning::{self, Master, Tuning},
};

/// One organ: its model, parameters and outside tunings.
pub struct PipeOrgan {
    model: Arc<OrganModel>,
    store: ParamStore,
    tuning: Arc<Tuning>,
}

impl PipeOrgan {
    pub fn model(&self) -> &Arc<OrganModel> {
        &self.model
    }

    /// An organ that follows `master` instead of the installed MTS-ESP library.
    pub fn with_master(master: Arc<dyn Master>) -> Result<Self, String> {
        Ok(Self {
            model: Arc::clone(model::model()?),
            store: ParamStore::new(params::PARAMETERS),
            tuning: Arc::new(Tuning::new(master)),
        })
    }

    pub fn tuning(&self) -> &Arc<Tuning> {
        &self.tuning
    }

    fn mts(&self) -> bool {
        self.store.cells()[params::MTS].applied_value() >= 0.5
    }

    /// Real-time safe.
    fn settings(&self) -> Settings {
        let settings = params::settings(self.store.cells());
        Settings {
            notes: self.tuning.ratios(self.mts(), settings.a4),
            ..settings
        }
    }

    fn model_id(&self) -> ModelId {
        ModelId {
            name: self.model.manifest.name.clone(),
            version: self.model.manifest.model_version.clone(),
        }
    }
}

impl Instrument for PipeOrgan {
    const INFO: InstrumentInfo = InstrumentInfo {
        id: "pipe-organ",
        name: "Pipe Organ",
        description: "Small pipe organ of modelled flue and reed pipes (work in progress)",
        preset_extension: "inpipeorgan",
        factory_presets: presets::FACTORY_PRESETS,
    };
    const GAIN: usize = params::GAIN;
    const PARAMETERS: ParamTable = params::PARAMETERS;
    const EDIT_LIMITS: EditLimits = EditLimits {
        first_note: 0,
        last_note: 0,
        strings_per_note: 0,
        note_records: 0,
        string_records: 0,
    };
    const ROOM: Option<usize> = Some(params::ROOM);
    const EXPRESSION: Option<usize> = Some(params::EXPRESSION);

    type Engine = PipeOrganEngine;
    type LoadedModel = ();

    fn active_model(&self) -> ModelEntry {
        let m = &self.model.manifest;
        let id = self.model_id();
        ModelEntry {
            key: format!("builtin:{}:{}", id.name, id.version),
            id,
            display_name: "Small Organ".into(),
            kind: m.format.clone(),
            kind_label: Self::INFO.name.into(),
            license: m.license.clone(),
            sources_summary: model::attribution(&self.model),
            capabilities: ModelCapabilities {
                live_capable: true,
                ..Default::default()
            },
            size_bytes: model::TENSORS.len() as u64,
            source: ModelSource::Embedded,
        }
    }

    fn set_loaded_model(&self, (): ()) {}

    fn engine_for_model(&self, (): &()) -> Result<PipeOrganEngine, String> {
        self.engine()
    }

    fn new() -> Result<Self, String> {
        Self::with_master(Arc::new(MtsClient::new()))
    }

    fn with_model_directory(_path: &Path) -> Result<Self, String> {
        Err("The organ has only its built-in model".into())
    }

    fn store(&self) -> &ParamStore {
        &self.store
    }

    // The engine reads the parameters itself, once per block.
    fn sync_params(&self) {}
    fn param_changed(&self, _index: usize) {}

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            tuning: self.tuning.files(),
            ..self.store.snapshot(Some(self.model_id()))
        }
    }

    fn apply(&self, snapshot: &Snapshot) -> Result<(ApplyReport, Vec<String>), String> {
        Self::validate_preset(snapshot)?;
        self.tuning.install(snapshot.tuning.clone())?;
        self.store.apply_snapshot(snapshot);
        let current = self.model_id();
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

    fn set_room_tail(&self, tail: RoomTail) -> Result<(), String> {
        match tail {
            RoomTail::Full => Ok(()),
            _ => Err("The organ's room has no shorter tail".into()),
        }
    }

    fn attribution(&self) -> Option<String> {
        Some(model::attribution(&self.model))
    }

    fn validate_preset(snapshot: &Snapshot) -> Result<(), String> {
        snapshot.tuning.as_ref().map_or(Ok(()), tuning::check)
    }

    /// Why a tuning control has no effect at the moment.
    fn param_disabled_reason(&self, index: usize) -> Option<&'static str> {
        let (scala, mapped) = self.tuning.scala();
        match index {
            params::A4 | params::TEMPERAMENT | params::ROOT
                if self.tuning.follows_master(self.mts()) =>
            {
                Some("reason.mts_active")
            }
            params::A4 if mapped => Some("reason.scala_active"),
            params::TEMPERAMENT | params::ROOT if scala => Some("reason.scala_active"),
            _ => None,
        }
    }

    fn accepts_key(&self, key: u8) -> bool {
        decode(key)
            .is_some_and(|(_, key)| !self.tuning.is_filtered(self.mts(), FIRST_MIDI + key as u8))
    }

    fn route_key(&self, channel: u8, played: u8, transpose: i8) -> Option<u8> {
        let note = played.checked_add_signed(transpose)?;
        if self.tuning.is_filtered(self.mts(), note) {
            return None;
        }
        Division::of_channel(channel).code_of_midi(note)
    }

    fn midi_address(&self, code: u8) -> Option<(u8, u8)> {
        let (division, key) = decode(code)?;
        Some((division.channel(), FIRST_MIDI + key as u8))
    }

    fn shape_velocity(&self, velocity: f32) -> f32 {
        velocity
    }

    fn engine(&self) -> Result<PipeOrganEngine, String> {
        Ok(PipeOrganEngine::new(&self.model, self.settings()))
    }
}

impl Engine for PipeOrganEngine {
    type Instrument = PipeOrgan;

    fn activate(&mut self, organ: &PipeOrgan, rate: f64, _max_block: usize) -> Result<(), String> {
        self.set(&organ.settings());
        PipeOrganEngine::activate(self, rate)
    }

    fn active_voices(&self) -> u32 {
        self.sounding_pipes() as u32
    }

    fn begin_block(&mut self) {}
    fn end_block(&mut self) {}

    fn choke(&mut self, key: u8) {
        PipeOrganEngine::choke(self, key);
    }

    fn set_gain(&mut self, gain: f32) {
        PipeOrganEngine::set_gain(self, gain);
    }

    fn set_sustain(&mut self, _travel: f32, _engaged: bool) {}

    fn release_silent(&mut self, key: u8) {
        self.event(Event::NoteOff { key });
    }

    fn caught(&self, _key: u8) -> bool {
        false
    }

    fn rings_released(&self, _key: u8) -> bool {
        false
    }

    fn threads(&self) -> usize {
        1
    }

    /// The organ renders on the calling thread; more threads change nothing.
    fn set_threads(&mut self, _threads: usize) -> io::Result<()> {
        Ok(())
    }

    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.render(left, right);
    }

    fn render_segment_with_external(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        _handle: &ExternalPoolHandle,
        _request: impl FnMut(usize) -> bool,
    ) {
        self.render(left, right);
    }

    fn initialize_params(&mut self, organ: &PipeOrgan) {
        self.apply_params(organ);
    }

    fn apply_params(&mut self, organ: &PipeOrgan) {
        self.set(&organ.settings());
    }

    fn param_changed(&mut self, organ: &PipeOrgan, _index: usize) {
        self.apply_params(organ);
    }
}
