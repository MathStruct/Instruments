use std::fmt;
use std::path::PathBuf;

/// Why a model directory was refused.
#[derive(Debug)]
pub enum Error {
    /// A file could not be read.
    Io {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// A safetensors file is malformed (header, offsets, sizes).
    SafeTensors {
        /// `model.safetensors` or `golden.safetensors`.
        file: &'static str,
        /// The cause.
        source: safetensors::SafeTensorError,
    },
    /// `manifest.toml` is not valid TOML or does not match the format's fields
    /// (missing, unknown or mistyped field).
    Manifest(toml::de::Error),
    /// The files parse but violate the format (version, tensor list, dtypes, shapes, values).
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Error::SafeTensors { file, source } => write!(f, "{file}: {source}"),
            Error::Manifest(e) => write!(f, "manifest.toml: {e}"),
            Error::Invalid(msg) => write!(f, "invalid model: {msg}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io { source, .. } => Some(source),
            Error::SafeTensors { source, .. } => Some(source),
            Error::Manifest(e) => Some(e),
            Error::Invalid(_) => None,
        }
    }
}

/// `Err(Error::Invalid(format!(...)))`.
#[macro_export]
macro_rules! invalid {
    ($($arg:tt)*) => {
        Err($crate::Error::Invalid(format!($($arg)*)))
    };
}
