//! English text for the piano editor's controls.

mod controls {
    instruments_gui::ui_texts! { "piano";
        KEYBOARD_PLAY, "keyboard_play", "Piano keyboard", "Press and glide over the keys to play notes. Press closer to the front of a key to strike it harder. Right click a key, or press Enter while the keyboard has focus, for its settings.";
        KEYBOARD_EDIT, "keyboard_edit", "Piano keyboard", "Selects the note to edit in the inspector. Right click a key, or press Enter while the keyboard has focus, for its settings.";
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
        OPEN_INSPECTOR, "open_inspector", "Open in the inspector", "Shows this note in Edit, with its per-string fields.";
        CLOSE_NOTE, "close_note", "Close", "Closes the note's settings (Esc).";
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
}

pub use controls::*;

mod strings {
    instruments_gui::ui_strings! { "piano";
        OUTPUT_GAIN, "output_gain", "Output after Gain";
        DBFS, "dbfs", "dBFS";
        INSPECTOR, "inspector", "Inspector";
        EDITS_ONE, "edits_one", "1 edit";
        EDITS_MANY, "edits_many", "{count} edits";
        NO_INSTRUMENT_EDITS, "no_instrument_edits", "No instrument value differs from its default.";
        NO_INSTRUMENT_MATCHES, "no_instrument_matches", "No matching instrument controls.";
        NEEDS_PHYSICAL, "needs_physical", "Needs a physical model";
        ZERO_MODEL_WIDTH, "zero_model_width", "The model's hammer width is zero";
        PHYSICAL_VALUES, "physical_values", "Physical values";
        RELATIVE_MODEL, "relative_model", "Relative to model value {value}";
        FREE_T60, "free_t60", "Free T60";
        DAMPED_T60, "damped_t60", "Damped T60";
        CONTACT_ESTIMATE, "contact_estimate", "T_c (mf, estimate)";
        UNISON_BEAT, "unison_beat", "Largest unison beat";
        BEAT_FIRST, "beat_first", "Beat against string 1";
        FELT_K, "felt_k", "Felt K";
        SPECTRAL_TILT, "spectral_tilt", "Excitation spectrum tilt";
        BRIGHT_PHYSICAL, "bright_physical", "Scales felt stiffness by 10^(b/4), which also changes contact time.";
        BRIGHT_MEASURED, "bright_measured", "Tilts the excitation spectrum in dB per octave of partial number.";
        CONTACT_PHYSICAL, "contact_physical", "Scales contact time by changing felt stiffness by c^(-(p+1)).";
        CONTACT_MEASURED, "contact_measured", "Multiplies the fitted contact time by the displayed factor.";
        PHYSICAL_REQUIRED, "physical_required", "String edits require a physical model; this model uses fitted modal components.";
        NOTE_HEADER, "note_header", "{note} · MIDI {midi}";
        STRING_HEADER, "string_header", "{note} · MIDI {midi} · String {string} of {total}";
        ASK_RESET_STRINGS, "ask_reset_strings", "Reset all strings?";
        ASK_RESET_NOTES, "ask_reset_notes", "Reset all notes?";
        NO_STRING_EDITS, "no_string_edits", "This string has no edits.";
        NO_NOTE_EDITS, "no_note_edits", "This note has no edits.";
        NO_FIELDS, "no_fields", "No matching fields.";
        MODEL_SCOPE, "model_scope", "Model";
        INVALID_NUMBER, "invalid_number", "Not a number: type a value from {min} to {max}; Escape restores.";
        ON_TOP_OF_TUNING, "on_top_of_tuning", "on top of the tuning";
        INHERITS_TUNING, "inherits_tuning", "inherits the tuning";
        ON_TOP_OF_GAIN, "on_top_of_gain", "on top of {name}";
        INHERITS_GAIN, "inherits_gain", "inherits {name}";
        EFFECTIVE, "effective", "effective {effective} with {name} {value}";
        INHERITS, "inherits", "inherits {value} from {name}";
        MODEL_OVERRIDE, "model_override", "on top of the fitted model";
        MODEL_BASELINE, "model_baseline", "model baseline";
        EFFECTIVE_WITH_NOTE, "effective_with_note", "effective {effective} with Note {note_name} {note_value} and {name} {value}";
        INHERITS_NOTE, "inherits_note", "inherits {value} from Note {name}";
        EFFECTIVE_TUNING_WITH_NOTE, "effective_tuning_with_note", "effective {effective} (Note {name} {value}, on top of the tuning)";
        EFFECTIVE_TUNING, "effective_tuning", "effective {effective} on top of the tuning";
        PEDAL_SUSTAIN, "pedal_sustain", "Sustain";
        PEDAL_SOSTENUTO, "pedal_sostenuto", "Sostenuto";
        PEDAL_SOFT, "pedal_soft", "Soft";
        PEDAL_UP, "pedal_up", "Up";
        PEDAL_DOWN, "pedal_down", "Down";
        PEDAL_HALF, "pedal_half", "Half {percent} %";
        HELD, "held", "Held";
        SOUNDING, "sounding", "Sounding";
        UNDAMPED, "undamped", "Undamped";
        SELECTED, "selected", "Selected";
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
