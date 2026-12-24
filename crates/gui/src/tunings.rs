//! The Scala file choosers and the MTS-ESP status line under an instrument's tuning controls
//! (T-049 D4, D6).

use std::path::PathBuf;

use egui::{RichText, Ui};
use instruments_instrument::tunings::{self, ReadError, ScalaView};
use instruments_params::TuningFiles;

use crate::palette::Palette;
use crate::texts::show_combo;
use crate::{EditorHost, UiText, describe, describe_template};

mod controls {
    crate::ui_texts! { "gui";
        SCALA_SCALE, "scala_scale", "Scala scale", "Selects a Scala scale and applies it to the instrument.";
        SCALE_FILE, "scale_file", "Scale file", "Loads the Scala scale from {name}.";
        NO_SCALE, "no_scale", "None", "Removes the loaded Scala scale.";
        SCALA_MAPPING, "scala_mapping", "Scala mapping", "Chooses how the Scala scale maps to MIDI notes.";
        MAPPING_FILE, "mapping_file", "Mapping file", "Uses the keyboard mapping from {name}.";
        DEFAULT_MAPPING, "default_mapping", "Default", "Uses Scala's default mapping with the instrument's A4 reference.";
        RESCAN, "rescan", "Rescan", "Refreshes the list of Scala scale and keyboard mapping files in {name}.";
        RESCAN_NO_DIRECTORY, "rescan_no_directory", "Rescan", "The user data directory for Scala files is unavailable.";
    }
}
pub use controls::*;

mod strings {
    crate::ui_strings! { "gui";
        SCALA_DIRECTORY, "scala_directory", "Scala files go in {path}";
        SCALA_NO_DIRECTORY, "scala_no_directory", "No user data directory for Scala files";
        SCALA_READ_ERROR, "scala_read_error", "Could not read {name}: {error}";
        SCALA_TOO_LARGE, "scala_too_large", "{name}: larger than {size} KiB";
        SCALA_LOAD_ERROR, "scala_load_error", "Could not load Scala tuning: {error}";
        MTS_NO_MASTER, "mts_no_master", "MTS-ESP: no master";
        MTS_FOLLOWING, "mts_following", "MTS-ESP: following the master";
        MTS_NAMED, "mts_named", "MTS-ESP: following the master — {name}";
        MTS_IGNORED, "mts_ignored", "MTS-ESP: master connected, not followed";
    }
}
pub use strings::*;

pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    controls::text_pairs().chain(strings::text_pairs())
}

/// Whether an MTS-ESP master is connected, and its scale.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MtsStatus {
    pub has_master: bool,
    pub scale_name: Option<String>,
}

/// The outside tunings of an instrument, local or mirrored on a remote.
pub trait TuningBackend: Send + Sync {
    fn mts_status(&self) -> MtsStatus;
    fn scala_view(&self) -> ScalaView;
    fn has_scala_mapping(&self) -> bool {
        self.scala_view()
            .files
            .as_ref()
            .is_some_and(|f| !f.kbm.is_empty())
    }
    /// Installs `files`, or unloads with `None`. On an error nothing changes.
    fn install_scala(&self, files: Option<TuningFiles>) -> Result<(), String>;
    /// Whether the files are read where the editor runs; without, only the names are shown.
    fn supports_local_scala_files(&self) -> bool {
        true
    }
}

/// Room for *Rescan* beside the mappings, in every language.
const RESCAN_WIDTH: f32 = 96.0;

/// The listing of the user tunings directory and the last error, kept between frames.
#[derive(Default)]
pub struct TuningsPanel {
    directory: Option<PathBuf>,
    scl: Vec<String>,
    kbm: Vec<String>,
    error: Option<TuningError>,
}

enum TuningError {
    NoDirectory,
    Read(String, ReadError),
    Parse(String),
}

impl TuningError {
    fn text(&self) -> String {
        match self {
            Self::NoDirectory => SCALA_NO_DIRECTORY.text().into(),
            Self::Read(name, ReadError::Io(error)) => {
                SCALA_READ_ERROR.fill(&[("name", name), ("error", &error.to_string())])
            }
            Self::Read(name, ReadError::TooLarge) => SCALA_TOO_LARGE.fill(&[
                ("name", name),
                ("size", &(TuningFiles::MAX_FILE_BYTES / 1024).to_string()),
            ]),
            Self::Parse(error) => SCALA_LOAD_ERROR.fill(&[("error", error)]),
        }
    }
}

impl TuningsPanel {
    /// Lists the user tunings directory (on the GUI thread, never the audio thread).
    pub fn scan(directory: Option<PathBuf>) -> Self {
        let (scl, kbm) = directory.as_deref().map(tunings::list).unwrap_or_default();
        Self {
            directory,
            scl,
            kbm,
            error: None,
        }
    }

    /// Shows the choosers and installs what is chosen. Returns true when a scale was loaded, so
    /// that an instrument with a tuning parameter can select it.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        backend: &dyn TuningBackend,
        follows_mts: bool,
        host: &dyn EditorHost,
        palette: Palette,
    ) -> bool {
        let view = backend.scala_view();
        let note = |text: String| RichText::new(text).size(12.).color(palette.secondary);
        let scl_name = view.files.as_ref().map(|f| f.scl_name.as_str());
        if !backend.supports_local_scala_files() {
            if let Some(name) = scl_name {
                ui.label(name);
            }
            ui.label(note(mts_status(backend.mts_status(), follows_mts)));
            if !view.description.is_empty() {
                ui.label(note(view.description));
            }
            return false;
        }
        let kbm_name = view
            .files
            .as_ref()
            .filter(|f| !f.kbm.is_empty())
            .map(|f| f.kbm_name.as_str());
        let mut chosen_scl = None;
        let mut chosen_kbm = None;
        row(ui, &SCALA_SCALE, |ui| {
            let combo = egui::ComboBox::from_id_salt("scala-scale")
                .width(165.0)
                .selected_text(scl_name.unwrap_or_else(|| NO_SCALE.short()));
            let combo = show_combo(ui, combo, |ui| {
                if describe(
                    ui.selectable_label(scl_name.is_none(), NO_SCALE.short()),
                    &NO_SCALE,
                )
                .clicked()
                {
                    chosen_scl = Some(None);
                }
                for name in &self.scl {
                    let option = ui.selectable_label(Some(name.as_str()) == scl_name, name);
                    if describe_template(option, &SCALE_FILE, name).clicked() {
                        chosen_scl = Some(Some(name.clone()));
                    }
                }
            });
            describe(combo.response, &SCALA_SCALE);
        });
        row(ui, &SCALA_MAPPING, |ui| {
            let combo = egui::ComboBox::from_id_salt("scala-mapping")
                .width((ui.available_width() - RESCAN_WIDTH).clamp(90.0, 165.0))
                .truncate()
                .selected_text(kbm_name.unwrap_or_else(|| DEFAULT_MAPPING.short()));
            let combo = show_combo(ui, combo, |ui| {
                if describe(
                    ui.selectable_label(kbm_name.is_none(), DEFAULT_MAPPING.short()),
                    &DEFAULT_MAPPING,
                )
                .clicked()
                {
                    chosen_kbm = Some(None);
                }
                for name in &self.kbm {
                    let option = ui.selectable_label(Some(name.as_str()) == kbm_name, name);
                    if describe_template(option, &MAPPING_FILE, name).clicked() {
                        chosen_kbm = Some(Some(name.clone()));
                    }
                }
            });
            describe(combo.response, &SCALA_MAPPING);
            let rescan = ui.button(RESCAN.short());
            let rescan = match &self.directory {
                Some(directory) => describe_template(rescan, &RESCAN, &directory.to_string_lossy()),
                None => describe(rescan, &RESCAN_NO_DIRECTORY),
            };
            if rescan.clicked() {
                *self = Self::scan(self.directory.take());
            }
        });

        let files = match (chosen_scl, chosen_kbm) {
            (Some(None), _) => Some(None),
            (Some(Some(name)), _) => self.read(&name).map(|scl| {
                Some(TuningFiles {
                    scl_name: name,
                    scl,
                    ..keep_mapping(&view)
                })
            }),
            (None, Some(name)) => view.files.clone().and_then(|files| {
                let Some(name) = name else {
                    return Some(Some(TuningFiles {
                        kbm_name: String::new(),
                        kbm: String::new(),
                        ..files
                    }));
                };
                self.read(&name).map(|kbm| {
                    Some(TuningFiles {
                        kbm_name: name,
                        kbm,
                        ..files
                    })
                })
            }),
            (None, None) => None,
        };
        let mut loaded = false;
        if let Some(files) = files {
            let loading = files.is_some();
            match backend.install_scala(files) {
                Ok(()) => {
                    self.error = None;
                    loaded = loading;
                    host.mark_dirty();
                }
                Err(error) => self.error = Some(TuningError::Parse(error)),
            }
        }

        ui.label(note(mts_status(backend.mts_status(), follows_mts)));
        if let Some(error) = &self.error {
            ui.label(RichText::new(error.text()).size(12.0).color(palette.ink));
        } else if !view.description.is_empty() {
            ui.label(note(view.description.clone()));
        } else if self.scl.is_empty() && view.files.is_none() {
            ui.label(note(match &self.directory {
                Some(directory) => SCALA_DIRECTORY.fill(&[("path", &directory.to_string_lossy())]),
                None => SCALA_NO_DIRECTORY.text().into(),
            }));
        }
        loaded
    }

    fn read(&mut self, name: &str) -> Option<String> {
        let result = self
            .directory
            .as_deref()
            .ok_or(TuningError::NoDirectory)
            .and_then(|directory| {
                tunings::read(directory, name)
                    .map_err(|error| TuningError::Read(name.to_owned(), error))
            });
        result.map_err(|error| self.error = Some(error)).ok()
    }
}

/// The loaded mapping, kept when another scale is chosen.
fn keep_mapping(view: &ScalaView) -> TuningFiles {
    view.files
        .as_ref()
        .map(|files| TuningFiles {
            kbm_name: files.kbm_name.clone(),
            kbm: files.kbm.clone(),
            ..TuningFiles::default()
        })
        .unwrap_or_default()
}

fn row(ui: &mut Ui, text: &UiText, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(106.0, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(106.0);
                describe(ui.label(text.short()), text)
            },
        );
        add(ui);
    });
}

/// "MTS-ESP: …" for the editor (T-049 D4).
fn mts_status(status: MtsStatus, followed: bool) -> String {
    if !status.has_master {
        return MTS_NO_MASTER.text().into();
    }
    let name = status.scale_name.filter(|name| !name.is_empty());
    match (followed, name) {
        (true, Some(name)) => MTS_NAMED.fill(&[("name", &name)]),
        (true, None) => MTS_FOLLOWING.text().into(),
        (false, _) => MTS_IGNORED.text().into(),
    }
}
