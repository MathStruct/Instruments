//! English text for the spike's editor shell.

pub mod controls {
    instruments_gui::ui_texts! { "web_spike" ;
        PLAY, "play", "Play", "Shows the performance controls, meters and playable piano keyboard.";
        EDIT, "edit", "Edit", "Shows the inspector, tuning and quality settings.";
        DETAILS, "details", "Details", "Toggles model details and the live viewport diagnostics.";
        TRANSPOSE, "transpose", "Transpose", "Shifts incoming notes by semitones. The key that sounds lights on the keyboard.";
        OCTAVE_DOWN, "octave_down", "Oct -", "Lowers incoming notes by one octave.";
        OCTAVE_UP, "octave_up", "Oct +", "Raises incoming notes by one octave.";
        QUICK_TEXT, "quick_text", "Quick text", "A text field for trying the phone's on-screen keyboard.";
        VIEWPORT, "viewport", "Viewport", "The page's size in logical points (CSS pixels).";
        PIXELS_PER_POINT, "pixels_per_point", "DPR", "How many physical pixels one logical point covers; 2 is a sharp high-DPI phone.";
        ZOOM_FACTOR, "zoom_factor", "Zoom", "egui's own zoom factor, raised by Ctrl+scroll and pinch on some platforms.";
        WIDTH_CLASS, "width_class", "Width class", "Which layout the editor chose for this width: Narrow, Standard or Wide.";
        HELD_KEYS, "held_keys", "Held", "The keys held right now, from the editor's notes.";
    }
}

pub use controls::*;
