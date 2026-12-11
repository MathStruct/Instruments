//! Reads and validates Instruments model files (ADR-0003): a directory with `manifest.toml`,
//! `model.safetensors` and optionally `golden.safetensors`, written by the Julia package
//! `InstrumentsTraining`.
//!
//! Layout rule (docs/architecture/model-pipeline.md): a tensor's safetensors shape is the Julia
//! shape and its bytes are row-major, so Julia's `A[i, j, …]` is [`Array::at`]`(&[i-1, j-1, …])`.
//!
//! Loading reads files and allocates: call it off the audio thread. A model that fails any check
//! is refused with an [`Error`], never half-loaded.

use std::path::PathBuf;

mod error;
mod tensors;

pub use error::Error;
pub use tensors::{Array, Element, TensorEntry, TensorFile};

/// `Result` with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// File names inside a model directory.
pub const MANIFEST_FILE: &str = "manifest.toml";
/// The model's tensors.
pub const MODEL_FILE: &str = "model.safetensors";
/// Golden test vectors.
pub const GOLDEN_FILE: &str = "golden.safetensors";

/// Reads a model file, retaining its path on I/O errors.
pub fn read_file(path: PathBuf) -> Result<Vec<u8>> {
    std::fs::read(&path).map_err(|source| Error::Io { path, source })
}

/// Deserializes manifest TOML into the caller's format.
pub fn decode_manifest<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    toml::from_str(text).map_err(Error::Manifest)
}
