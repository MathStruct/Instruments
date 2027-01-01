#![deny(unsafe_code)]

use std::{ffi::CStr, io, path::Path, time::Duration};

use instruments_dsp::{Event, Processor, parallel::ExternalPoolHandle, room::RoomTail};
use instruments_params::midi_map::Pedal;
use instruments_params::{EditLimits, ParamStore, ParamTable, PresetFormat, Snapshot};

pub mod editor_notes;
pub mod exchange;
pub mod midi_map_file;
pub mod models;
pub mod presets;
pub mod swap;
pub use models::*;
pub use swap::{AudioEngineSlot, ModelManager, ModelSwapper};
pub mod state;
pub mod tunings;
pub mod version;

pub struct InstrumentInfo {
    /// Stable instrument identifier, in lowercase ASCII.
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub preset_extension: &'static str,
    pub factory_presets: &'static [(&'static CStr, &'static str)],
}

impl InstrumentInfo {
    pub const fn preset_format(&self) -> PresetFormat {
        PresetFormat {
            id: self.id,
            name: self.name,
        }
    }
}

/// One instance shared by the front end and its audio processor.
pub trait Instrument: Send + Sync + Sized + 'static {
    const INFO: InstrumentInfo;
    /// Whether a factory preset that names a model brings it. By default a factory preset changes
    /// settings and leaves the player's choice of model alone.
    const FACTORY_PRESETS_CHOOSE_MODEL: bool = false;
    /// Index of the smoothed output gain, in decibels.
    const GAIN: usize;
    const PARAMETERS: ParamTable;
    const EDIT_LIMITS: EditLimits;
    const NOTE_FIELDS: ParamTable = ParamTable::new(&[]);
    const STRING_FIELDS: ParamTable = ParamTable::new(&[]);
    const LEGACY_STATE: &'static [&'static [u32]] = &[];
    const BARE_STATE: bool = false;
    const QUALITY: Option<usize> = None;
    /// Index of the room on/off parameter, when present.
    const ROOM: Option<usize> = None;
    /// Index of the room engine parameter (0 convolution, 1 SSM), when present.
    const ROOM_ENGINE: Option<usize> = None;
    /// Index of the parameter the expression pedal (MIDI controller 11) moves, when present. A
    /// learned mapping of that controller replaces it.
    const EXPRESSION: Option<usize> = None;
    /// The same for the modulation wheel (MIDI controller 1). An on/off parameter switches at
    /// the middle of the wheel's way.
    const MODULATION: Option<usize> = None;

    type Engine: Engine<Instrument = Self>;

    /// Control-side ownership retained until the audio slot acknowledges installation.
    type LoadedModel: Send + Sync + 'static;
    /// Model hooks run off the audio thread, including parameter availability.
    fn embedded_models() -> Vec<ModelEntry> {
        vec![]
    }
    fn inspect_model_directory(_path: &Path) -> Result<ModelEntry, String> {
        Err("No external models".into())
    }
    fn load_model(&self, _entry: &ModelEntry) -> Result<Self::LoadedModel, String> {
        Err("No selectable models".into())
    }
    fn active_model(&self) -> ModelEntry {
        Self::embedded_models()
            .into_iter()
            .next()
            .unwrap_or_else(|| ModelEntry {
                key: format!("builtin:{}:", Self::INFO.id),
                id: instruments_params::ModelId {
                    name: Self::INFO.id.into(),
                    version: String::new(),
                },
                display_name: Self::INFO.name.into(),
                kind: Self::INFO.id.into(),
                kind_label: Self::INFO.name.into(),
                license: String::new(),
                sources_summary: String::new(),
                size_bytes: 0,
                capabilities: ModelCapabilities {
                    live_capable: true,
                    ..Default::default()
                },
                source: ModelSource::Embedded,
            })
    }
    fn set_loaded_model(&self, loaded: Self::LoadedModel);
    fn engine_for_model(&self, loaded: &Self::LoadedModel) -> Result<Self::Engine, String>;
    fn prepare_engine_for_entry(
        &self,
        entry: &ModelEntry,
        rate: f64,
        max_block: usize,
    ) -> Result<(Self::LoadedModel, Box<Self::Engine>), String> {
        let loaded = self.load_model(entry)?;
        let mut engine = Box::new(self.engine_for_model(&loaded)?);
        engine.activate(self, rate, max_block)?;
        engine.initialize_params(self);
        engine.apply_params(self);
        Ok((loaded, engine))
    }
    fn param_disabled_reason(&self, _index: usize) -> Option<&'static str> {
        None
    }
    fn new() -> Result<Self, String>;
    fn with_model_directory(path: &Path) -> Result<Self, String>;
    /// Cells in the order of `PARAMETERS`.
    fn store(&self) -> &ParamStore;
    /// Pick up host changes at a block boundary. This also runs on the audio thread.
    fn sync_params(&self);
    /// Publish one parameter change to the instrument on either thread.
    fn param_changed(&self, index: usize);
    fn snapshot(&self) -> Snapshot;
    /// Revalidate per-string state off the audio thread after an asynchronous model load.
    fn restore_string_edits(&self, _records: &[instruments_params::StringRecord]) {}
    /// Apply a snapshot on the main thread. An error leaves the instrument unchanged.
    fn apply(&self, snapshot: &Snapshot) -> Result<(presets::ApplyReport, Vec<String>), String>;
    fn set_offline(&self, offline: bool, wait: Duration);
    /// Whether the thread that prepares changed settings for an active engine has died: they
    /// arrive only after the next activation. For the control thread.
    fn worker_failed(&self) -> bool {
        false
    }
    /// Select the convolution room's tail for the next activation.
    fn set_room_tail(&self, _tail: RoomTail) -> Result<(), String> {
        Err(format!("{} has no room", Self::INFO.name))
    }
    fn notice(&self) -> Option<&'static str> {
        None
    }
    fn attribution(&self) -> Option<String> {
        None
    }
    fn validate_preset(snapshot: &Snapshot) -> Result<(), String>;

    /// Called on the audio thread, without allocation or locking.
    fn accepts_key(&self, key: u8) -> bool;
    /// Maps a played key to a sounding MIDI key before applying the instrument's filter.
    fn sounding_key(&self, played: u8, transpose: i8) -> Option<u8> {
        played
            .checked_add_signed(transpose)
            .filter(|&key| key < 128 && self.accepts_key(key))
    }
    /// As [`Self::sounding_key`], for a key played on a MIDI channel (0-based). An instrument
    /// with several keyboards gives each its own codes, up to 254 (255 means no key); they are
    /// opaque to the front ends (O-005).
    fn route_key(&self, _channel: u8, played: u8, transpose: i8) -> Option<u8> {
        self.sounding_key(played, transpose)
    }
    /// The MIDI channel (0-based) and key that play the key code `code`, the inverse of
    /// [`Self::route_key`] without transposition. A remote's on-screen keys go this way.
    fn midi_address(&self, code: u8) -> Option<(u8, u8)> {
        (code < 128).then_some((0, code))
    }
    /// Called on the audio thread, without allocation or locking.
    fn shape_velocity(&self, velocity: f32) -> f32;
    fn engine(&self) -> Result<Self::Engine, String>;
}

/// The rendering side of an instrument. Activation and worker setup may allocate.
/// Block, event, parameter and rendering methods may run on the audio thread and
/// must never allocate, lock or perform I/O.
pub trait Engine: Processor + Send {
    type Instrument: Instrument<Engine = Self>;

    fn activate(
        &mut self,
        instrument: &Self::Instrument,
        sample_rate: f64,
        max_block: usize,
    ) -> Result<(), String>;
    fn active_voices(&self) -> u32 {
        0
    }
    fn active_partials(&self) -> u32 {
        0
    }
    fn latency_samples(&self) -> u32 {
        0
    }
    fn begin_block(&mut self);
    fn end_block(&mut self);
    fn choke(&mut self, key: u8);
    /// Jumps to a linear output gain without smoothing; called before the engine first sounds.
    fn set_gain(&mut self, gain: f32);
    /// Whether the sustain pedal's hysteresis tracker is currently engaged (T-118, review M2).
    fn sustain_engaged(&self) -> bool {
        false
    }
    /// Sets the sustain pedal position without firing pedal-down noise or breath, carrying
    /// `engaged` across hysteresis bands when installing a fresh engine while the pedal is
    /// already held (T-118, review M2).
    fn set_sustain(&mut self, travel: f32, _engaged: bool) {
        self.event(instruments_dsp::Event::Sustain(travel));
    }
    /// Lifts `key` without firing key-release noise; used when replaying a note that was
    /// already struck and released during a fade-out (T-118, review M2).
    fn release_silent(&mut self, key: u8) {
        self.event(instruments_dsp::Event::NoteOff { key });
    }
    /// Whether the sostenuto pedal holds `key`'s note (T-118).
    fn caught(&self, key: u8) -> bool;
    /// Whether a note of `key` can ring on, wholly or partly damped, with its key up and the
    /// pedals as they are now (T-118).
    fn rings_released(&self, key: u8) -> bool;
    fn threads(&self) -> usize;
    fn set_threads(&mut self, threads: usize) -> io::Result<()>;
    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]);
    fn render_segment_with_external(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        handle: &ExternalPoolHandle,
        request: impl FnMut(usize) -> bool,
    );
    /// Initial settings for a newly activated plugin, before the first block.
    fn initialize_params(&mut self, instrument: &Self::Instrument);
    fn apply_params(&mut self, instrument: &Self::Instrument);
    fn param_changed(&mut self, instrument: &Self::Instrument, index: usize);
}

/// A pedal controller's value as travel 0…1.
pub fn travel(value: u8) -> f32 {
    f32::from(value.min(127)) / 127.0
}

/// The event for a pedal at `position`, 0 (up) to 127 (T-010): sustain and soft by travel,
/// sostenuto on/off.
pub fn pedal_event(pedal: Pedal, position: u8) -> Event {
    match pedal {
        Pedal::Sustain => Event::Sustain(travel(position)),
        Pedal::Sostenuto => Event::Sostenuto(position >= 64),
        Pedal::Soft => Event::Soft(travel(position)),
    }
}

/// The parameter and value the expression pedal (MIDI controller 11) or the modulation wheel
/// (controller 1) asks for, on an instrument that has one. Front ends use it for messages that no
/// learned mapping takes.
pub fn expression<I: Instrument>(
    message: instruments_params::midi_map::Message,
) -> Option<(usize, f32)> {
    use instruments_params::midi_map::Source;
    let index = match message.source {
        Source::Cc(11) => I::EXPRESSION,
        Source::Cc(1) => I::MODULATION,
        _ => None,
    }?;
    let desc = &I::PARAMETERS.entries()[index];
    let travel = f32::from(message.value.min(127)) / 127.0;
    Some((index, desc.clamp(desc.min + (desc.max - desc.min) * travel)))
}

/// MIDI's high-resolution velocity prefix (CC 88, T-119): the low seven bits of the velocity
/// of the next note-on or note-off on the same channel. A prefix of 0 is the same as none.
#[derive(Debug, Default)]
pub struct VelocityPrefix([u8; 16]);

impl VelocityPrefix {
    pub fn set(&mut self, channel: u8, value: u8) {
        self.0[usize::from(channel & 15)] = value & 127;
    }

    /// The normalised velocity of a note message on `channel`, which uses the prefix up.
    /// Without one it is `velocity / 127`; with one it lies between that and the next step
    /// (`(velocity + low / 128) / 127`), clamped to `1.0` so all MSB 127 prefixes saturate at
    /// full velocity while keeping unprefixed 7-bit velocities exact (review L3).
    pub fn take(&mut self, channel: u8, velocity: u8) -> f32 {
        let low = std::mem::take(&mut self.0[usize::from(channel & 15)]);
        ((f32::from(velocity.min(127)) + f32::from(low) / 128.0) / 127.0).min(1.0)
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_prefix_refines_one_note_of_its_channel() {
        let mut prefix = VelocityPrefix::default();
        for velocity in 0..=127 {
            assert_eq!(prefix.take(0, velocity), travel(velocity));
        }
        prefix.set(3, 64);
        assert_eq!(prefix.take(2, 100), travel(100));
        assert_eq!(prefix.take(3, 100), 100.5 / 127.0);
        assert_eq!(prefix.take(3, 100), travel(100));
        // monotonic over all 14 bits, and never above full velocity
        let mut last = 0.0;
        for value in 128..=0x3fffu16 {
            prefix.set(0, (value & 127) as u8);
            let velocity = prefix.take(0, (value >> 7) as u8);
            assert!(velocity >= last && velocity <= 1.0);
            last = velocity;
        }
        prefix.set(0, 64);
        prefix.clear();
        assert_eq!(prefix.take(0, 1), travel(1));
        // MSB 126 refines strictly below 1.0; MSB 127 saturates at 1.0 for all LSB values.
        for low in [0u8, 1, 64, 127] {
            prefix.set(0, low);
            let v126 = prefix.take(0, 126);
            assert!(v126 >= travel(126) && v126 < 1.0);
            prefix.set(0, low);
            assert_eq!(prefix.take(0, 127), 1.0);
        }
    }
}
