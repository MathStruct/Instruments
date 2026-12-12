use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering::Relaxed},
    },
    time::Duration,
};

use instruments_dsp::{parallel::ExternalPoolHandle, room::RoomTail};
use instruments_instrument::{Engine, Instrument, InstrumentInfo, presets::ApplyReport};
use instruments_params::{EditLimits, ParamStore, ParamTable, Snapshot};
use instruments_tuning::MtsClient;

use crate::{
    PianoEngine, dsp::ExternalTuning, model, model_file::PianoModelV8, params::*, presets,
};

pub struct Piano {
    model: Model,
    params: Arc<SharedParams>,
    room_tail: AtomicU8,
}

enum Model {
    BuiltIn(&'static PianoModelV8),
    Custom(Box<PianoModelV8>),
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
        Self::build(Model::BuiltIn(model), params, external)
    }

    fn build(
        model: Model,
        params: SharedParams,
        external: impl FnOnce() -> Arc<dyn ExternalTuning>,
    ) -> Self {
        if params.recompute.external().is_none() {
            params.recompute.set_external(external());
        }
        Self {
            model,
            params: Arc::new(params),
            room_tail: AtomicU8::new(RoomTail::Full as u8),
        }
    }

    pub fn model(&self) -> &PianoModelV8 {
        match &self.model {
            Model::BuiltIn(model) => model,
            Model::Custom(model) => model,
        }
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

    type Engine = PianoEngine;

    fn new() -> Result<Self, String> {
        Ok(Self::from_model(model::model()?, SharedParams::default()))
    }

    fn with_model_directory(path: &Path) -> Result<Self, String> {
        let model = PianoModelV8::load(path).map_err(|error| error.to_string())?;
        Ok(Self::build(
            Model::Custom(Box::new(model)),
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

    fn snapshot(&self) -> Snapshot {
        presets::export_snapshot(&self.params, self.model())
    }

    fn apply(&self, snapshot: &Snapshot) -> Result<(ApplyReport, Vec<String>), String> {
        presets::apply_snapshot(&self.params, self.model(), snapshot)
    }

    fn set_offline(&self, offline: bool, wait: Duration) {
        self.params.recompute.set_offline_sync(offline, wait);
    }

    fn set_room_tail(&self, tail: RoomTail) -> Result<(), String> {
        self.room_tail.store(tail as u8, Relaxed);
        Ok(())
    }

    fn notice(&self) -> Option<&'static str> {
        self.params
            .stretch_unavailable(self.model())
            .then_some(STRETCH_WARNING)
    }

    fn attribution(&self) -> Option<String> {
        Some(model::attribution(self.model()))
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
        PianoEngine::new(self.model()).map_err(|error| error.to_string())
    }
}

impl Engine for PianoEngine {
    type Instrument = Piano;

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
        if matches!(index, ROOM | ROOM_LEVEL) {
            piano.params.apply_room(self);
        }
    }
}
