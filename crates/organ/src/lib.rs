//! Instruments Organ (Spec 004): a small organ of self-oscillating flue and reed pipes on two
//! manuals and a pedal. The pipes come from `models/pipe-organ/`, designed in Julia
//! (`training/src/organ/PipeOrgan.jl`) from published physics.

#![deny(unsafe_code)]

pub mod dsp;
pub mod keys;
pub mod model;
pub mod model_file;
pub mod params;
pub mod presets;

mod instrument;
pub use dsp::OrganEngine;
pub use instrument::Organ;

#[cfg(feature = "editor")]
pub mod editor;
