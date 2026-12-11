//! The Scala file choosers and the MTS-ESP status line under the Tuning controls (T-049 D4, D6).

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use clack_plugin::prelude::HostSharedHandle;
use egui::{RichText, Ui};
use instruments_params::TuningFiles;
use instruments_piano::dsp::Settings;

use super::palette::Palette;
use super::request_flush;
use instruments_piano::params::{SharedParams, TUNING};
use instruments_piano::tuning::{self, ScalaView};

const NONE: &str = "None";
const DEFAULT_MAPPING: &str = "Default";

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
        host: &Mutex<Option<HostSharedHandle<'static>>>,
        state_dirty: &AtomicBool,
        palette: Palette,
    ) {
        let view = params.scala.view();
        let scl_name = view.files.as_ref().map_or(NONE, |f| f.scl_name.as_str());
        let kbm_name = view
            .files
            .as_ref()
            .filter(|f| !f.kbm.is_empty())
            .map_or(DEFAULT_MAPPING, |f| f.kbm_name.as_str());
        let mut chosen_scl = None;
        let mut chosen_kbm = None;
        row(ui, "Scala scale", |ui| {
            egui::ComboBox::from_id_salt("scala-scale")
                .width(165.0)
                .selected_text(scl_name)
                .show_ui(ui, |ui| {
                    for name in std::iter::once(NONE).chain(self.scl.iter().map(String::as_str)) {
                        if ui.selectable_label(name == scl_name, name).clicked() {
                            chosen_scl = Some(name.to_owned());
                        }
                    }
                });
        });
        row(ui, "Scala mapping", |ui| {
            egui::ComboBox::from_id_salt("scala-mapping")
                .width(165.0)
                .selected_text(kbm_name)
                .show_ui(ui, |ui| {
                    for name in
                        std::iter::once(DEFAULT_MAPPING).chain(self.kbm.iter().map(String::as_str))
                    {
                        if ui.selectable_label(name == kbm_name, name).clicked() {
                            chosen_kbm = Some(name.to_owned());
                        }
                    }
                });
            let rescan = ui.button("Rescan");
            let rescan = match &self.directory {
                Some(directory) => rescan.on_hover_text(format!(
                    "Lists the .scl and .kbm files in {}",
                    directory.display()
                )),
                None => rescan.on_hover_text("No user data directory"),
            };
            if rescan.clicked() {
                *self = Self::scan(self.directory.take());
            }
        });

        let files = match (chosen_scl, chosen_kbm) {
            (Some(name), _) if name == NONE => Some(None),
            (Some(name), _) => self.read(&name).map(|scl| {
                Some(TuningFiles {
                    scl_name: name,
                    scl,
                    ..keep_mapping(&view)
                })
            }),
            (None, Some(name)) => view.files.clone().and_then(|files| {
                if name == DEFAULT_MAPPING {
                    return Some(Some(TuningFiles {
                        kbm_name: String::new(),
                        kbm: String::new(),
                        ..files
                    }));
                }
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
                        request_flush(host);
                    }
                    state_dirty.store(true, Ordering::Release);
                    if let Some(host) = host.lock().unwrap().as_ref() {
                        host.request_callback();
                    }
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

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(106.0, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(106.0);
                ui.label(label)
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
