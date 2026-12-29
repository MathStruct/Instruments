//! A console tonewheel organ (Spec 004) as a fixed chain of stages, not as voices: 91 wheels,
//! key contacts on busbars, percussion, scanner vibrato, preamp, rotary speaker.
//!
//! Like the rest of the DSP code it knows no plugin framework (ADR-0002). [`TonewheelOrgan`] allocates in
//! [`TonewheelOrgan::new`] only. The caller renders up to an event's sample, applies the event with
//! [`TonewheelOrgan::event`] and continues; the output does not depend on how the blocks are sliced.
//!
//! The constants are in [`model`], each marked as documented, measured by others or estimated.

#![deny(unsafe_code)]

mod console;
mod contacts;
#[cfg(feature = "editor")]
pub mod editor;
mod engine;
mod generator;
#[cfg(test)]
mod golden;
mod instrument;
pub mod keys;
pub mod model;
pub mod params;
mod preamp;
pub mod presets;
mod rotary;
mod scanner;
mod settings;
mod valve;

pub use console::Preset;
pub use engine::{Event, TonewheelOrgan};
pub use instrument::{Tonewheel, TonewheelEngine};
pub use keys::Keyboard;
pub use model::{Footage, Manual, wheel_for};
pub use rotary::Speed;
pub use scanner::Vibrato;
pub use settings::Setting;

/// Samples computed at once inside the engine. Not audible: every stage is exact per sample.
pub(crate) const CHUNK: usize = 32;

/// One-pole coefficient for the time constant `tau` in seconds.
pub(crate) fn one_pole(tau: f64, sample_rate: f64) -> f32 {
    (1.0 - (-1.0 / (tau * sample_rate)).exp()) as f32
}

/// A control value that follows its target with a one-pole and lands on it exactly.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Smooth {
    pub now: f32,
    pub target: f32,
    coef: f32,
}

impl Smooth {
    pub fn new(value: f32, tau: f64, sample_rate: f64) -> Self {
        Self {
            now: value,
            target: value,
            coef: one_pole(tau, sample_rate),
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let gap = self.target - self.now;
        if gap.abs() < 1e-6 {
            self.now = self.target;
        } else {
            let next = self.now + gap * self.coef;
            // At high rates the last steps are too small for f32 to move by.
            self.now = if next == self.now { self.target } else { next };
        }
        self.now
    }

    pub fn snap(&mut self) {
        self.now = self.target;
    }
}

/// Decibels to a linear factor.
pub(crate) fn db(value: f32) -> f32 {
    10f32.powf(value / 20.0)
}

/// SplitMix64: small, seeded, the same on every platform.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rng(pub u64);

impl Rng {
    pub fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `0.0..1.0`.
    pub fn unit(&mut self) -> f32 {
        (self.bits() >> 40) as f32 / (1u32 << 24) as f32
    }

    /// Uniform in `-1.0..1.0`.
    pub fn signed(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }
}

#[cfg(test)]
mod smooth_tests {
    use super::Smooth;

    #[test]
    fn a_glide_arrives_at_every_rate() {
        for rate in [44_100.0, 48_000.0, 192_000.0, 384_000.0] {
            for tau in [0.01, 0.02, 0.05] {
                for (from, to) in [(0.4, 1.0), (0.0, 1.0), (1.0, 0.0), (15.0, 16.0)] {
                    let mut x = Smooth::new(from, tau, rate);
                    x.target = to;
                    for _ in 0..2 * rate as usize {
                        x.next();
                    }
                    assert_eq!(x.now, to, "{rate} Hz, {tau} s from {from}");
                }
            }
        }
    }
}
