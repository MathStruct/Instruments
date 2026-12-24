//! The piano engine, stage 1: the *measured modal* model of format v6 (T-008, T-042, T-050, T-035).
//!
//! 88 key states whose modes are complex one-pole resonators in delta form (Piano 13), excited
//! per note-on through a hammer contact of a few milliseconds (T-042: the strike's amplitude
//! passes from a pending state to the mode along a Hann pulse's running integral), heard
//! through complex gains per output channel, damped by the key's damper when the key is up and
//! the sustain pedal is not held. A resistive bridge couples the prompt modes of undamped keys.
//! With the bridge disabled, playback is checked against the Julia reference's format-v6
//! golden vectors.

pub mod attack;
mod coeffs;
mod core;
mod edits;
mod engine;
mod exchange;
mod quality;
pub use quality::{
    EngineRateCap, PhantomKeyCap, QualityLevel, QualityProfile, QualitySettings, SympatheticRate,
};
mod key;
mod measured;
mod measured_tasks;
mod model;
pub mod physical;
pub mod readouts;
mod room;
mod sympathetic;
mod tuning;
pub mod variant;
mod variation;

pub use attack::NoisesModel;
pub use coeffs::Settings;
pub use edits::{MAX_STRINGS, NoteEdits, NoteField, StringEdits, StringField};
pub use engine::{ACTIVITY_THRESHOLD, PedalSettings, Pedals, PianoEngine, PianoKeyState};
pub use exchange::{ExternalTuning, SettingsRequests};
pub use instruments_dsp::{contact, resonator};
use instruments_dsp::{parallel, resample};
pub use model::{ModelError, PianoModel};
pub use parallel::{DEFAULT_MIN_WORK_PER_TASK, ExternalPoolHandle, MAX_THREADS, RealTimePool};
pub use physical::{PhantomMode, PhantomModelData, PhantomParity, PhysicalModelData};
pub use tuning::KeyTargets;

pub use variant::{AttackChoice, Board, EngineVariant, VariantError};
