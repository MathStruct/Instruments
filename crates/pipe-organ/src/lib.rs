//! Instruments Pipe Organ (Spec 005): a small organ of self-oscillating flue and reed pipes on two
//! manuals and a pedal. The pipes come from `models/pipe-organ/`, designed in Julia
//! (`training/src/organ/PipeOrgan.jl`) from published physics.

#![deny(unsafe_code)]

pub mod dsp;
pub mod keys;
pub mod model;
pub mod model_file;
pub mod params;
pub mod presets;
pub mod tuning;

mod instrument;
pub use dsp::PipeOrganEngine;
pub use instrument::PipeOrgan;

#[cfg(feature = "editor")]
pub mod editor;
