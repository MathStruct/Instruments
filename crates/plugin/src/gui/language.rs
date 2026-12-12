use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use instruments_gui::{
    describe,
    i18n::{self, Language},
    texts::show_combo,
};
use instruments_instrument::presets::{PresetFileError, data_directory, write_atomic};

use crate::texts;

pub(super) struct Settings {
    path: Option<PathBuf>,
    environment: Option<String>,
    system: Language,
    saved: Option<Language>,
}

#[derive(Debug)]
pub(super) enum SaveError {
    NoDirectory,
    File(PresetFileError),
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        Self::File(error.into())
    }
}

impl Settings {
    fn load(directory: Option<&Path>, environment: Option<String>, locale: &str) -> Self {
        let path = directory.map(|directory| directory.join("Instruments/settings.toml"));
        let saved = if environment.is_none() {
            path.as_deref()
                .and_then(|path| read_settings(path).ok())
                .and_then(|table| Language::from_tag(table.get("language")?.as_str()?))
        } else {
            None
        };
        Self {
            path,
            environment,
            system: Language::from_locale(locale),
            saved,
        }
    }

    fn choice(&self) -> Option<Language> {
        match self.environment.as_deref() {
            Some(tag) => Language::from_tag(tag),
            None => self.saved,
        }
    }

    fn effective(&self) -> Language {
        self.choice().unwrap_or(self.system)
    }

    fn save(&mut self, choice: Option<Language>) -> Result<(), SaveError> {
        let path = self.path.as_deref().ok_or(SaveError::NoDirectory)?;
        let mut table = read_settings(path)?;
        if let Some(language) = choice {
            table.insert("language".to_owned(), language.tag().into());
        } else {
            table.remove("language");
        }
        let text = toml::to_string(&table).map_err(io::Error::other)?;
        write_atomic(path, text.as_bytes(), "settings").map_err(SaveError::File)?;
        self.saved = choice;
        Ok(())
    }
}

fn read_settings(path: &Path) -> io::Result<toml::Table> {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(error) => Err(error),
    }
}

pub(super) fn process_settings() -> Arc<Mutex<Settings>> {
    static SETTINGS: LazyLock<Arc<Mutex<Settings>>> = LazyLock::new(|| {
        let settings = Settings::load(
            data_directory().as_deref(),
            env::var_os("INSTRUMENTS_LANGUAGE").map(|tag| tag.to_string_lossy().into_owned()),
            &sys_locale::get_locale().unwrap_or_default(),
        );
        i18n::set_language(settings.effective());
        Arc::new(Mutex::new(settings))
    });
    Arc::clone(&SETTINGS)
}

pub(super) fn chooser(
    ui: &mut egui::Ui,
    settings: Option<&Mutex<Settings>>,
    error: &mut Option<SaveError>,
) {
    let (choice, overridden) = settings.map_or((None, false), |settings| {
        let settings = settings.lock().unwrap();
        (settings.choice(), settings.environment.is_some())
    });
    let mut next = choice;
    ui.horizontal(|ui| {
        let label = describe(ui.label(texts::LANGUAGE.short()), &texts::LANGUAGE);
        ui.add_enabled_ui(!overridden, |ui| {
            let combo = egui::ComboBox::from_id_salt("editor-language").selected_text(
                choice.map_or_else(|| texts::LANGUAGE_SYSTEM.short(), Language::native_name),
            );
            let shown = show_combo(ui, combo, |ui| {
                describe(
                    ui.selectable_value(&mut next, None, texts::LANGUAGE_SYSTEM.short()),
                    &texts::LANGUAGE_SYSTEM,
                );
                for language in Language::ALL {
                    describe(
                        ui.selectable_value(&mut next, Some(language), language.native_name()),
                        &texts::LANGUAGE,
                    );
                }
            });
            describe(shown.response.labelled_by(label.id), &texts::LANGUAGE);
        });
    });
    if next != choice
        && let Some(settings) = settings
    {
        let mut settings = settings.lock().unwrap();
        *error = settings.save(next).err();
        if error.is_none() {
            i18n::set_language(settings.effective());
            ui.ctx().request_repaint();
        }
    }
    if let Some(error) = error {
        ui.label(match error {
            SaveError::NoDirectory => texts::LANGUAGE_NO_DIRECTORY.text().into(),
            SaveError::File(error) => super::presets::file_error(error, texts::LANGUAGE_SAVE_ERROR),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_file_and_system_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let load = |environment: Option<&str>, locale| {
            Settings::load(Some(dir.path()), environment.map(str::to_owned), locale)
        };
        let mut settings = load(None, "de-AT");
        assert_eq!(settings.effective(), Language::German);
        settings.save(Some(Language::SimplifiedChinese)).unwrap();
        assert_eq!(load(None, "de-AT").effective(), Language::SimplifiedChinese);
        assert_eq!(load(Some("en"), "de-AT").effective(), Language::English);
        assert_eq!(load(Some("unknown"), "de-AT").effective(), Language::German);
        let path = settings.path.unwrap();
        for bad in ["language = 'unknown'", "language = 3", "language = ["] {
            fs::write(&path, bad).unwrap();
            assert_eq!(load(None, "zh-TW").effective(), Language::SimplifiedChinese);
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(load(None, "fr").effective(), Language::English);
    }

    #[test]
    fn settings_round_trip_and_system_removes_only_the_language_key() {
        let dir = tempfile::tempdir().unwrap();
        let load = || Settings::load(Some(dir.path()), None, "zh-TW");
        let mut settings = load();
        settings.save(Some(Language::German)).unwrap();
        assert_eq!(load().saved, Some(Language::German));
        let path = settings.path.as_deref().unwrap();
        fs::write(path, "language = 'de'\nother = 'kept'\n").unwrap();
        settings.save(None).unwrap();
        assert_eq!(load().effective(), Language::SimplifiedChinese);
        let table = read_settings(settings.path.as_deref().unwrap()).unwrap();
        assert!(!table.contains_key("language"));
        assert_eq!(table["other"].as_str(), Some("kept"));
    }
}
