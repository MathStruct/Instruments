//! The Presets overlay (T-030 D3, D2 = (b)): factory and user preset lists, import and export
//! by editable file paths - no OS picker, everything inline and testable headlessly.
//!
//! All file I/O, parsing and validation happens here, on the GUI thread (D4): a loaded preset
//! is queued as a `PendingImport` for `InstrumentMainThread::on_main_thread`, never applied directly,
//! and the applied report comes back through `import_feedback` (D5).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::texts;
use egui::{RichText, Ui};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{
    UiString, UiText, describe, describe_template, texts::describe_template_fields,
};
use instruments_params::{PresetError, PresetMetadata, Snapshot, TuningFiles};

use crate::{ImportFeedback, PendingImport, PresetOrigin};
use instruments_gui::{EditorHost, eyebrow, finish_gestures, palette::Palette, size::WidthClass};
use instruments_instrument::{
    Instrument,
    presets::{self, ApplyReport, PresetFileError},
};

/// The width of a file path or metadata text field: fits a 480-point window and a column of
/// the 720-point two-column layout.
const FIELD_LABEL_WIDTH: f32 = 106.0;
const FIELD_WIDTH: f32 = 220.0;

/// Button labels longer than this are cut: a preset name must not blow up the layout.
const LABEL_MAX_CHARS: usize = 64;

/// Inline errors longer than this are cut: a malformed TOML report must not blow up the layout.
const ERROR_MAX_CHARS: usize = 160;

/// The context the Presets view needs for one frame.
pub(super) struct Frame<'a, I: Instrument> {
    pub instrument: &'a I,
    /// Knows what to save while a model is loading or missing.
    pub manager: &'a instruments_instrument::ModelManager<I>,
    pub host: &'a dyn EditorHost,
    pub pending: &'a Mutex<Option<PendingImport>>,
    pub feedback: &'a Mutex<Option<ImportFeedback>>,
    pub palette: Palette,
    pub class: WidthClass,
}

/// The Presets view's state, kept between frames.
pub(super) struct PresetsPanel<I> {
    instrument: std::marker::PhantomData<I>,
    /// The user presets directory (the thread-local test override, else the user's own).
    directory: Option<PathBuf>,
    /// The built-in presets, parsed once (read-only).
    factory: Vec<presets::FactoryPreset>,
    /// The preset files in `directory`, scanned on the first `show` (T-030 review: `scan`
    /// runs on the host main thread when the editor opens and must not read directories there).
    user: presets::UserPresetScan,
    scanned: bool,
    /// The import path field.
    pub(super) import_path: String,
    export_name: String,
    export_creator: String,
    export_description: String,
    /// The export path field, derived from the name until the user edits it.
    pub(super) export_path: String,
    pub(super) export_path_edited: bool,
    /// The target an existing file asks to confirm before it is overwritten. It only ever
    /// names the target it was asked for; any other resolved target clears it.
    overwrite: Option<PathBuf>,
    /// The inline feedback: the last import's error or confirmation, plus its warnings.
    notice: Option<Notice>,
    /// The `seq` of the import feedback already shown.
    feedback_seq: Option<u64>,
}

enum Notice {
    Loading(String),
    Saved(PathBuf),
    Loaded(String, ApplyReport),
    MissingName,
    MissingImportPath(&'static str),
    LoadError(PresetFileError),
    SaveError(PresetFileError),
}

impl Notice {
    fn text(&self) -> String {
        match self {
            Self::Loading(name) => texts::LOADING.fill(&[("name", &latin1(name))]),
            Self::Saved(path) => texts::SAVED.fill(&[("path", &latin1(&path.to_string_lossy()))]),
            Self::Loaded(name, _) => texts::LOADED.fill(&[("name", &latin1(name))]),
            Self::MissingName => texts::PRESET_NAME_REQUIRED.text().into(),
            Self::MissingImportPath(extension) => {
                texts::IMPORT_PATH_REQUIRED.fill(&[("extension", extension)])
            }
            Self::LoadError(error) => {
                label_bounded(file_error(error, texts::PRESET_LOAD_ERROR), ERROR_MAX_CHARS)
            }
            Self::SaveError(error) => {
                label_bounded(file_error(error, texts::PRESET_SAVE_ERROR), ERROR_MAX_CHARS)
            }
        }
    }
}

pub(super) fn file_error(error: &PresetFileError, frame: UiString) -> String {
    use PresetFileError::*;
    let text = match error {
        EmptyPath => texts::PATH_REQUIRED,
        TrailingSeparator => texts::PATH_SEPARATOR,
        NoHomeDirectory => texts::NO_HOME,
        AbsolutePathRequired => texts::ABSOLUTE_PATH,
        NotRegularPreset => texts::SELECT_REGULAR_FILE,
        MissingTargetName => texts::TARGET_NO_NAME,
        NotRegularTarget => texts::TARGET_NOT_FILE,
        UnknownFactoryKey => texts::UNKNOWN_FACTORY,
        Preset(PresetError::TooLarge(name)) => {
            return texts::PRESET_TOO_LARGE.fill(&[
                ("name", name),
                ("size", &(Snapshot::MAX_PRESET_BYTES / 1024).to_string()),
            ]);
        }
        Preset(PresetError::TuningTooLarge) => {
            return texts::PRESET_TUNING_TOO_LARGE.fill(&[
                ("size", &(TuningFiles::MAX_FILE_BYTES / 1024).to_string()),
                ("name_size", &TuningFiles::MAX_NAME_BYTES.to_string()),
            ]);
        }
        Preset(PresetError::UnsupportedFormat(name)) => {
            return texts::UNSUPPORTED_PRESET.fill(&[("name", name)]);
        }
        Preset(PresetError::WrongFormat {
            name,
            expected,
            actual,
        }) => {
            return texts::WRONG_PRESET_FORMAT.fill(&[
                ("name", name),
                ("expected", &latin1(&format!("{expected:?}"))),
                ("actual", &latin1(&format!("{actual:?}"))),
            ]);
        }
        Io(_) | Preset(PresetError::Decode(_) | PresetError::Encode(_)) | Validation(_) => {
            return frame.fill(&[("error", &latin1(&error.to_string()))]);
        }
    };
    text.text().into()
}

fn report_warnings(report: &ApplyReport) -> impl Iterator<Item = String> {
    let mismatch = report.model_mismatch.as_ref().map(|(saved, current)| {
        texts::MODEL_MISMATCH.fill(&[
            ("saved_name", &latin1(&saved.name)),
            ("saved_version", &latin1(&saved.version)),
            ("current_name", &latin1(&current.name)),
            ("current_version", &latin1(&current.version)),
        ])
    });
    let dropped = [
        (report.dropped_note_edits, texts::DROPPED_NOTES),
        (report.dropped_string_edits, texts::DROPPED_STRINGS),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, template)| template.fill(&[("count", &count.to_string())]));
    mismatch.into_iter().chain(dropped)
}

impl<I: Instrument> PresetsPanel<I> {
    /// Prepares the panel: factory presets and the feedback already reported (so a reopened
    /// editor does not replay an old banner). The user directory is scanned lazily, on the
    /// first `show` (never the audio or blocked main thread).
    pub(super) fn scan(feedback: &Mutex<Option<ImportFeedback>>) -> Self {
        let directory = crate::testing::preset_dir_override()
            .or_else(|| presets::user_preset_directory(&I::INFO));
        Self {
            instrument: std::marker::PhantomData,
            directory,
            factory: presets::factory_presets::<I>(),
            user: presets::UserPresetScan::default(),
            scanned: false,
            import_path: String::new(),
            export_name: format!("My {}", I::INFO.name),
            export_creator: String::new(),
            export_description: String::new(),
            export_path: String::new(),
            export_path_edited: false,
            overwrite: None,
            notice: None,
            feedback_seq: feedback.lock().unwrap().as_ref().map(|f| f.seq),
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, frame: &Frame<'_, I>) {
        self.poll_feedback(frame.feedback);
        if !self.scanned {
            self.rescan();
        }
        let class = frame.class;
        // The feedback line sits above the scroll area: errors and warnings stay visible even
        // when the lists are scrolled down (480 x 360, 720 x 400).
        self.notice_line(ui, frame.palette);
        let area = egui::ScrollArea::vertical()
            .id_salt("presets")
            .show(ui, |ui| {
                if class.is_narrow() {
                    self.factory_section(ui, frame);
                    ui.add_space(8.0);
                    self.user_section(ui, frame);
                    ui.add_space(8.0);
                    self.import_section(ui, frame);
                    ui.add_space(8.0);
                    self.export_section(ui, frame);
                } else {
                    // Browse and import on the left, export on the right.
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 24.0;
                        let width = (ui.available_width() - 24.0) / 2.0;
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.x = 8.0;
                            self.factory_section(ui, frame);
                            ui.add_space(8.0);
                            self.user_section(ui, frame);
                        });
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.x = 8.0;
                            self.export_section(ui, frame);
                            ui.add_space(8.0);
                            self.import_section(ui, frame);
                        });
                    });
                }
            });
        describe_scrollbars(ui, &area);
    }

    /// The Presets view closed: a pending overwrite confirmation is void.
    pub(super) fn close(&mut self) {
        self.overwrite = None;
    }

    /// The inline feedback line: an error or confirmation, then the compatibility warnings.
    fn notice_line(&self, ui: &mut Ui, palette: Palette) {
        if let Some(notice) = &self.notice {
            ui.label(RichText::new(notice.text()).size(12.0).color(palette.ink));
            if let Notice::Loaded(_, report) = notice {
                for warning in report_warnings(report) {
                    ui.label(RichText::new(warning).size(12.0).color(palette.secondary));
                }
            }
            ui.separator();
        }
    }

    /// The built-in presets, read-only; a click queues the load.
    fn factory_section(&mut self, ui: &mut Ui, frame: &Frame<'_, I>) {
        ui.label(eyebrow(texts::FACTORY_HEADING.text(), frame.palette));
        let mut clicked = None;
        for preset in &self.factory {
            let button = ui.button(label_text(&preset.name));
            if describe_preset(
                button,
                &texts::FACTORY_PRESET,
                &preset.creator,
                &preset.description,
            )
            .clicked()
            {
                clicked = Some((preset.key, preset.text));
            }
        }
        if let Some((key, text)) = clicked {
            match presets::parse::<I>(text) {
                Ok((snapshot, metadata)) => self.queue(
                    frame,
                    snapshot,
                    metadata.name,
                    Some(PresetOrigin::Factory(key)),
                ),
                Err(error) => self.notice = Some(Notice::LoadError(PresetFileError::Preset(error))),
            }
        }
    }

    /// The preset files in the user presets directory, with a *Rescan* button, a note
    /// that names the directory when it holds none, and what could not be read or parsed.
    fn user_section(&mut self, ui: &mut Ui, frame: &Frame<'_, I>) {
        ui.horizontal(|ui| {
            ui.label(eyebrow(texts::USER_HEADING.text(), frame.palette));
            if describe(ui.button(texts::RESCAN.short()), &texts::RESCAN).clicked() {
                self.rescan();
            }
        });
        if let Some(error) = &self.user.error {
            ui.label(
                RichText::new(texts::PRESET_LIST_ERROR.fill(&[("error", &latin1(error))]))
                    .size(12.0)
                    .color(frame.palette.ink),
            );
        }
        if self.user.skipped > 0 {
            let template = if self.user.skipped == 1 {
                texts::SKIPPED_ONE
            } else {
                texts::SKIPPED_MANY
            };
            ui.label(
                RichText::new(template.fill(&[
                    ("count", &self.user.skipped.to_string()),
                    ("extension", I::INFO.preset_extension),
                ]))
                .size(12.0)
                .color(frame.palette.secondary),
            );
        }
        if self.user.entries.is_empty() && self.user.error.is_none() {
            ui.label(
                RichText::new(match &self.directory {
                    Some(directory) => texts::NO_PRESETS.fill(&[
                        ("extension", I::INFO.preset_extension),
                        ("path", &latin1(&directory.to_string_lossy())),
                    ]),
                    None => texts::NO_PRESET_DIRECTORY.text().into(),
                })
                .size(12.0)
                .color(frame.palette.secondary),
            );
            return;
        }
        let mut clicked = None;
        for entry in &self.user.entries {
            // The full path is the identity: duplicate names must not collide in egui.
            ui.push_id(&entry.path, |ui| {
                let button = ui.button(label_text(if entry.name.trim().is_empty() {
                    &entry.file_name
                } else {
                    &entry.name
                }));
                if describe_preset(
                    button,
                    &texts::USER_PRESET,
                    &entry.creator,
                    &entry.description,
                )
                .clicked()
                {
                    clicked = Some(entry.path.clone());
                }
            });
        }
        if let Some(path) = clicked {
            match presets::read_preset_file::<I>(&path) {
                Ok((snapshot, metadata)) => self.queue(
                    frame,
                    snapshot,
                    metadata.name,
                    Some(PresetOrigin::File(path)),
                ),
                Err(error) => self.notice = Some(Notice::LoadError(error)),
            }
        }
    }

    /// Import from an arbitrary preset path.
    fn import_section(&mut self, ui: &mut Ui, frame: &Frame<'_, I>) {
        ui.label(eyebrow(texts::IMPORT_HEADING.text(), frame.palette));
        ui.horizontal(|ui| {
            let path = ui.add(
                egui::TextEdit::singleline(&mut self.import_path)
                    .hint_text(texts::IMPORT_PATH.short())
                    .desired_width(FIELD_WIDTH),
            );
            describe(path, &texts::IMPORT_PATH);
            if describe(ui.button(texts::IMPORT.short()), &texts::IMPORT).clicked() {
                self.import_from_file(frame);
            }
        });
    }

    /// Metadata, export path and the *Export* button, with the overwrite confirmation.
    fn export_section(&mut self, ui: &mut Ui, frame: &Frame<'_, I>) {
        ui.label(eyebrow(texts::EXPORT_HEADING.text(), frame.palette));
        field_row(ui, &texts::EXPORT_NAME, &mut self.export_name);
        field_row(ui, &texts::EXPORT_CREATOR, &mut self.export_creator);
        field_row(ui, &texts::EXPORT_DESCRIPTION, &mut self.export_description);
        if !self.export_path_edited {
            self.export_path = self.auto_path();
        }
        let before = self.export_path.clone();
        field_row(ui, &texts::EXPORT_PATH, &mut self.export_path);
        if !self.export_path_edited && self.export_path != before {
            self.export_path_edited = true;
        }
        if self.export_path.trim().is_empty() {
            // A cleared *File* field returns to the path derived from the name.
            self.export_path_edited = false;
        }
        // A confirmation is only ever about its own target: any other resolved target (the
        // name or the file path changed) voids it.
        let resolved = self.export_target().ok();
        if let Some(target) = self
            .overwrite
            .clone()
            .filter(|asked| resolved.as_ref() == Some(asked))
        {
            let name = target
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            ui.label(texts::OVERWRITE_QUESTION.fill(&[("name", &latin1(&name))]));
            ui.horizontal(|ui| {
                if describe(ui.button(texts::OVERWRITE.short()), &texts::OVERWRITE).clicked() {
                    self.overwrite = None;
                    self.write(frame, &target);
                }
                if describe(ui.button(texts::CANCEL.short()), &texts::CANCEL).clicked() {
                    self.overwrite = None;
                }
            });
            return;
        }
        self.overwrite = None;
        if describe(ui.button(texts::EXPORT.short()), &texts::EXPORT).clicked() {
            self.start_export(frame);
        }
    }

    /// Reads and validates the import path, then queues the snapshot. A missing path without
    /// an extension is retried with the instrument’s preset suffix.
    fn import_from_file(&mut self, frame: &Frame<'_, I>) {
        self.overwrite = None;
        if self.import_path.trim().is_empty() {
            self.notice = Some(Notice::MissingImportPath(I::INFO.preset_extension));
            return;
        }
        let path = match presets::resolve_user_path(&self.import_path, self.directory.as_deref()) {
            Ok(path) => path,
            Err(error) => {
                self.notice = Some(Notice::LoadError(error));
                return;
            }
        };
        let found = presets::read_preset_file::<I>(&path)
            .map(|parsed| (parsed, path.clone()))
            .or_else(|error| {
                if path.extension().is_none() && !path.exists() {
                    let with_ext = presets::normalize_preset_path(&I::INFO, &path);
                    presets::read_preset_file::<I>(&with_ext).map(|parsed| (parsed, with_ext))
                } else {
                    Err(error)
                }
            });
        match found {
            Ok(((snapshot, metadata), loaded_path)) => self.queue(
                frame,
                snapshot,
                metadata.name,
                Some(PresetOrigin::File(loaded_path)),
            ),
            Err(error) => self.notice = Some(Notice::LoadError(error)),
        }
    }

    /// Validates the Scala tuning once more, finishes active gestures and queues the snapshot
    /// for the main thread (D4): the latest import wins, the state changes in `on_main_thread`.
    fn queue(
        &mut self,
        frame: &Frame<'_, I>,
        snapshot: Snapshot,
        label: String,
        origin: Option<PresetOrigin>,
    ) {
        self.overwrite = None;
        if let Err(error) = I::validate_preset(&snapshot) {
            self.notice = Some(Notice::LoadError(PresetFileError::Validation(error)));
            return;
        }
        finish_gestures(frame.instrument.store(), frame.host);
        *frame.pending.lock().unwrap() = Some(PendingImport {
            snapshot,
            label: label.clone(),
            origin,
        });
        frame.host.request_callback();
        self.notice = Some(Notice::Loading(label));
    }

    /// The resolved export target of the current fields: the *File* path (or the one derived
    /// from the name), with `~` expanded, relative paths inside the user presets directory,
    /// and the instrument’s preset extension added when missing.
    fn export_target(&self) -> Result<PathBuf, PresetFileError> {
        let raw = if self.export_path.trim().is_empty() {
            self.auto_path()
        } else {
            self.export_path.clone()
        };
        let path = presets::resolve_user_path(&raw, self.directory.as_deref())?;
        Ok(presets::normalize_preset_path(&I::INFO, &path))
    }

    /// The normalized export target, asking before an existing file is overwritten (D6).
    fn start_export(&mut self, frame: &Frame<'_, I>) {
        if self.export_name.trim().is_empty() {
            self.notice = Some(Notice::MissingName);
            return;
        }
        let target = match self.export_target() {
            Ok(target) => target,
            Err(error) => {
                self.notice = Some(Notice::SaveError(error));
                return;
            }
        };
        match std::fs::symlink_metadata(&target) {
            Ok(meta) if meta.file_type().is_file() => self.overwrite = Some(target),
            Ok(_) => self.notice = Some(Notice::SaveError(PresetFileError::NotRegularTarget)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.write(frame, &target);
            }
            Err(error) => self.notice = Some(Notice::SaveError(error.into())),
        }
    }

    /// Encodes the current settings and writes them atomically (D1, D6).
    fn write(&mut self, frame: &Frame<'_, I>, target: &Path) {
        let snapshot = frame.manager.snapshot();
        let metadata = PresetMetadata {
            name: self.export_name.trim().to_owned(),
            creator: self.export_creator.trim().to_owned(),
            description: self.export_description.trim().to_owned(),
        };
        match presets::write_preset_file::<I>(target, &snapshot, &metadata) {
            Ok(()) => {
                self.notice = Some(Notice::Saved(target.to_owned()));
                self.rescan();
            }
            Err(error) => self.notice = Some(Notice::SaveError(error)),
        }
    }

    /// The default export path for the current name, using the instrument’s preset extension.
    fn auto_path(&self) -> String {
        let directory = self.directory.as_deref().unwrap_or(Path::new(""));
        presets::default_export_path(&I::INFO, directory, &self.export_name)
            .display()
            .to_string()
    }

    fn rescan(&mut self) {
        self.overwrite = None;
        self.scanned = true;
        self.user = self
            .directory
            .as_deref()
            .map(presets::list_user_presets::<I>)
            .unwrap_or_default();
    }

    /// Shows the newest applied import's report: a confirmation with its compatibility
    /// warnings, or the error (D5). The panel keeps it until the next import reports.
    fn poll_feedback(&mut self, feedback: &Mutex<Option<ImportFeedback>>) {
        let feedback = feedback.lock().unwrap();
        if let Some(feedback) = feedback.as_ref()
            && self.feedback_seq != Some(feedback.seq)
        {
            self.feedback_seq = Some(feedback.seq);
            self.notice = Some(match &feedback.result {
                Ok(report) => Notice::Loaded(feedback.label.clone(), report.clone()),
                Err(error) => Notice::LoadError(PresetFileError::Validation(error.clone())),
            });
        }
    }
}

/// Preset metadata and feedback use the existing single-line Latin-1 display format.
fn latin1(text: &str) -> String {
    presets::latin1(text)
}

/// `text` cut to at most `max` characters, with `...` in place of the cut tail.
fn label_bounded(text: String, max: usize) -> String {
    if text.chars().count() > max {
        format!("{}...", text.chars().take(max - 3).collect::<String>())
    } else {
        text
    }
}

/// A button label: Latin-1 on one line, and no longer than [`LABEL_MAX_CHARS`].
fn label_text(text: &str) -> String {
    label_bounded(latin1(text), LABEL_MAX_CHARS)
}

/// A labelled single-line text field with a fixed label column so rows align cleanly.
fn field_row(ui: &mut Ui, label: &UiText, text: &mut String) {
    ui.horizontal(|ui| {
        let caption = ui.allocate_ui_with_layout(
            egui::vec2(FIELD_LABEL_WIDTH, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(FIELD_LABEL_WIDTH);
                ui.label(label.short())
            },
        );
        let field = ui
            .add(egui::TextEdit::singleline(text).desired_width(FIELD_WIDTH))
            .labelled_by(caption.inner.id);
        describe(field, label);
    });
}

fn describe_preset(
    response: egui::Response,
    text: &UiText,
    creator: &str,
    description: &str,
) -> egui::Response {
    let creator = latin1(creator.trim());
    let description = latin1(description.trim().trim_end_matches('.'));
    match (creator.is_empty(), description.is_empty()) {
        (true, true) => describe(response, text),
        (false, true) => describe_template(response, &texts::PRESET_CREATOR, &creator),
        (true, false) => describe_template(response, &texts::PRESET_DETAILS, &description),
        (false, false) => describe_template_fields(
            response,
            &texts::PRESET_FULL,
            &[("name", &creator), ("description", &description)],
        ),
    }
}
