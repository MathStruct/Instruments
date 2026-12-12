//! English text for the plugin editor shell and preset overlay.

instruments_gui::ui_texts! { "plugin";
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
