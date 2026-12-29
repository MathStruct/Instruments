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
mod golden;
mod manifest;
mod tensors;

pub use error::Error;
pub use golden::{EventKind, GoldenEvent, GoldenVectors};
pub use manifest::{
    Fit, GoldenSpec, Source, check_golden_file, check_sources, finite_nonneg, finite_pos, is_label,
    nonempty, read_manifest,
};
pub use tensors::{Array, Element, TensorEntry, TensorFile};

/// `Result` with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// File names inside a model directory.
pub const MANIFEST_FILE: &str = "manifest.toml";
/// The model's tensors.
pub const MODEL_FILE: &str = "model.safetensors";
/// Golden test vectors.
pub const GOLDEN_FILE: &str = "golden.safetensors";

/// Largest tensor file that is read: a damaged or hostile directory must not exhaust memory.
pub const MAX_MODEL_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// Reads a model file of at most [`MAX_MODEL_FILE_BYTES`], retaining its path on I/O errors.
pub fn read_file(path: PathBuf) -> Result<Vec<u8>> {
    use std::io::Read as _;
    let too_large = |path: &std::path::Path| {
        Error::Invalid(format!(
            "{} exceeds {} MiB",
            path.display(),
            MAX_MODEL_FILE_BYTES / (1024 * 1024)
        ))
    };
    let io = |source| Error::Io {
        path: path.clone(),
        source,
    };
    let file = std::fs::File::open(&path).map_err(io)?;
    let size = file.metadata().map_err(io)?.len();
    if size > MAX_MODEL_FILE_BYTES {
        return Err(too_large(&path));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    // The file may grow while it is read.
    file.take(MAX_MODEL_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > MAX_MODEL_FILE_BYTES {
        return Err(too_large(&path));
    }
    Ok(bytes)
}

/// Deserializes manifest TOML into the caller's format.
pub fn decode_manifest<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    toml::from_str(text).map_err(Error::Manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_oversized_tensor_file_is_refused() {
        let path = std::env::temp_dir().join(format!(
            "instruments-oversized-{}.safetensors",
            std::process::id()
        ));
        // Sparse: takes no space on disk.
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_MODEL_FILE_BYTES + 1)
            .unwrap();
        let result = read_file(path.clone());
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(result, Err(Error::Invalid(m)) if m.contains("256 MiB")));
    }
}
