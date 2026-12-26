//! The electric pianos (Spec 006). Their model files, and the engine of the
//! struck bars (E-011); the electric clavichord's follows (E-012).

#![deny(unsafe_code)]

pub mod bars;
#[cfg(feature = "editor")]
pub mod editor;
mod instrument;
pub mod model;
pub mod model_file;
pub mod params;
mod presets;

pub use instrument::{ElectricPiano, ElectricPianoEngine};
