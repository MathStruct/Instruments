use std::env;
use std::ffi::CStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use instruments_params::{ModelId, PresetError, PresetMetadata, Snapshot};

use crate::{Instrument, InstrumentInfo};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyReport {
    pub model_mismatch: Option<(ModelId, ModelId)>,
    pub kept_note_edits: usize,
    pub kept_string_edits: usize,
    pub dropped_note_edits: usize,
    pub dropped_string_edits: usize,
}

/// Format existing preset summaries on one line. Control characters (newlines, tabs)
/// become single spaces and characters outside Latin-1 become `?`.
pub fn latin1(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for c in text.chars() {
        let mapped = if c.is_control() {
            ' '
        } else if u32::from(c) > 0xFF {
            '?'
        } else {
            c
        };
        if mapped == ' ' {
            pending_space = !out.is_empty();
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(mapped);
        }
    }
    out
}

impl ApplyReport {
    pub fn warnings(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some((saved, current)) = &self.model_mismatch {
            lines.push(latin1(&format!(
                "Saved for {} ({}), loaded on {} ({}).",
                saved.name, saved.version, current.name, current.version
            )));
        }
        for (count, kind) in [
            (self.dropped_note_edits, "note"),
            (self.dropped_string_edits, "string"),
        ] {
            if count > 0 {
                lines.push(format!("Dropped incompatible {kind} edits: {count}."));
            }
        }
        lines
    }
}

pub fn preset_slug(name: &str) -> String {
    let slug = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    if slug.is_empty() {
        "preset".into()
    } else if is_windows_reserved(&slug) {
        // Windows resolves device names even when they have an extension.
        format!("preset-{slug}")
    } else {
        slug
    }
}

/// The Windows reserved device names: `con`, `prn`, `aux`, `nul`, `com1`..`com9`, `lpt1`..`lpt9`.
fn is_windows_reserved(stem: &str) -> bool {
    let digit = |rest: &str| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() && rest != "0";
    matches!(stem, "con" | "prn" | "aux" | "nul")
        || stem.strip_prefix("com").is_some_and(digit)
        || stem.strip_prefix("lpt").is_some_and(digit)
}

pub fn default_export_path(info: &InstrumentInfo, dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{}.{}", preset_slug(name), info.preset_extension))
}

pub fn normalize_preset_path(info: &InstrumentInfo, path: &Path) -> PathBuf {
    let raw = path.as_os_str().as_encoded_bytes();
    // A trailing separator names no file, so leave it as entered.
    if raw.is_empty() || raw.ends_with(b"/") || raw.ends_with(b"\\") || path.file_name().is_none() {
        return path.to_path_buf();
    }
    if path.extension().is_none() {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(info.preset_extension);
        PathBuf::from(name)
    } else {
        path.to_owned()
    }
}

#[derive(Debug)]
pub enum PresetFileError {
    EmptyPath,
    TrailingSeparator,
    NoHomeDirectory,
    AbsolutePathRequired,
    NotRegularPreset,
    MissingTargetName,
    NotRegularTarget,
    UnknownFactoryKey,
    Io(io::Error),
    Preset(PresetError),
    Validation(String),
}

impl std::fmt::Display for PresetFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyPath => f.write_str("Enter a file path."),
            Self::TrailingSeparator => f.write_str("A file path cannot end with a path separator."),
            Self::NoHomeDirectory => f.write_str("The home directory is not set."),
            Self::AbsolutePathRequired => {
                f.write_str("Enter an absolute file path (no user presets directory).")
            }
            Self::NotRegularPreset => f.write_str("Select a regular preset file"),
            Self::MissingTargetName => f.write_str("Target has no file name"),
            Self::NotRegularTarget => f.write_str("Target is not a regular file"),
            Self::UnknownFactoryKey => f.write_str("Unknown factory preset key"),
            Self::Io(error) => error.fmt(f),
            Self::Preset(error) => error.fmt(f),
            Self::Validation(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for PresetFileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Preset(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PresetFileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<PresetFileError> for io::Error {
    fn from(error: PresetFileError) -> Self {
        match error {
            PresetFileError::Io(error) => error,
            error => Self::new(io::ErrorKind::InvalidInput, error),
        }
    }
}

/// Resolves a path the user typed into `base_dir` (the user presets directory), so a relative
/// path never lands in the host process's working directory. A leading `~/` expands to the
/// home directory; an empty path or one ending in a separator is refused.
pub fn resolve_user_path(raw: &str, base_dir: Option<&Path>) -> Result<PathBuf, PresetFileError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(PresetFileError::EmptyPath);
    }
    if raw.ends_with('/') || raw.ends_with('\\') {
        return Err(PresetFileError::TrailingSeparator);
    }
    let path = if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        let home = if cfg!(windows) {
            env::var_os("USERPROFILE")
        } else {
            env::var_os("HOME")
        };
        let home = home.ok_or(PresetFileError::NoHomeDirectory)?;
        PathBuf::from(home).join(rest)
    } else {
        PathBuf::from(raw)
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        // Never write to (or read from) the working directory: a relative path belongs to the
        // user presets directory, and without one there is nowhere for it to go.
        base_dir
            .map(|dir| dir.join(path))
            .ok_or(PresetFileError::AbsolutePathRequired)
    }
}

pub struct FactoryPreset {
    pub key: &'static CStr,
    pub name: String,
    pub creator: String,
    pub description: String,
    pub text: &'static str,
}

pub fn factory_presets<I: Instrument>() -> Vec<FactoryPreset> {
    I::INFO
        .factory_presets
        .iter()
        .map(|&(key, text)| {
            let (_, metadata) = parse::<I>(text).expect("compiled factory preset");
            FactoryPreset {
                key,
                name: metadata.name,
                creator: metadata.creator,
                description: metadata.description,
                text,
            }
        })
        .collect()
}

pub struct UserPresetEntry {
    pub path: PathBuf,
    pub file_name: String,
    pub name: String,
    pub creator: String,
    pub description: String,
}

/// The result of scanning the user presets directory: the loadable entries, how many
/// preset files were skipped because they do not parse, and why the directory could not
/// be read at all (a missing directory is not an error).
#[derive(Default)]
pub struct UserPresetScan {
    pub entries: Vec<UserPresetEntry>,
    pub skipped: usize,
    pub error: Option<String>,
}

pub fn list_user_presets<I: Instrument>(dir: &Path) -> UserPresetScan {
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return UserPresetScan::default();
        }
        Err(error) => {
            return UserPresetScan {
                error: Some(error.to_string()),
                ..Default::default()
            };
        }
    };
    let mut entries = Vec::new();
    let mut skipped = 0;
    for entry in read.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(I::INFO.preset_extension))
            || !path.is_file()
        {
            continue;
        }
        match read_preset_file::<I>(&path) {
            Ok((_, metadata)) => entries.push(UserPresetEntry {
                file_name: entry.file_name().to_string_lossy().into_owned(),
                path,
                name: metadata.name,
                creator: metadata.creator,
                description: metadata.description,
            }),
            Err(_) => skipped += 1,
        }
    }
    entries.sort_by_cached_key(|entry| (entry.file_name.to_lowercase(), entry.path.clone()));
    UserPresetScan {
        entries,
        skipped,
        error: None,
    }
}

pub fn read_text(path: &Path) -> Result<String, PresetFileError> {
    if !path.metadata()?.is_file() {
        return Err(PresetFileError::NotRegularPreset);
    }
    let mut text = String::new();
    File::open(path)?
        .take((Snapshot::MAX_PRESET_BYTES + 1) as u64)
        .read_to_string(&mut text)?;
    Ok(text)
}

pub fn read_preset_file<I: Instrument>(
    path: &Path,
) -> Result<(Snapshot, PresetMetadata), PresetFileError> {
    let text = read_text(path)?;
    let (snapshot, metadata) = parse::<I>(&text).map_err(PresetFileError::Preset)?;
    I::validate_preset(&snapshot).map_err(PresetFileError::Validation)?;
    Ok((snapshot, metadata))
}

pub fn write_preset_file<I: Instrument>(
    path: &Path,
    snapshot: &Snapshot,
    metadata: &PresetMetadata,
) -> Result<(), PresetFileError> {
    let text = snapshot
        .to_preset(
            I::INFO.preset_format(),
            I::EDIT_LIMITS,
            metadata,
            I::PARAMETERS,
            I::NOTE_FIELDS,
            I::STRING_FIELDS,
        )
        .map_err(PresetFileError::Preset)?;
    write_atomic(path, text.as_bytes(), I::INFO.preset_extension)
}

/// Atomically replace a regular file with bytes staged in the same directory.
pub fn write_atomic(path: &Path, bytes: &[u8], extension: &str) -> Result<(), PresetFileError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if path.file_name().is_none() {
        return Err(PresetFileError::MissingTargetName);
    }
    // A symlink (to a file or dangling), directory, FIFO or socket is never replaced.
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(PresetFileError::NotRegularTarget);
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let (tmp, mut file) = loop {
        let tmp = parent.join(format!(
            ".{extension}-tmp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if tmp == path {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    // Close the file before the rename (required on Windows; on wasm32 File has no Drop).
    #[cfg(not(target_arch = "wasm32"))]
    drop(file);
    #[cfg(target_arch = "wasm32")]
    let _ = file;
    let result = written.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        // Best effort: the cleanup must not mask the error that caused it.
        let _ = fs::remove_file(tmp);
    }
    result.map_err(PresetFileError::Io)
}

pub fn user_preset_directory(info: &InstrumentInfo) -> Option<PathBuf> {
    Some(
        data_directory()?
            .join("Instruments")
            .join(info.name)
            .join("Presets"),
    )
}

/// The user's data directory: `%APPDATA%`, `~/Library/Application Support` or
/// `$XDG_DATA_HOME` (the XDG default when it is unset, empty or relative).
pub fn data_directory() -> Option<PathBuf> {
    let path_var = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let data = if cfg!(target_os = "windows") {
        path_var("APPDATA")
    } else if cfg!(target_os = "macos") {
        path_var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        path_var("XDG_DATA_HOME").or_else(|| path_var("HOME").map(|home| home.join(".local/share")))
    }?;
    Some(data)
}

pub fn factory_text(info: &InstrumentInfo, key: &CStr) -> Option<&'static str> {
    info.factory_presets
        .iter()
        .find_map(|&(k, text)| (key == k).then_some(text))
}

pub fn factory_key(info: &InstrumentInfo, name: &str) -> Option<&'static CStr> {
    info.factory_presets
        .iter()
        .find_map(|&(key, _)| (name.as_bytes() == key.to_bytes()).then_some(key))
}

/// Parses a compiled-in preset by its load key.
pub fn read_factory_preset<I: Instrument>(
    key: &CStr,
) -> Result<(Snapshot, PresetMetadata), PresetFileError> {
    let text = factory_text(&I::INFO, key).ok_or(PresetFileError::UnknownFactoryKey)?;
    parse::<I>(text).map_err(PresetFileError::Preset)
}

/// Forgets the model of a factory preset where these only change settings
/// ([`Instrument::FACTORY_PRESETS_CHOOSE_MODEL`]). Every way to load a factory preset calls this.
pub fn settle_factory_model<I: Instrument>(snapshot: &mut Snapshot) {
    if !I::FACTORY_PRESETS_CHOOSE_MODEL {
        snapshot.model = None;
    }
}

pub fn parse<I: Instrument>(text: &str) -> Result<(Snapshot, PresetMetadata), PresetError> {
    Snapshot::from_preset(
        I::INFO.preset_format(),
        I::EDIT_LIMITS,
        text,
        I::NOTE_FIELDS,
        I::STRING_FIELDS,
    )
}
