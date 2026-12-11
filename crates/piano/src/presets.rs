use crate::params::EDIT_LIMITS;
use std::env;
use std::ffi::CStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::model_file::PianoModelV8;
use crate::params::{
    NOTE_FIELDS, PARAMETERS, STRING_FIELDS, SharedParams, note_edits_from, note_records,
    string_counts, string_edits_from, string_records,
};
use crate::tuning;
use instruments_params::{ModelId, PresetMetadata, Snapshot};
pub const FACTORY_PRESETS: &[(&CStr, &str)] = &[
    (c"default", include_str!("../presets/default.inpiano")),
    (
        c"baroque-pitch",
        include_str!("../presets/baroque-pitch.inpiano"),
    ),
    (
        c"long-sustain",
        include_str!("../presets/long-sustain.inpiano"),
    ),
    (
        c"werckmeister-iii",
        include_str!("../presets/werckmeister-iii.inpiano"),
    ),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyReport {
    pub model_mismatch: Option<(ModelId, ModelId)>,
    pub kept_note_edits: usize,
    pub kept_string_edits: usize,
    pub dropped_note_edits: usize,
    pub dropped_string_edits: usize,
}

/// Everything the editor draws stays within Latin-1, which its fonts cover (Spec 003), and on
/// one line: control characters (newlines, tabs) become single spaces, characters outside
/// Latin-1 become `?`.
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
        // Windows resolves `con.inpiano` etc. to a device, not a file.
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

pub fn default_export_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{}.inpiano", preset_slug(name)))
}

pub fn normalize_preset_path(path: &Path) -> PathBuf {
    let raw = path.as_os_str().as_encoded_bytes();
    // A trailing separator names no file: `dir/` must not become `dir/.inpiano`.
    if raw.is_empty() || raw.ends_with(b"/") || raw.ends_with(b"\\") || path.file_name().is_none() {
        return path.to_path_buf();
    }
    if path.extension().is_none() {
        let mut name = path.as_os_str().to_owned();
        name.push(".inpiano");
        PathBuf::from(name)
    } else {
        path.to_owned()
    }
}

/// Resolves a path the user typed into `base_dir` (the user presets directory), so a relative
/// path never lands in the host process's working directory. A leading `~/` expands to the
/// home directory; an empty path or one ending in a separator is refused.
pub fn resolve_user_path(raw: &str, base_dir: Option<&Path>) -> Result<PathBuf, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("Enter a file path.".into());
    }
    if raw.ends_with('/') || raw.ends_with('\\') {
        return Err("A file path cannot end with a path separator.".into());
    }
    let path = if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        let home = if cfg!(windows) {
            env::var_os("USERPROFILE")
        } else {
            env::var_os("HOME")
        };
        let home = home.ok_or_else(|| "The home directory is not set.".to_string())?;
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
            .ok_or_else(|| "Enter an absolute file path (no user presets directory).".into())
    }
}

pub struct FactoryPreset {
    pub key: &'static CStr,
    pub name: String,
    pub creator: String,
    pub description: String,
    pub text: &'static str,
}

pub fn factory_presets() -> Vec<FactoryPreset> {
    FACTORY_PRESETS
        .iter()
        .map(|&(key, text)| {
            let (_, metadata) =
                Snapshot::from_preset(EDIT_LIMITS, text, NOTE_FIELDS, STRING_FIELDS)
                    .expect("compiled factory preset");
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
/// `.inpiano` files were skipped because they do not parse, and why the directory could not
/// be read at all (a missing directory is not an error).
#[derive(Default)]
pub struct UserPresetScan {
    pub entries: Vec<UserPresetEntry>,
    pub skipped: usize,
    pub error: Option<String>,
}

pub fn list_user_presets(dir: &Path) -> UserPresetScan {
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
            .is_some_and(|extension| extension.eq_ignore_ascii_case("inpiano"))
            || !path.is_file()
        {
            continue;
        }
        match read_preset_file(&path) {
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

pub fn read_text(path: &Path) -> io::Result<String> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select a regular preset file",
        ));
    }
    let mut text = String::new();
    File::open(path)?
        .take((Snapshot::MAX_PRESET_BYTES + 1) as u64)
        .read_to_string(&mut text)?;
    Ok(text)
}

pub fn read_preset_file(path: &Path) -> Result<(Snapshot, PresetMetadata), String> {
    let text = read_text(path).map_err(|e| e.to_string())?;
    let (snapshot, metadata) =
        Snapshot::from_preset(EDIT_LIMITS, &text, NOTE_FIELDS, STRING_FIELDS)
            .map_err(|e| e.to_string())?;
    if let Some(files) = &snapshot.tuning {
        crate::tuning::parse(files)?;
    }
    Ok((snapshot, metadata))
}

pub fn write_preset_file(
    path: &Path,
    snapshot: &Snapshot,
    metadata: &PresetMetadata,
) -> Result<(), String> {
    let text = snapshot
        .to_preset(
            EDIT_LIMITS,
            metadata,
            PARAMETERS,
            NOTE_FIELDS,
            STRING_FIELDS,
        )
        .map_err(|e| e.to_string())?;
    write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if path.file_name().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Target has no file name",
        ));
    }
    // A symlink (to a file or dangling), directory, FIFO or socket is never replaced.
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Target is not a regular file",
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let (tmp, mut file) = loop {
        let tmp = parent.join(format!(
            ".inpiano-tmp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if tmp == path {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = written.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        // Best effort: the cleanup must not mask the error that caused it.
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn export_snapshot(params: &SharedParams, model: &PianoModelV8) -> Snapshot {
    let manifest = model.manifest();
    let mut snapshot = params.store.snapshot(Some(ModelId {
        name: manifest.name.clone(),
        version: manifest.model_version.clone(),
    }));
    snapshot.tuning = params.scala.files();
    snapshot.notes = note_records(&params.recompute.note_edits());
    snapshot.strings = string_records(&params.recompute.string_edits());
    snapshot
}

pub fn user_preset_directory() -> Option<PathBuf> {
    Some(
        data_directory()?
            .join("Instruments")
            .join("Piano")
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

pub fn factory_text(key: &CStr) -> Option<&'static str> {
    FACTORY_PRESETS
        .iter()
        .find_map(|&(k, text)| (key == k).then_some(text))
}

pub fn factory_key(name: &str) -> Option<&'static CStr> {
    FACTORY_PRESETS
        .iter()
        .find_map(|&(key, _)| (name.as_bytes() == key.to_bytes()).then_some(key))
}

/// A factory preset by its CLAP load key, read and validated like a file import.
pub fn read_factory_preset(key: &CStr) -> Result<(Snapshot, PresetMetadata), String> {
    let text = factory_text(key).ok_or("Unknown factory preset key")?;
    Snapshot::from_preset(EDIT_LIMITS, text, NOTE_FIELDS, STRING_FIELDS).map_err(|e| e.to_string())
}
pub fn apply_snapshot(
    params: &SharedParams,
    model: &PianoModelV8,
    snapshot: &Snapshot,
) -> Result<(ApplyReport, Vec<String>), String> {
    let mut warnings = Vec::new();
    if let Some(files) = &snapshot.tuning {
        tuning::parse(files)?;
    }
    params
        .scala
        .install(&params.recompute, snapshot.tuning.clone())
        .expect("parsed above");
    params.store.apply_snapshot(snapshot);
    params.sync_recompute();
    // T-047 D6: a load replaces every note edit (none saved = none after loading)
    let (edits, dropped) = note_edits_from(&snapshot.notes);
    params.recompute.set_note_edits(&edits);
    let (strings, dropped_strings) =
        string_edits_from(&snapshot.strings, string_counts(model).as_ref());
    params.recompute.set_string_edits(&strings);
    if params.stretch_unavailable(model) {
        warnings.push(crate::params::STRETCH_WARNING.into());
    }
    let current = model.manifest();
    let mut model_mismatch = None;
    if let Some(saved) = &snapshot.model
        && (saved.name != current.name || saved.version != current.model_version)
    {
        model_mismatch = Some((
            saved.clone(),
            ModelId {
                name: current.name.clone(),
                version: current.model_version.clone(),
            },
        ));
        // Debug formatting quotes and escapes the identities, including newlines and NULs.
        warnings.push(format!(
            "Instruments Piano settings use model {:?} {:?}. The loaded model is {:?} {:?}.",
            saved.name, saved.version, current.name, current.model_version,
        ));
        let kept_strings = strings.iter().count();
        if kept_strings > 0 {
            warnings.push(format!("Instruments Piano: {kept_strings} string edits were made with model {:?} {:?}; they are kept.", saved.name,saved.version));
        }
        let kept = edits.iter().count();
        if kept > 0 {
            warnings.push(format!(
                    "Instruments Piano: {kept} note edits were made with model {:?} {:?}; they are kept.",
                    saved.name, saved.version,
                ));
        }
    }
    if dropped_strings > 0 {
        warnings.push(format!("Instruments Piano: {dropped_strings} string edits target no string on this model, no field or no number and were dropped."));
    }
    if dropped > 0 {
        warnings.push(format!(
                "Instruments Piano: {dropped} note edits name no key, no field or no number and were dropped."
            ));
    }
    Ok((
        ApplyReport {
            model_mismatch,
            kept_note_edits: edits.iter().count(),
            kept_string_edits: strings.iter().count(),
            dropped_note_edits: dropped,
            dropped_string_edits: dropped_strings,
        },
        warnings,
    ))
}
