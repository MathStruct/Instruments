//! The Scala file choosers and the MTS-ESP status line under the Tuning controls (T-049 D4, D6).

use std::path::PathBuf;

use crate::dsp::Settings;
use egui::{RichText, Ui};
use instruments_params::TuningFiles;

use super::texts;
use crate::params::{SharedParams, TUNING};
use crate::tuning::{self, ScalaView};
use instruments_gui::palette::Palette;
use instruments_gui::texts::show_combo;
use instruments_gui::{EditorHost, UiText, describe, describe_template};

/// The listing of the user tunings directory and the last error, kept between frames.
#[derive(Default)]
pub(super) struct TuningsPanel {
    directory: Option<PathBuf>,
    scl: Vec<String>,
    kbm: Vec<String>,
    error: Option<String>,
}

impl TuningsPanel {
    /// Lists the user tunings directory (on the GUI thread, never the audio thread).
    pub(super) fn scan(directory: Option<PathBuf>) -> Self {
        let (scl, kbm) = directory.as_deref().map(tuning::list).unwrap_or_default();
        Self {
            directory,
            scl,
            kbm,
            error: None,
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        params: &SharedParams,
        host: &dyn EditorHost,
        palette: Palette,
    ) {
        let view = params.scala.view();
        let scl_name = view.files.as_ref().map(|f| f.scl_name.as_str());
        let kbm_name = view
            .files
            .as_ref()
            .filter(|f| !f.kbm.is_empty())
            .map(|f| f.kbm_name.as_str());
        let mut chosen_scl = None;
        let mut chosen_kbm = None;
        row(ui, &texts::SCALA_SCALE, |ui| {
            let combo = egui::ComboBox::from_id_salt("scala-scale")
                .width(165.0)
                .selected_text(scl_name.unwrap_or_else(|| texts::NO_SCALE.short()));
            let combo = show_combo(ui, combo, |ui| {
                if describe(
                    ui.selectable_label(scl_name.is_none(), texts::NO_SCALE.short()),
                    &texts::NO_SCALE,
                )
                .clicked()
                {
                    chosen_scl = Some(None);
                }
                for name in &self.scl {
                    let option = ui.selectable_label(Some(name.as_str()) == scl_name, name);
                    if describe_template(option, &texts::SCALE_FILE, name).clicked() {
                        chosen_scl = Some(Some(name.clone()));
                    }
                }
            });
            describe(combo.response, &texts::SCALA_SCALE);
        });
        row(ui, &texts::SCALA_MAPPING, |ui| {
            let combo = egui::ComboBox::from_id_salt("scala-mapping")
                .width(165.0)
                .selected_text(kbm_name.unwrap_or_else(|| texts::DEFAULT_MAPPING.short()));
            let combo = show_combo(ui, combo, |ui| {
                if describe(
                    ui.selectable_label(kbm_name.is_none(), texts::DEFAULT_MAPPING.short()),
                    &texts::DEFAULT_MAPPING,
                )
                .clicked()
                {
                    chosen_kbm = Some(None);
                }
                for name in &self.kbm {
                    let option = ui.selectable_label(Some(name.as_str()) == kbm_name, name);
                    if describe_template(option, &texts::MAPPING_FILE, name).clicked() {
                        chosen_kbm = Some(Some(name.clone()));
                    }
                }
            });
            describe(combo.response, &texts::SCALA_MAPPING);
            let rescan = ui.button(texts::RESCAN.short());
            let rescan = match &self.directory {
                Some(directory) => {
                    describe_template(rescan, &texts::RESCAN, &directory.to_string_lossy())
                }
                None => describe(rescan, &texts::RESCAN_NO_DIRECTORY),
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
        if let Some(files) = files {
            let loading = files.is_some();
            match params.scala.install(&params.recompute, files) {
                Ok(()) => {
                    self.error = None;
                    if loading {
                        // Choosing a scale plays it.
                        params.store.cells()[TUNING].set_from_gui(Settings::TUNING_SCALA as f32);
                        host.request_flush();
                    }
                    host.mark_dirty();
                }
                Err(error) => self.error = Some(error),
            }
        }

        let note = |text: String| RichText::new(text).size(12.0).color(palette.secondary);
        ui.label(note(mts_status(params)));
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).size(12.0).color(palette.ink));
        } else if !view.description.is_empty() {
            ui.label(note(view.description.clone()));
        } else if self.scl.is_empty() && view.files.is_none() {
            ui.label(note(match &self.directory {
                Some(directory) => format!("Scala files go in {}", directory.display()),
                None => "No user data directory for Scala files".into(),
            }));
        }
    }

    fn read(&mut self, name: &str) -> Option<String> {
        let result = self
            .directory
            .as_deref()
            .ok_or_else(|| "No user data directory".to_owned())
            .and_then(|directory| tuning::read(directory, name));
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
pub(super) fn mts_status(params: &SharedParams) -> String {
    let Some(source) = params.recompute.external().filter(|s| s.has_master()) else {
        return "MTS-ESP: no master".into();
    };
    let name = source.scale_name().filter(|name| !name.is_empty());
    let followed = params.recompute.settings().mts;
    match (followed, name) {
        (true, Some(name)) => format!("MTS-ESP: following the master — {name}"),
        (true, None) => "MTS-ESP: following the master".into(),
        (false, _) => "MTS-ESP: master connected, not followed".into(),
    }
}
