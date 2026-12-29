//! The organ as an [`Instrument`]: its parameters, state and MIDI (H-005). A thin layer over
//! [`TonewheelOrgan`], which knows nothing of it.

use std::{io, path::Path, time::Duration};

use instruments_dsp::{Event as KeyEvent, Processor, low_rate, parallel::ExternalPoolHandle};
use instruments_instrument::{Engine, Instrument, InstrumentInfo, presets::ApplyReport};
use instruments_params::{EditLimits, ParamStore, ParamTable, Snapshot};

use crate::keys::{FIRST_MIDI, Keyboard, decode};
use crate::{Event, Speed, TonewheelOrgan, params, presets};

/// Which organ of the series: its wheels, leaks and contacts. Fixed, so that a project always
/// sounds the same.
const SEED: u64 = 1;

/// Sample rates in hertz that the instrument takes. Below `ENGINE_RATE` the engine runs at a
/// multiple of the rate, see [`low_rate`].
const MIN_RATE: f64 = 1_000.0;
const ENGINE_RATE: f64 = 22_050.0;
const MAX_RATE: f64 = 1_536_000.0;

/// One organ with its parameters.
pub struct Tonewheel {
    store: ParamStore,
}

impl Instrument for Tonewheel {
    const INFO: InstrumentInfo = InstrumentInfo {
        id: "tonewheel-organ",
        name: "Tonewheel Organ",
        description: "Tonewheel organ with percussion, scanner vibrato and rotary speaker (work in progress)",
        preset_extension: "intonewheel",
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
    const EXPRESSION: Option<usize> = Some(params::EXPRESSION);
    const MODULATION: Option<usize> = Some(params::ROTARY_SPEED);

    type Engine = TonewheelEngine;
    type LoadedModel = ();

    fn set_loaded_model(&self, (): ()) {}

    fn engine_for_model(&self, (): &()) -> Result<TonewheelEngine, String> {
        self.engine()
    }

    fn new() -> Result<Self, String> {
        Ok(Self {
            store: ParamStore::new(params::PARAMETERS),
        })
    }

    fn with_model_directory(_path: &Path) -> Result<Self, String> {
        Err("The tonewheel organ has only its built-in model".into())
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
            return Err("The wheels' gears fix the tuning: Scala files are not used".into());
        }
        Ok(())
    }

    fn accepts_key(&self, key: u8) -> bool {
        decode(key).is_some()
    }

    fn route_key(&self, channel: u8, played: u8, transpose: i8) -> Option<u8> {
        Keyboard::of_channel(channel).code_of_midi(played.checked_add_signed(transpose)?)
    }

    fn midi_address(&self, code: u8) -> Option<(u8, u8)> {
        let (keyboard, key) = decode(code)?;
        Some((keyboard.channel(), FIRST_MIDI + key))
    }

    fn shape_velocity(&self, velocity: f32) -> f32 {
        velocity
    }

    fn engine(&self) -> Result<TonewheelEngine, String> {
        Ok(TonewheelEngine::default())
    }
}

/// The organ behind the interface that all instruments share. Silent until activated.
pub struct TonewheelEngine {
    organ: Option<TonewheelOrgan>,
    /// Samples of the engine for each of the host's.
    factor: usize,
    gain: f32,
    /// The value of each parameter that the organ has.
    sent: [f32; params::PARAM_COUNT],
    held: [u64; 3],
    /// Whether the sustain pedal is down, and whether it has flipped the speed switch.
    pedal: bool,
    flipped: bool,
}

impl Default for TonewheelEngine {
    fn default() -> Self {
        Self {
            organ: None,
            factor: 1,
            gain: 1.0,
            sent: [f32::NAN; params::PARAM_COUNT],
            held: [0; 3],
            pedal: false,
            flipped: false,
        }
    }
}

impl TonewheelEngine {
    /// The keys that are down on a keyboard, lowest key in bit 0.
    pub fn held_keys(&self, keyboard: Keyboard) -> u64 {
        self.held[keyboard as usize]
    }

    /// Speeds of horn and drum in hertz.
    pub fn rotary_speeds(&self) -> [f64; 2] {
        self.organ
            .as_ref()
            .map_or([0.0; 2], TonewheelOrgan::rotary_speeds)
    }

    fn send(&mut self, event: Event) {
        if let Some(organ) = &mut self.organ {
            organ.event(event);
        }
    }

    fn key(&mut self, code: u8, down: Option<f32>) {
        let Some((keyboard, key)) = decode(code) else {
            return;
        };
        let bit = 1 << key;
        let held = &mut self.held[keyboard as usize];
        match down {
            Some(speed) => {
                *held |= bit;
                self.send(keyboard.press(key, speed));
            }
            None => {
                *held &= !bit;
                self.send(keyboard.release(key));
            }
        }
    }

    /// Sets the speed of the rotors from the switch, the brake and the pedal.
    fn turn(&mut self) {
        let on = |i: usize| self.sent[i] >= 0.5;
        let fast = on(params::ROTARY_SPEED) != self.flipped;
        self.send(Event::RotarySpeed(match (on(params::ROTARY_BRAKE), fast) {
            (true, _) => Speed::Stop,
            (_, true) => Speed::Fast,
            (_, false) => Speed::Slow,
        }));
    }

    /// Hands on what has changed since the last call.
    fn follow(&mut self, instrument: &Tonewheel, index: usize) {
        let cells = instrument.store.cells();
        let value = cells[index].applied_value();
        if value != self.sent[index] {
            self.send_param(instrument, index);
        }
    }

    fn send_param(&mut self, instrument: &Tonewheel, index: usize) {
        let cells = instrument.store.cells();
        self.sent[index] = cells[index].applied_value();
        if matches!(index, params::ROTARY_SPEED | params::ROTARY_BRAKE) {
            // The switch itself counts from here on, wherever the pedal had put it.
            if index == params::ROTARY_SPEED {
                self.flipped = false;
            }
            self.turn();
        } else if let Some(event) = params::event(cells, index) {
            self.send(event);
        }
    }
}

impl Processor for TonewheelEngine {
    fn prepare(&mut self, sample_rate: f64, _max_block: usize) {
        self.factor = low_rate::factor(sample_rate, ENGINE_RATE);
        let mut organ = TonewheelOrgan::new(sample_rate * self.factor as f64, SEED);
        organ.event(Event::Gain(self.gain));
        self.organ = Some(organ);
        self.sent = [f32::NAN; params::PARAM_COUNT];
        self.reset();
    }

    fn reset(&mut self) {
        self.held = [0; 3];
        self.pedal = false;
        if let Some(organ) = &mut self.organ {
            organ.reset();
        }
    }

    fn event(&mut self, event: KeyEvent) {
        match event {
            KeyEvent::NoteOn { key, velocity } => self.key(key, Some(velocity)),
            KeyEvent::NoteOff { key } => self.key(key, None),
            KeyEvent::AllNotesOff => {
                self.reset();
            }
            KeyEvent::Gain(gain) => {
                self.gain = gain;
                self.send(Event::Gain(gain));
            }
            // An organ has no dampers; the pedal is the foot switch of the rotary speaker: each
            // press changes between slow and fast.
            KeyEvent::Sustain(travel) => {
                let down = travel >= 0.5;
                if down && !self.pedal {
                    self.flipped = !self.flipped;
                    self.turn();
                }
                self.pedal = down;
            }
            KeyEvent::Sostenuto(_) | KeyEvent::Soft(_) => {}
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
        self.organ.as_ref().is_some_and(TonewheelOrgan::is_active)
    }
}

impl Engine for TonewheelEngine {
    type Instrument = Tonewheel;

    fn activate(&mut self, _: &Tonewheel, rate: f64, max_block: usize) -> Result<(), String> {
        if !(MIN_RATE..=MAX_RATE).contains(&rate) {
            return Err(format!("The organ cannot run at {rate} Hz"));
        }
        self.prepare(rate, max_block);
        Ok(())
    }

    fn active_voices(&self) -> u32 {
        self.held.iter().map(|keys| keys.count_ones()).sum()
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

    fn sustain_engaged(&self) -> bool {
        self.pedal
    }

    /// The pedal's position without a press: the rotors keep their speed.
    fn set_sustain(&mut self, travel: f32, _engaged: bool) {
        self.pedal = travel >= 0.5;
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

    /// Before the first block: the organ stands where the parameters are, without gliding there.
    fn initialize_params(&mut self, instrument: &Tonewheel) {
        self.apply_params(instrument);
        self.reset();
    }

    fn apply_params(&mut self, instrument: &Tonewheel) {
        for index in 0..params::PARAM_COUNT {
            self.follow(instrument, index);
        }
    }

    fn param_changed(&mut self, instrument: &Tonewheel, index: usize) {
        if index == params::ROTARY_SPEED {
            // A command to the switch, also where it already stands: the pedal may have turned the
            // speed over since.
            self.send_param(instrument, index);
        } else {
            self.follow(instrument, index);
        }
    }
}
