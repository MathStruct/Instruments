//! Two transistor combo organs of the 1960s, computed from their circuit diagrams: one with
//! drawbars, one with tabs ([`Model`]).
//!
//! Both work alike. Twelve oscillators and chains of dividers run all the time; a key closes
//! contacts that put several octaves on busbars; a passive network of resistors, capacitors and
//! coils forms the voices. [`network`] solves that network as it is drawn, so everything that
//! follows from it is there without being modelled: chords that load their busbar, tabs that change
//! each other's sound, formants that stay where they are while the notes move.
//!
//! Behind the organ there can be a spring reverberation (`spring`) and the guitar amplifier most of
//! these organs were played through (`amp`); both are off in a new organ.
//!
//! Like the rest of the DSP code it knows no plugin framework (ADR-0002). [`ComboOrgan`] allocates
//! in [`ComboOrgan::new`] only. The caller renders up to an event's sample, applies the event with
//! [`ComboOrgan::event`] and continues; the output does not depend on how the blocks are sliced.
//!
//! The constants are in [`model`], each marked as documented, derived or estimated.

#![deny(unsafe_code)]

mod amp;
mod contacts;
mod drawbars;
#[cfg(feature = "editor")]
pub mod editor;
mod engine;
mod generator;
pub mod instrument;
pub mod model;
pub mod network;
pub mod params;
pub mod presets;
mod settings;
mod spring;
pub mod tabs;
mod valve;

pub use engine::{ComboOrgan, Event};
pub use model::{Model, Tab, TabSet};
pub use settings::Setting;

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
            coef: (1.0 - (-1.0 / (tau * sample_rate)).exp()) as f32,
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let gap = self.target - self.now;
        if gap.abs() < 1e-5 {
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

/// SplitMix64: small, seeded, the same on every platform.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rng(pub u64);

impl Rng {
    /// Uniform in `0.0..1.0`.
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u32 << 24) as f32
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
