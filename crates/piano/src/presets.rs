//! CLAP discovery and loading of factory and user presets.

use std::env;
use std::ffi::{CStr, CString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::params::{
    NOTE_FIELDS, PARAMETERS, STRING_FIELDS, SharedParams, note_records, string_records,
};
use clack_extensions::preset_discovery::prelude::*;
use clack_plugin::prelude::*;
use instruments_model_format::piano::PianoModelV8;
use instruments_params::{ModelId, PresetMetadata, Snapshot};

use crate::{PLUGIN_ID, PianoMainThread};

const FACTORY_PRESETS: &[(&CStr, &str)] = &[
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
pub(crate) fn latin1(text: &str) -> String {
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

pub(crate) struct FactoryPreset {
    pub key: &'static CStr,
    pub name: String,
    pub creator: String,
    pub description: String,
    pub text: &'static str,
}

pub(crate) fn factory_presets() -> Vec<FactoryPreset> {
    FACTORY_PRESETS
        .iter()
        .map(|&(key, text)| {
            let (_, metadata) = Snapshot::from_preset(text, NOTE_FIELDS, STRING_FIELDS)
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

pub(crate) struct UserPresetEntry {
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
pub(crate) struct UserPresetScan {
    pub entries: Vec<UserPresetEntry>,
    pub skipped: usize,
    pub error: Option<String>,
}

pub(crate) fn list_user_presets(dir: &Path) -> UserPresetScan {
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

fn read_text(path: &Path) -> io::Result<String> {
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
        Snapshot::from_preset(&text, NOTE_FIELDS, STRING_FIELDS).map_err(|e| e.to_string())?;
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
        .to_preset(metadata, PARAMETERS, NOTE_FIELDS, STRING_FIELDS)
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

pub(crate) fn export_snapshot(params: &SharedParams, model: &PianoModelV8) -> Snapshot {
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

pub(crate) struct PianoPresetFactory(ProviderDescriptor);

impl PianoPresetFactory {
    pub(crate) fn new() -> Self {
        Self(
            ProviderDescriptor::new(
                "io.github.danielboigk.instruments.piano.presets",
                "Instruments Piano Presets",
            )
            .with_vendor("Instruments"),
        )
    }
}

impl PresetDiscoveryFactoryImpl for PianoPresetFactory {
    fn provider_count(&self) -> u32 {
        1
    }

    fn provider_descriptor(&self, index: u32) -> Option<&ProviderDescriptor> {
        (index == 0).then_some(&self.0)
    }

    fn create_provider<'a>(
        &'a self,
        host_info: IndexerInfo<'a>,
        provider_id: &CStr,
    ) -> Option<ProviderInstance<'a>> {
        (Some(provider_id) == self.0.id())
            .then(|| ProviderInstance::new(host_info, &self.0, PianoPresetProvider::new))
    }
}

struct PianoPresetProvider;

pub(crate) fn user_preset_directory() -> Option<PathBuf> {
    Some(
        data_directory()?
            .join("Instruments")
            .join("Piano")
            .join("Presets"),
    )
}

/// The user's data directory: `%APPDATA%`, `~/Library/Application Support` or
/// `$XDG_DATA_HOME` (the XDG default when it is unset, empty or relative).
pub(crate) fn data_directory() -> Option<PathBuf> {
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

impl PianoPresetProvider {
    fn new(mut indexer: Indexer) -> Result<Self, PluginError> {
        indexer.declare_filetype(FileType {
            name: c"Instruments Piano Preset",
            description: None,
            file_extension: Some(c"inpiano"),
        })?;
        indexer.declare_location(LocationInfo {
            name: c"Instruments Piano Factory Presets",
            flags: Flags::IS_FACTORY_CONTENT,
            location: Location::Plugin,
        })?;
        // Hosts crawl declared directories. A user may never have created this one.
        if let Some(directory) = user_preset_directory().filter(|directory| directory.is_dir()) {
            let path = CString::new(directory.as_os_str().as_encoded_bytes())?;
            indexer.declare_location(LocationInfo {
                name: c"Instruments Piano User Presets",
                flags: Flags::IS_USER_CONTENT,
                location: Location::File { path: &path },
            })?;
        }
        Ok(Self)
    }
}

impl ProviderImpl<'_> for PianoPresetProvider {
    fn get_metadata(
        &mut self,
        location: Location,
        receiver: &mut MetadataReceiver,
    ) -> Result<(), PluginError> {
        match location {
            Location::Plugin => {
                for &(key, text) in FACTORY_PRESETS {
                    let (_, metadata) = Snapshot::from_preset(
                        text,
                        crate::params::NOTE_FIELDS,
                        crate::params::STRING_FIELDS,
                    )?;
                    report_metadata(receiver, metadata, Some(key))?;
                }
            }
            Location::File { .. } => {
                let (_, metadata) = read_preset(location, None)?;
                report_metadata(receiver, metadata, None)?;
            }
        }
        Ok(())
    }
}

fn report_metadata(
    receiver: &mut MetadataReceiver,
    metadata: PresetMetadata,
    load_key: Option<&CStr>,
) -> Result<(), PluginError> {
    let id = CString::new(PLUGIN_ID).unwrap();
    let name = CString::new(metadata.name)?;
    let creator = CString::new(metadata.creator)?;
    let description = CString::new(metadata.description)?;
    receiver
        .begin_preset(Some(&name), load_key)?
        .add_plugin_id(UniversalPluginId::clap(&id))
        .add_creator(&creator)
        .set_description(&description);
    Ok(())
}

fn read_preset(
    location: Location,
    load_key: Option<&CStr>,
) -> io::Result<(Snapshot, PresetMetadata)> {
    let file_text;
    let text = match location {
        Location::Plugin => FACTORY_PRESETS
            .iter()
            .find_map(|&(key, text)| (load_key == Some(key)).then_some(text))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Unknown factory preset key")
            })?,
        Location::File { path } => {
            if load_key.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "A preset file has no load key",
                ));
            }
            #[cfg(unix)]
            let path = {
                use std::os::unix::ffi::OsStrExt;
                std::ffi::OsStr::from_bytes(path.to_bytes())
            };
            #[cfg(not(unix))]
            let path = path
                .to_str()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;

            file_text = read_text(Path::new(path))?;
            &file_text
        }
    };
    Snapshot::from_preset(
        text,
        crate::params::NOTE_FIELDS,
        crate::params::STRING_FIELDS,
    )
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// A factory preset by its CLAP load key, read and validated like a file import.
pub(crate) fn read_factory_preset(key: &CStr) -> Result<(Snapshot, PresetMetadata), String> {
    read_preset(Location::Plugin, Some(key)).map_err(|error| error.to_string())
}

/// The bytes of `path` as a `CString`, for `Location::File` (paths with inner NULs cannot be).
pub(crate) fn cstring_path(path: &Path) -> Option<CString> {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    };
    #[cfg(not(unix))]
    let bytes = path.to_str().map(str::as_bytes).map(Vec::from)?;
    CString::new(bytes).ok()
}

impl PluginPresetLoadImpl for PianoMainThread<'_> {
    fn load_from_location(
        &self,
        location: Location,
        load_key: Option<&CStr>,
    ) -> Result<(), PluginError> {
        let host_preset_load = self.host.get_extension::<HostPresetLoad>();
        match read_preset(location, load_key) {
            Ok((snapshot, _)) => {
                if let Err(error) = self.apply_snapshot(&snapshot) {
                    let error = io::Error::new(io::ErrorKind::InvalidData, error);
                    if let Some(host) = host_preset_load {
                        let message = CString::new(error.to_string().replace('\0', "\\0")).unwrap();
                        host.on_error(&self.host, location, load_key, 0, Some(&message));
                    }
                    return Err(error.into());
                }
                // This load is newer than anything the editor queued earlier: the stale GUI
                // import must not clobber it from `on_main_thread`.
                self.shared.pending_import.lock().unwrap().take();
                self.shared.import_feedback.lock().unwrap().take();
                if let Some(host) = host_preset_load {
                    host.loaded(&self.host, location, load_key);
                }
                Ok(())
            }
            Err(error) => {
                if let Some(host) = host_preset_load {
                    let message = CString::new(error.to_string().replace('\0', "\\0")).unwrap();
                    host.on_error(
                        &self.host,
                        location,
                        load_key,
                        error.raw_os_error().unwrap_or(0),
                        Some(&message),
                    );
                }
                Err(error.into())
            }
        }
    }
}

#[cfg(test)]
mod tests;
