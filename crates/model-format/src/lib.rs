//! Reads and validates Instruments model files (ADR-0003): a directory with `manifest.toml`,
//! `model.safetensors` and optionally `golden.safetensors`, written by the Julia package
//! `InstrumentsTraining`.
//!
//! Layout rule (docs/architecture/model-pipeline.md): a tensor's safetensors shape is the Julia
//! shape and its bytes are row-major, so Julia's `A[i, j, …]` is [`Array::at`]`(&[i-1, j-1, …])`.
//!
//! The piano's format is [`piano::PianoModelV7`] (`format = "piano-modal"`, `format_version = 7`),
//! supporting both `model = "measured-modal"` and `model = "physical"`.
//! Loading reads files and allocates: call it off the audio thread. A model that fails any check
//! is refused with an [`Error`], never half-loaded.

mod error;
pub mod piano;
mod tensors;

pub use error::Error;
pub use tensors::{Array, Element, TensorEntry};

/// `Result` with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// File names inside a model directory.
pub const MANIFEST_FILE: &str = "manifest.toml";
/// The model's tensors.
pub const MODEL_FILE: &str = "model.safetensors";
/// Golden test vectors.
pub const GOLDEN_FILE: &str = "golden.safetensors";
