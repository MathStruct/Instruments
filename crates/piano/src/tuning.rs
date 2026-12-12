//! Tunings from outside the model (T-049): the loaded Scala scale and the MTS-ESP client, and
//! which notes they leave unplayed.
//!
//! The Scala text is parsed on the main or GUI thread; the coefficient worker gets per-key
//! targets through [`SettingsRequests::set_scala`], and the audio thread reads only the
//! unmapped-key flags here (atomics) and asks the MTS-ESP source about note filtering.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::dsp::{KeyTargets, SettingsRequests};
use instruments_params::TuningFiles;
use instruments_tuning::scala::NOTES;
use instruments_tuning::{KeyboardMap, NoteTuning, Scale, note_tunings};

/// A Scala tuning ready for the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedScala {
    pub description: String,
    pub targets: KeyTargets,
    pub unmapped: [bool; NOTES],
    pub has_mapping: bool,
}

/// Parses a scale and its optional mapping (T-049 D5). Without a mapping the targets are for
/// A4 = 440 Hz and follow the *A4* parameter.
pub fn parse(files: &TuningFiles) -> Result<ParsedScala, String> {
    let scale = Scale::parse(&files.scl).map_err(|e| format!("{}: {e}", files.scl_name))?;
    let has_mapping = !files.kbm.is_empty();
    let map = if has_mapping {
        KeyboardMap::parse(&files.kbm).map_err(|e| format!("{}: {e}", files.kbm_name))?
    } else {
        KeyboardMap::linear(440.0)
    };
    let notes = note_tunings(&scale, &map).map_err(|e| e.to_string())?;
    Ok(ParsedScala {
        description: scale.description,
        targets: KeyTargets::from_scala(&notes, !has_mapping),
        unmapped: notes.map(|note| note == NoteTuning::Unmapped),
        has_mapping,
    })
}

/// What the editor shows about the loaded scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScalaView {
    pub files: Option<TuningFiles>,
    pub description: String,
    pub has_mapping: bool,
}

/// The loaded Scala tuning of one plugin instance.
#[derive(Debug)]
pub struct ScalaSlot {
    loaded: Mutex<ScalaView>,
    unmapped: [AtomicBool; NOTES],
}

impl Default for ScalaSlot {
    fn default() -> Self {
        Self {
            loaded: Mutex::default(),
            unmapped: std::array::from_fn(|_| AtomicBool::new(false)),
        }
    }
}

impl ScalaSlot {
    /// Installs `files` (`None` unloads) and sends the targets to the worker. On an error
    /// nothing changes. Off the audio thread.
    pub fn install(
        &self,
        requests: &SettingsRequests,
        files: Option<TuningFiles>,
    ) -> Result<(), String> {
        let parsed = files.as_ref().map(parse).transpose()?;
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        let unmapped = parsed.as_ref().map_or([false; NOTES], |p| p.unmapped);
        for (flag, value) in self.unmapped.iter().zip(unmapped) {
            flag.store(value, Ordering::Relaxed);
        }
        requests.set_scala(parsed.as_ref().map(|p| p.targets));
        *loaded = ScalaView {
            description: parsed
                .as_ref()
                .map(|p| p.description.clone())
                .unwrap_or_default(),
            has_mapping: parsed.as_ref().is_some_and(|p| p.has_mapping),
            files,
        };
        Ok(())
    }

    pub fn view(&self) -> ScalaView {
        self.loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether the loaded scale has a keyboard mapping (without copying its text).
    pub fn has_mapping(&self) -> bool {
        self.loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .has_mapping
    }

    pub fn files(&self) -> Option<TuningFiles> {
        self.view().files
    }

    /// Whether the scale's mapping leaves `note` unmapped. Real-time safe.
    pub fn is_unmapped(&self, note: u8) -> bool {
        self.unmapped[usize::from(note & 127)].load(Ordering::Relaxed)
    }
}

/// The user tunings directory shared by all instruments (T-049 D6).
pub fn tunings_directory() -> Option<PathBuf> {
    Some(
        instruments_instrument::presets::data_directory()?
            .join("Instruments")
            .join("Tunings"),
    )
}

/// The `.scl` and `.kbm` file names in `directory`, sorted; empty if it does not exist.
pub fn list(directory: &Path) -> (Vec<String>, Vec<String>) {
    let (mut scl, mut kbm) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let path = entry.path();
        let (Some(name), Some(extension)) = (
            path.file_name().and_then(|n| n.to_str()),
            path.extension().and_then(|e| e.to_str()),
        ) else {
            continue;
        };
        if !path.is_file() {
            continue;
        }
        match extension.to_ascii_lowercase().as_str() {
            "scl" => scl.push(name.to_owned()),
            "kbm" => kbm.push(name.to_owned()),
            _ => {}
        }
    }
    scl.sort_by_key(|name| name.to_lowercase());
    kbm.sort_by_key(|name| name.to_lowercase());
    (scl, kbm)
}

#[derive(Debug)]
pub enum ReadError {
    Io(std::io::Error),
    TooLarge,
}

/// Reads one tuning file, refusing anything over the Scala size limit.
pub fn read(directory: &Path, name: &str) -> Result<String, ReadError> {
    use std::io::Read as _;
    let mut text = String::new();
    std::fs::File::open(directory.join(name))
        .and_then(|file| {
            file.take(TuningFiles::MAX_FILE_BYTES as u64 + 1)
                .read_to_string(&mut text)
        })
        .map_err(ReadError::Io)?;
    if text.len() > TuningFiles::MAX_FILE_BYTES {
        return Err(ReadError::TooLarge);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EQUAL: &str =
        "12-TET\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n";

    fn files(kbm: &str) -> TuningFiles {
        TuningFiles {
            scl_name: "12tet.scl".into(),
            scl: EQUAL.into(),
            kbm_name: if kbm.is_empty() { "" } else { "map.kbm" }.into(),
            kbm: kbm.into(),
        }
    }

    #[test]
    fn install_sends_targets_and_unmapped_keys_and_errors_change_nothing() {
        let requests = SettingsRequests::default();
        let slot = ScalaSlot::default();
        // White keys only: black keys unmapped.
        let white = "12\n0\n127\n60\n69\n440\n7\n0\nx\n1\nx\n2\n3\nx\n4\nx\n5\nx\n6\n";
        slot.install(&requests, Some(files(white))).unwrap();
        assert!(slot.is_unmapped(61) && !slot.is_unmapped(60));
        let view = slot.view();
        assert_eq!(view.description, "12-TET");
        assert!(view.has_mapping);

        let broken = TuningFiles {
            scl: "x\n3\n100.\n".into(),
            ..files("")
        };
        let error = slot.install(&requests, Some(broken)).unwrap_err();
        assert!(error.starts_with("12tet.scl: "), "{error}");
        assert_eq!(slot.view(), view);
        assert!(slot.is_unmapped(61));

        slot.install(&requests, Some(files(""))).unwrap();
        assert!(!slot.is_unmapped(61));
        assert!(!slot.view().has_mapping);
        let parsed = parse(&files("")).unwrap();
        assert!(parsed.targets.follows_a4);
        assert!((parsed.targets.hz[48] - 440.0).abs() < 1e-9);

        slot.install(&requests, None).unwrap();
        assert_eq!(slot.files(), None);
    }

    #[test]
    fn lists_scala_files_sorted_and_reads_within_the_limit() {
        let dir = std::env::temp_dir().join(format!("instruments-tunings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["b.scl", "A.SCL", "m.kbm", "notes.txt"] {
            std::fs::write(dir.join(name), EQUAL).unwrap();
        }
        std::fs::write(
            dir.join("big.scl"),
            "!".repeat(TuningFiles::MAX_FILE_BYTES + 1),
        )
        .unwrap();
        let (scl, kbm) = list(&dir);
        assert_eq!(scl, ["A.SCL", "b.scl", "big.scl"]);
        assert_eq!(kbm, ["m.kbm"]);
        assert_eq!(read(&dir, "b.scl").unwrap(), EQUAL);
        assert!(read(&dir, "big.scl").is_err());
        assert!(read(&dir, "missing.scl").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(list(&dir), (vec![], vec![]));
    }
}
