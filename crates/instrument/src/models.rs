//! Discovery is a control-thread operation. Tensor validation belongs to load.
use crate::{Instrument, presets::data_directory};
use instruments_params::ModelId;
use std::{
    collections::{HashSet, VecDeque},
    env, fs,
    path::PathBuf,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelSource {
    Embedded,
    UserDir(PathBuf),
    ExplicitPath(PathBuf),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModelCapabilities {
    pub per_note_edits: bool,
    pub per_string_edits: bool,
    pub extended_key_range: bool,
    pub real_una_corda: bool,
    pub sympathetic_resonance: bool,
    pub mechanical_noises: bool,
    pub live_latency_samples: u32,
    pub offline_latency_samples: u32,
    pub live_capable: bool,
    /// Lowest MIDI key and number of keys, where the models of one instrument differ in them.
    pub key_range: Option<(u8, u8)>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelEntry {
    pub key: String,
    pub id: ModelId,
    pub display_name: String,
    pub kind: String,
    pub kind_label: String,
    pub license: String,
    pub sources_summary: String,
    pub capabilities: ModelCapabilities,
    pub size_bytes: u64,
    pub source: ModelSource,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelScanWarning {
    pub path: PathBuf,
    pub message: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ModelSwitchStatus {
    #[default]
    Idle,
    Loading {
        target_key: String,
        target_name: String,
    },
    Failed {
        target_key: String,
        target_name: String,
        message: String,
    },
    Fallback {
        requested: ModelId,
        active_name: String,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineTelemetry {
    pub active_voices: u32,
    pub active_partials: u32,
    pub latency_samples: u32,
    pub sample_rate_hz: u32,
    pub cpu_load_percent: f32,
}
#[derive(Clone, Debug, Default)]
pub struct ModelCatalog {
    pub entries: Vec<ModelEntry>,
    pub warnings: Vec<ModelScanWarning>,
}

impl ModelCatalog {
    pub fn user_models_dir(id: &str) -> Option<PathBuf> {
        if let Some(dir) = env::var_os("INSTRUMENTS_MODELS_DIR").filter(|s| !s.is_empty()) {
            let dir = PathBuf::from(dir);
            let sub = dir.join(id);
            return Some(if sub.is_dir() { sub } else { dir });
        }
        Some(data_directory()?.join("Instruments/models").join(id))
    }
    /// Most directories one scan visits.
    pub const MAX_SCAN_DIRS: usize = 512;
    /// Most models one scan lists besides the embedded ones.
    pub const MAX_SCAN_ENTRIES: usize = 128;
    pub fn scan<I: Instrument>(extra_dirs: &[PathBuf], explicit_models: &[PathBuf]) -> Self {
        let user = Self::user_models_dir(I::INFO.id).filter(|p| p.exists());
        Self::scan_roots::<I>(extra_dirs, explicit_models, user)
    }
    /// Like `scan`, without the user's models folder.
    pub fn scan_only_dirs<I: Instrument>(dirs: &[PathBuf]) -> Self {
        Self::scan_roots::<I>(dirs, &[], None)
    }
    fn scan_roots<I: Instrument>(
        extra_dirs: &[PathBuf],
        explicit_models: &[PathBuf],
        user: Option<PathBuf>,
    ) -> Self {
        let mut catalog = Self {
            entries: I::embedded_models(),
            warnings: vec![],
        };
        let embedded = catalog.entries.len();
        // The first directory left out by the directory limit.
        let mut skipped = None;
        let mut queue = VecDeque::new();
        // Breadth-first across all roots ensures a deep alias cannot hide a shallower subtree.
        for path in explicit_models {
            queue.push_back((path.clone(), 0, true));
        }
        for path in extra_dirs {
            queue.push_back((path.clone(), 0, false));
        }
        if let Some(dir) = user {
            queue.push_back((dir, 0, false));
        }
        let mut visited = HashSet::new();
        while let Some((path, depth, explicit)) = queue.pop_front() {
            let warn = |err: std::io::Error| ModelScanWarning {
                path: path.clone(),
                message: err.to_string(),
            };
            let dir = match path.canonicalize() {
                Ok(p) => p,
                Err(e) => {
                    catalog.warnings.push(warn(e));
                    continue;
                }
            };
            if visited.contains(&dir) {
                continue;
            }
            if visited.len() == Self::MAX_SCAN_DIRS {
                skipped = Some(dir);
                break;
            }
            visited.insert(dir.clone());
            if explicit || dir.join("manifest.toml").is_file() {
                if catalog.entries.len() - embedded == Self::MAX_SCAN_ENTRIES {
                    catalog.warnings.push(ModelScanWarning {
                        path: dir,
                        message: format!(
                            "Model limit of {} reached; the scan stopped",
                            Self::MAX_SCAN_ENTRIES
                        ),
                    });
                    break;
                }
                match I::inspect_model_directory(&dir) {
                    Ok(mut entry) => {
                        entry.source = if explicit {
                            ModelSource::ExplicitPath(dir.clone())
                        } else {
                            ModelSource::UserDir(dir.clone())
                        };
                        catalog.entries.push(entry);
                    }
                    Err(message) => catalog.warnings.push(ModelScanWarning {
                        path: dir.clone(),
                        message,
                    }),
                }
            }
            if depth == 3 {
                continue;
            }
            match fs::read_dir(&dir) {
                Ok(children) => {
                    for child in children {
                        match child {
                            Ok(c)
                                if !c.file_name().to_string_lossy().starts_with('.')
                                    && c.path().is_dir() =>
                            {
                                // Bounds the queue as well as the visits.
                                if queue.len() >= Self::MAX_SCAN_DIRS {
                                    skipped = Some(c.path());
                                    break;
                                }
                                queue.push_back((c.path(), depth + 1, false))
                            }
                            Ok(_) => (),
                            Err(e) => catalog.warnings.push(warn(e)),
                        }
                    }
                }
                Err(e) => catalog.warnings.push(warn(e)),
            }
        }
        if let Some(path) = skipped {
            catalog.warnings.push(ModelScanWarning {
                path,
                message: format!(
                    "Directory limit of {} reached; not every folder was scanned",
                    Self::MAX_SCAN_DIRS
                ),
            });
        }
        // The embedded ones stay first and in the instrument's order: its default leads.
        catalog.entries[embedded..].sort_by(|a, b| {
            (&a.id.name, &a.id.version, &a.key).cmp(&(&b.id.name, &b.id.version, &b.key))
        });
        catalog.warnings.sort_by(|a, b| a.path.cmp(&b.path));
        catalog
    }
    pub fn find_by_key(&self, key: &str) -> Option<&ModelEntry> {
        self.entries.iter().find(|e| e.key == key)
    }
    pub fn find_by_id(&self, id: &ModelId) -> Option<&ModelEntry> {
        self.entries.iter().find(|e| &e.id == id)
    }
    pub fn default_entry(&self) -> Option<&ModelEntry> {
        self.entries
            .iter()
            .find(|e| e.source == ModelSource::Embedded)
    }
}
pub fn user_models_dir(id: &str) -> Option<PathBuf> {
    ModelCatalog::user_models_dir(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn override_directory() {
        if let Some(root) = env::var_os("WP107_TEST_ROOT") {
            let root = PathBuf::from(root);
            assert_eq!(user_models_dir("test"), Some(root.clone()));
            fs::create_dir(root.join("test")).unwrap();
            assert_eq!(user_models_dir("test"), Some(root.join("test")));
            return;
        }
        let root = tempfile::tempdir().unwrap();
        assert!(
            std::process::Command::new(env::current_exe().unwrap())
                .args(["--exact", "models::tests::override_directory"])
                .env("WP107_TEST_ROOT", root.path())
                .env("INSTRUMENTS_MODELS_DIR", root.path())
                .status()
                .unwrap()
                .success()
        );
    }
}
