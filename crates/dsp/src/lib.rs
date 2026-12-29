//! Framework-free DSP core of the Instruments plugins ([ADR-0002]).
//!
//! Nothing here knows about CLAP or any plugin framework. A [`Processor`] is prepared once for a
//! sample rate and a maximum block size (it may allocate there), then driven from the audio thread
//! with [`Processor::event`] and [`Processor::render`], which must never allocate, lock or block.
//!
//! Sample-accurate timing is the caller's job: it renders up to an event's sample offset, applies
//! the event, and continues. That keeps processors independent of how a host slices its blocks.
//!
//! [ADR-0002]: https://mathstruct.github.io/Instruments/decisions/adr-0002-dsp-core-independent-of-the-plugin-framework

#![deny(unsafe_code)]

pub mod adaptive;
pub mod contact;
pub mod fade_strikes;
#[allow(unsafe_code)] // FTZ/DAZ control registers, local to this module
mod ftz;
pub mod half_band;
pub mod limiter;
pub mod low_rate;
pub mod mic;
pub mod noise_band;
pub mod parallel;
pub mod resample;
pub mod resonator;
pub mod room;
mod sine;

pub use ftz::DenormalGuard;
pub use sine::SineVoices;

/// An event a processor reacts to, applied between two samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A key goes down. `velocity` is normalised to `0.0..=1.0`.
    NoteOn { key: u8, velocity: f32 },
    /// A key goes up.
    NoteOff { key: u8 },
    /// The sustain pedal's travel, `0.0` (up) to `1.0` (down) (T-010 D1): fully down, no key is
    /// damped; in the processor's half-pedal zone the dampers damp partly.
    Sustain(f32),
    /// The sostenuto pedal goes down (`true`) or up (`false`) (T-010 D3): going down it holds up
    /// the dampers of the keys that are down at that moment, until it goes up.
    Sostenuto(bool),
    /// The soft pedal, `0.0` (up) to `1.0` (down) (T-010 D4): it changes the next strikes only.
    Soft(f32),
    /// Stop every sounding note at once and lift the pedals (MIDI "all sound off", transport
    /// stop). MIDI's "all notes off" is a `NoteOff` for each held key instead (T-119).
    AllNotesOff,
    /// Output gain, as a linear factor. Processors smooth it.
    Gain(f32),
}

/// A sound generator or effect driven from the audio thread.
pub trait Processor {
    /// Prepares for playback at `sample_rate` with blocks of at most `max_block` samples.
    /// May allocate. Resets all state.
    fn prepare(&mut self, sample_rate: f64, max_block: usize);

    /// Silences all state without reallocating.
    fn reset(&mut self);

    /// Applies an event at the current position.
    fn event(&mut self, event: Event);

    /// Renders the next `left.len()` samples, **overwriting** both buffers (equal lengths).
    fn render(&mut self, left: &mut [f32], right: &mut [f32]);

    /// Whether the processor currently produces sound (lets the host put the plugin to sleep).
    fn is_active(&self) -> bool;
}

/// Converts decibels to a linear gain factor.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Converts a MIDI key number to its equal-tempered frequency (A4 = key 69 = 440 Hz).
#[inline]
pub fn key_to_hz(key: u8) -> f32 {
    440.0 * 2f32.powf((key as f32 - 69.0) / 12.0)
}
