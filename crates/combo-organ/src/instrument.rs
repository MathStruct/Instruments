//! Both organs as [`Instrument`]s: parameters, state and MIDI (C-003). A thin layer over
//! [`ComboOrgan`], which knows nothing of it.

use std::{ffi::CStr, io, marker::PhantomData, path::Path, time::Duration};

use instruments_dsp::{Event as KeyEvent, Processor, low_rate, parallel::ExternalPoolHandle};
use instruments_instrument::{Engine, Instrument, InstrumentInfo, presets::ApplyReport};
use instruments_params::{EditLimits, ParamStore, ParamTable, Snapshot};

use crate::model::{BASS_KEYS, KEYS};
use crate::{ComboOrgan, Event, Model, params, presets};

/// Which organ of the series: its tuning and contacts. Fixed, so that a project always sounds the
/// same.
const SEED: u64 = 1;
/// Sample rates in hertz that the instrument takes. Below `ENGINE_RATE` the engine runs at a
/// multiple of the rate, see [`low_rate`].
const MIN_RATE: f64 = 1_000.0;
const ENGINE_RATE: f64 = 22_050.0;
const MAX_RATE: f64 = 1_536_000.0;
/// Lowest key of the manual as a MIDI number, at 8′.
pub const FIRST_MIDI: u8 = 48;
/// Lowest key of the tab organ's bass section. It lies directly below the manual, so that one
/// keyboard plays both.
pub const FIRST_BASS: u8 = FIRST_MIDI - BASS_KEYS as u8;

/// What tells the two organs apart.
pub trait Kind: Send + Sync + 'static {
    const MODEL: Model;
    const ID: &'static str;
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    const EXTENSION: &'static str;
    const PRESETS: &'static [(&'static CStr, &'static str)];
    const PARAMETERS: ParamTable;
}

pub struct Drawbars;
pub struct Tabs;

impl Kind for Drawbars {
    const MODEL: Model = Model::Drawbars;
    const ID: &'static str = "drawbar-combo-organ";
    const NAME: &'static str = "Drawbar Combo Organ";
    const DESCRIPTION: &'static str =
        "Transistor combo organ with drawbars, computed from its circuit (work in progress)";
    const EXTENSION: &'static str = "indrawbarcombo";
    const PRESETS: &'static [(&'static CStr, &'static str)] = presets::DRAWBARS;
    const PARAMETERS: ParamTable = params::DRAWBAR_PARAMETERS;
}

impl Kind for Tabs {
    const MODEL: Model = Model::Tabs;
    const ID: &'static str = "tab-combo-organ";
    const NAME: &'static str = "Tab Combo Organ";
    const DESCRIPTION: &'static str =
        "Transistor combo organ with tabs, computed from its circuit (work in progress)";
    const EXTENSION: &'static str = "intabcombo";
    const PRESETS: &'static [(&'static CStr, &'static str)] = presets::TABS;
    const PARAMETERS: ParamTable = params::TAB_PARAMETERS;
}

/// One organ with its parameters.
pub struct Combo<K: Kind> {
    store: ParamStore,
    kind: PhantomData<K>,
}

pub type DrawbarCombo = Combo<Drawbars>;
pub type TabCombo = Combo<Tabs>;

/// The key of the manual, or of the bass section, behind a MIDI key.
enum Key {
    Manual(u8),
    Bass(u8),
}

fn decode(model: Model, key: u8) -> Option<Key> {
    if let Some(k) = key.checked_sub(FIRST_MIDI) {
        return (usize::from(k) < KEYS).then_some(Key::Manual(k));
    }
    let k = key.checked_sub(FIRST_BASS)?;
    (model == Model::Tabs).then_some(Key::Bass(k))
}

impl<K: Kind> Instrument for Combo<K> {
    const INFO: InstrumentInfo = InstrumentInfo {
        id: K::ID,
        name: K::NAME,
        description: K::DESCRIPTION,
        preset_extension: K::EXTENSION,
        factory_presets: K::PRESETS,
    };
    const GAIN: usize = params::GAIN;
    const PARAMETERS: ParamTable = K::PARAMETERS;
    const EDIT_LIMITS: EditLimits = EditLimits {
        first_note: 0,
        last_note: 0,
        strings_per_note: 0,
        note_records: 0,
        string_records: 0,
    };
    const EXPRESSION: Option<usize> = Some(params::index(K::PARAMETERS, params::PEDAL_ID));
    const MODULATION: Option<usize> = Some(params::index(K::PARAMETERS, params::VIBRATO_ID));

    type Engine = ComboEngine<K>;
    type LoadedModel = ();

    fn set_loaded_model(&self, (): ()) {}

    fn engine_for_model(&self, (): &()) -> Result<ComboEngine<K>, String> {
        self.engine()
    }

    fn new() -> Result<Self, String> {
        Ok(Self {
            store: ParamStore::new(K::PARAMETERS),
            kind: PhantomData,
        })
    }

    fn with_model_directory(_path: &Path) -> Result<Self, String> {
        Err("The combo organs have only their built-in models".into())
    }

    fn store(&self) -> &ParamStore {
        &self.store
    }

    // The engine reads the parameters itself, once per block.
    fn sync_params(&self) {}
    fn param_changed(&self, _index: usize) {}

    fn snapshot(&self) -> Snapshot {
        self.store.snapshot(None)
    }

    fn apply(&self, snapshot: &Snapshot) -> Result<(ApplyReport, Vec<String>), String> {
        Self::validate_preset(snapshot)?;
        self.store.apply_snapshot(snapshot);
        let report = ApplyReport::default();
        let warnings = report.warnings();
        Ok((report, warnings))
    }

    fn set_offline(&self, _offline: bool, _wait: Duration) {}

    fn validate_preset(snapshot: &Snapshot) -> Result<(), String> {
        if snapshot.tuning.is_some() {
            return Err("The dividers fix the octaves: Scala files are not used".into());
        }
        Ok(())
    }

    fn accepts_key(&self, key: u8) -> bool {
        decode(K::MODEL, key).is_some()
    }

    fn midi_address(&self, code: u8) -> Option<(u8, u8)> {
        decode(K::MODEL, code).map(|_| (0, code))
    }

    fn shape_velocity(&self, velocity: f32) -> f32 {
        velocity
    }

    fn engine(&self) -> Result<ComboEngine<K>, String> {
        Ok(ComboEngine {
            organ: None,
            factor: 1,
            gain: 1.0,
            sent: vec![f32::NAN; K::PARAMETERS.entries().len()],
            held: 0,
            kind: PhantomData,
        })
    }
}

/// The organ behind the interface that all instruments share. Silent until activated.
pub struct ComboEngine<K: Kind> {
    organ: Option<Box<ComboOrgan>>,
    /// Samples of the engine for each of the host's.
    factor: usize,
    gain: f32,
    /// The value of each parameter that the organ has.
    sent: Vec<f32>,
    held: u128,
    kind: PhantomData<K>,
}

impl<K: Kind> ComboEngine<K> {
    /// The MIDI keys that are down, as bits.
    pub fn held_keys(&self) -> u128 {
        self.held
    }

    fn send(&mut self, event: Event) {
        if let Some(organ) = &mut self.organ {
            organ.event(event);
        }
    }

    fn key(&mut self, midi: u8, down: Option<f32>) {
        let Some(key) = decode(K::MODEL, midi) else {
            return;
        };
        let bit = 1u128 << midi;
        self.held = if down.is_some() {
            self.held | bit
        } else {
            self.held & !bit
        };
        self.send(match (key, down) {
            (Key::Manual(key), Some(speed)) => Event::KeyDown { key, speed },
            (Key::Manual(key), None) => Event::KeyUp { key },
            (Key::Bass(key), Some(_)) => Event::BassDown { key },
            (Key::Bass(key), None) => Event::BassUp { key },
        });
    }

    /// Hands on what has changed since the last call.
    fn follow(&mut self, instrument: &Combo<K>, index: usize) {
        let cell = &instrument.store.cells()[index];
        let value = cell.applied_value();
        if value == self.sent[index] {
            return;
        }
        self.sent[index] = value;
        if let Some(event) = params::event(cell) {
            self.send(event);
        }
    }
}

impl<K: Kind> Processor for ComboEngine<K> {
    fn prepare(&mut self, sample_rate: f64, _max_block: usize) {
        self.factor = low_rate::factor(sample_rate, ENGINE_RATE);
        let mut organ = Box::new(ComboOrgan::new(
            K::MODEL,
            sample_rate * self.factor as f64,
            SEED,
        ));
        organ.event(Event::Gain(self.gain));
        self.organ = Some(organ);
        self.sent.fill(f32::NAN);
        self.reset();
    }

    fn reset(&mut self) {
        self.held = 0;
        if let Some(organ) = &mut self.organ {
            organ.reset();
        }
    }

    /// The organs have no pedals but the one for the volume, which is a parameter.
    fn event(&mut self, event: KeyEvent) {
        match event {
            KeyEvent::NoteOn { key, velocity } => self.key(key, Some(velocity)),
            KeyEvent::NoteOff { key } => self.key(key, None),
            KeyEvent::AllNotesOff => self.reset(),
            KeyEvent::Gain(gain) => {
                self.gain = gain;
                self.send(Event::Gain(gain));
            }
            KeyEvent::Sustain(_) | KeyEvent::Sostenuto(_) | KeyEvent::Soft(_) => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        match &mut self.organ {
            Some(organ) => {
                low_rate::render(self.factor, left, right, |l, r| organ.render(l, r));
            }
            None => {
                left.fill(0.0);
                right.fill(0.0);
            }
        }
    }

    fn is_active(&self) -> bool {
        self.organ.as_ref().is_some_and(|organ| organ.is_active())
    }
}

impl<K: Kind> Engine for ComboEngine<K> {
    type Instrument = Combo<K>;

    fn activate(&mut self, _: &Combo<K>, rate: f64, max_block: usize) -> Result<(), String> {
        if !(MIN_RATE..=MAX_RATE).contains(&rate) {
            return Err(format!("The organ cannot run at {rate} Hz"));
        }
        self.prepare(rate, max_block);
        Ok(())
    }

    fn active_voices(&self) -> u32 {
        self.held.count_ones()
    }

    fn begin_block(&mut self) {}
    fn end_block(&mut self) {}

    fn choke(&mut self, key: u8) {
        self.key(key, None);
    }

    fn set_gain(&mut self, gain: f32) {
        self.event(KeyEvent::Gain(gain));
        self.reset();
    }

    fn set_sustain(&mut self, _travel: f32, _engaged: bool) {}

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

    /// Before the first block: the organ stands where the parameters are, without gliding there.
    fn initialize_params(&mut self, instrument: &Combo<K>) {
        self.apply_params(instrument);
        self.reset();
    }

    fn apply_params(&mut self, instrument: &Combo<K>) {
        for index in 0..K::PARAMETERS.entries().len() {
            self.follow(instrument, index);
        }
    }

    fn param_changed(&mut self, instrument: &Combo<K>, index: usize) {
        self.follow(instrument, index);
    }
}
