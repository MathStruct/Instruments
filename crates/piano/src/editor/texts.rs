//! English text for the piano editor's controls.

instruments_gui::ui_texts! { "piano";
    KEYBOARD_PLAY, "keyboard_play", "Piano keyboard", "Press and glide over the keys to play notes. Press closer to the front of a key to strike it harder.";
    KEYBOARD_EDIT, "keyboard_edit", "Piano keyboard", "Selects the note to edit in the inspector.";
    AUDITION, "audition", "Audition", "Plays the selected note while pressed.";
    NOTE_PICKER, "note_picker", "Note", "Enter a note name such as C4, F#2 or Bb5, or a MIDI number from 21 to 108. Press Enter to select it in Edit or play it in Play.";
    INVALID_NOTE, "invalid_note", "Not a key:", "Enter a piano note from A0 through C8 or a MIDI number from 21 to 108.";
    ZOOM_ALL, "zoom_all", "88", "Shows the whole 88-key piano keyboard.";
    ZOOM_FOUR, "zoom_four", "4 oct", "Zooms the keyboard to four octaves at a time.";
    ZOOM_TWO, "zoom_two", "2 oct", "Zooms the keyboard to two octaves at a time.";
    INSTRUMENT, "instrument", "Instrument", "Shows the settings that apply to the instrument.";
    NOTE, "note", "Note", "Shows the selected note's edits and inherited settings.";
    STRING, "string", "String", "Shows individual string settings for the selected note when the model exposes them.";
    MODIFIED, "modified", "Modified", "Shows only edited values and limits the note list in Note and String to edited notes plus the current selection.";
    SEARCH, "search", "Search...", "Filters the inspector fields by label or group.";
    CLEAR_SEARCH, "clear_search", "×", "Clears the inspector search.";
    STRING_PICK, "string_pick", "Select string", "Selects string {name} of the current note.";
    RESET_STRING, "reset_string", "Reset string", "Removes every edit of the selected string.";
    RESET_NOTE_STRINGS, "reset_note_strings", "Reset all on key", "Removes every string edit on the selected note.";
    RESET_ALL_STRINGS, "reset_all_strings", "Reset all strings", "Asks for confirmation before removing the string edits of every note.";
    RESET_NOTE, "reset_note", "Reset note", "Removes every note edit of the selected note.";
    RESET_ALL_NOTES, "reset_all_notes", "Reset all notes", "Asks for confirmation before removing the note edits of every note.";
    CONFIRM_NOTES, "confirm_notes", "Yes", "Removes all note edits.";
    CONFIRM_STRINGS, "confirm_strings", "Yes", "Removes all string edits.";
    CANCEL_RESET, "cancel_reset", "No", "Keeps the edits and closes the confirmation.";
    PREVIOUS_NOTE, "previous_note", "«", "Selects the previous note in the inspector list.";
    NEXT_NOTE, "next_note", "»", "Selects the next note in the inspector list.";
    NOTE_ROW, "note_row", "Select note", "Selects {name} in the inspector.";
    RESET_FIELD, "reset_field", "Reset", "Removes this edit so the field inherits its value again.";
    SCALA_SCALE, "scala_scale", "Scala scale", "Selects a Scala scale and applies it to the piano.";
    SCALE_FILE, "scale_file", "Scale file", "Loads the Scala scale from {name}.";
    NO_SCALE, "no_scale", "None", "Removes the loaded Scala scale.";
    SCALA_MAPPING, "scala_mapping", "Scala mapping", "Chooses how the Scala scale maps to MIDI notes.";
    MAPPING_FILE, "mapping_file", "Mapping file", "Uses the keyboard mapping from {name}.";
    DEFAULT_MAPPING, "default_mapping", "Default", "Uses Scala's default mapping with the instrument's A4 reference.";
    RESCAN, "rescan", "Rescan", "Refreshes the list of Scala scale and keyboard mapping files in {name}.";
    RESCAN_NO_DIRECTORY, "rescan_no_directory", "Rescan", "The user data directory for Scala files is unavailable.";
}
