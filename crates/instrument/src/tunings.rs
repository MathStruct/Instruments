//! The user's Scala tuning files (T-049 D6), shared by every instrument that reads them, and what
//! an editor shows about the loaded one. Never on the audio thread.

use std::path::{Path, PathBuf};

use instruments_params::TuningFiles;

/// What the editor shows about the loaded scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScalaView {
    pub files: Option<TuningFiles>,
    pub description: String,
    pub has_mapping: bool,
}

/// The user tunings directory shared by all instruments (T-049 D6).
pub fn directory() -> Option<PathBuf> {
    Some(
        crate::presets::data_directory()?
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

/// Reads one tuning file of `directory`, refusing anything over the Scala size limit.
pub fn read(directory: &Path, name: &str) -> Result<String, ReadError> {
    use std::io::Read as _;
    use std::io::{Error, ErrorKind};
    let path = directory.join(name);
    // A bare name of a regular file, as `list` gives it: opening a pipe would wait for ever.
    if Path::new(name).file_name() != Some(name.as_ref()) || !path.is_file() {
        return Err(ReadError::Io(ErrorKind::NotFound.into()));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take(TuningFiles::MAX_FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(ReadError::Io)?;
    if bytes.len() > TuningFiles::MAX_FILE_BYTES {
        return Err(ReadError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|e| ReadError::Io(Error::new(ErrorKind::InvalidData, e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EQUAL: &str =
        "12-TET\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n";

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
        // A character across the limit is still a file that is too large.
        let wide = "!".repeat(TuningFiles::MAX_FILE_BYTES) + "ä";
        std::fs::write(dir.join("wide.scl"), wide).unwrap();
        assert!(matches!(read(&dir, "wide.scl"), Err(ReadError::TooLarge)));
        std::fs::remove_file(dir.join("wide.scl")).unwrap();
        // Only names of files in the folder.
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let absolute = dir.join("b.scl");
        for name in ["../b.scl", absolute.to_str().unwrap(), "..", ""] {
            assert!(read(&sub, name).is_err(), "{name}");
        }
        assert!(read(&dir, "sub").is_err());
        assert!(read(&dir, "missing.scl").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(list(&dir), (vec![], vec![]));
    }
}
