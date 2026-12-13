//! English text for the plugin editor shell and preset overlay.

mod controls {
    instruments_gui::ui_texts! { "plugin";
        TRANSPOSE, "transpose", "Transpose", "Shifts incoming notes by semitones. The key that sounds lights on the keyboard.";
        OCTAVE_DOWN, "octave_down", "Oct -", "Lowers incoming notes by one octave.";
        OCTAVE_UP, "octave_up", "Oct +", "Raises incoming notes by one octave.";
        PLAY, "play", "Play", "Shows the performance controls, meters and playable piano keyboard.";
        EDIT, "edit", "Edit", "Shows the inspector, tuning and quality settings.";
        DETAILS, "details", "Details", "Toggles model details, language settings and font credits.";
        PRESETS, "presets", "Presets", "Toggles the preset browser and file import and export controls.";
        RESIZE, "resize", "Resize", "Drag the corner to resize the editor window.";
        FONT_LICENCE, "font_licence", "SIL OFL 1.1", "Toggles the font's licence text.";
        LANGUAGE, "language", "Language", "Chooses the editor language for all instances in this process.";
        LANGUAGE_SYSTEM, "language_system", "System", "Uses the operating system language.";
        FACTORY_PRESET, "factory_preset", "Factory preset", "Loads the selected factory preset.";
        USER_PRESET, "user_preset", "User preset", "Loads the selected user preset.";
        PRESET_CREATOR, "preset_creator", "Preset creator", "Loads the selected preset by {name}.";
        PRESET_DETAILS, "preset_details", "Preset details", "Loads the selected preset. {name}.";
        PRESET_FULL, "preset_full", "Preset details", "Loads the selected preset by {name}. {description}.";
        RESCAN, "rescan", "Rescan", "Refreshes the list of user preset files.";
        IMPORT_PATH, "import_path", "Preset path", "Enter the path to the preset file to import.";
        IMPORT, "import", "Import", "Loads the preset from the entered file path.";
        EXPORT_NAME, "export_name", "Name", "Sets the name saved in the exported preset.";
        EXPORT_CREATOR, "export_creator", "Creator", "Sets the creator saved in the exported preset.";
        EXPORT_DESCRIPTION, "export_description", "Description", "Sets the description saved in the exported preset.";
        EXPORT_PATH, "export_path", "File", "Sets the export destination. Clear the field to use a path based on the preset name.";
        OVERWRITE, "overwrite", "Overwrite", "Replaces the existing file with the exported preset.";
        CANCEL, "cancel", "Cancel", "Cancels the pending overwrite.";
        EXPORT, "export", "Export", "Writes the current settings to the selected preset file.";
    }
}

pub use controls::*;

mod strings {
    instruments_gui::ui_strings! { "plugin";
        MODEL, "model", "Model";
        LANGUAGE_SAVE_ERROR, "language_save_error", "Could not save language: {error}";
        LANGUAGE_NO_DIRECTORY, "language_no_directory", "Could not save language: no user data directory.";
        FACTORY_HEADING, "factory_heading", "Factory presets";
        USER_HEADING, "user_heading", "User presets";
        IMPORT_HEADING, "import_heading", "Import from file";
        EXPORT_HEADING, "export_heading", "Export to file";
        PRESET_LIST_ERROR, "preset_list_error", "Could not list the presets: {error}";
        SKIPPED_ONE, "skipped_one", "{count} invalid .{extension} file skipped";
        SKIPPED_MANY, "skipped_many", "{count} invalid .{extension} files skipped";
        NO_PRESETS, "no_presets", "No .{extension} presets in {path} yet";
        NO_PRESET_DIRECTORY, "no_preset_directory", "No user data directory for presets";
        OVERWRITE_QUESTION, "overwrite_question", "File {name} exists. Overwrite?";
        IMPORT_PATH_REQUIRED, "import_path_required", "Enter the path of a .{extension} file.";
        PRESET_NAME_REQUIRED, "preset_name_required", "Enter a preset name.";
        LOADING, "loading", "Loading {name}...";
        SAVED, "saved", "Saved to {path}";
        LOADED, "loaded", "Loaded {name}.";
        PRESET_LOAD_ERROR, "preset_load_error", "Could not load preset: {error}";
        PRESET_SAVE_ERROR, "preset_save_error", "Could not save preset: {error}";
        MODEL_MISMATCH, "model_mismatch", "Saved for {saved_name} ({saved_version}), loaded on {current_name} ({current_version}).";
        DROPPED_NOTES, "dropped_notes", "Dropped incompatible note edits: {count}.";
        DROPPED_STRINGS, "dropped_strings", "Dropped incompatible string edits: {count}.";
        PATH_REQUIRED, "path_required", "Enter a file path.";
        PATH_SEPARATOR, "path_separator", "A file path cannot end with a path separator.";
        NO_HOME, "no_home", "The home directory is not set.";
        ABSOLUTE_PATH, "absolute_path", "Enter an absolute file path (no user presets directory).";
        SELECT_REGULAR_FILE, "select_regular_file", "Select a regular preset file.";
        TARGET_NO_NAME, "target_no_name", "Target has no file name.";
        TARGET_NOT_FILE, "target_not_file", "Target is not a regular file.";
        UNKNOWN_FACTORY, "unknown_factory", "Unknown factory preset key.";
        PRESET_TOO_LARGE, "preset_too_large", "Instruments {name} preset exceeds {size} KiB.";
        PRESET_TUNING_TOO_LARGE, "preset_tuning_too_large", "Scala file in the preset exceeds {size} KiB or its name exceeds {name_size} bytes.";
        UNSUPPORTED_PRESET, "unsupported_preset", "Unsupported Instruments {name} preset format or version";
        WRONG_PRESET_FORMAT, "wrong_preset_format", "Unsupported Instruments {name} preset format {actual}; expected {expected}.";
    }
}

pub use strings::*;

pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    controls::text_pairs().chain(strings::text_pairs())
}
