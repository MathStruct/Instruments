//! English text for the remote editor shell.

pub mod controls {
    instruments_gui::ui_texts! { "remote" ;
        PLAY, "play", "Play", "Shows the performance controls, meters and playable piano keyboard.";
        EDIT, "edit", "Edit", "Shows the inspector, tuning and quality settings.";
        SETUP, "setup", "Setup", "Shows the app's audio output and MIDI inputs, to change them while it plays.";
        DETAILS, "details", "Details", "Toggles model details and connection settings.";
        TRANSPOSE, "transpose", "Transpose", "Shifts incoming notes by semitones. The key that sounds lights on the keyboard.";
        OCTAVE_DOWN, "octave_down", "−12", "Lowers incoming notes by one octave.";
        OCTAVE_UP, "octave_up", "+12", "Raises incoming notes by one octave.";
    }
}

pub use controls::*;
