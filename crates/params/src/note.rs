//! MIDI note names (ASCII, like the rest of the parameter text) and per-note edit records.

use std::ops::RangeInclusive;

const NAMES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

/// The ASCII name of MIDI note `note`, e.g. `C#4` for 61.
pub fn note_name(note: u8) -> String {
    format!(
        "{}{}",
        NAMES[usize::from(note % 12)],
        i32::from(note / 12) - 1
    )
}

/// Parses a note name (`C4`, `c#4`, `Db4`) or MIDI number in the supplied range.
pub fn parse_note(text: &str, notes: RangeInclusive<u8>) -> Option<u8> {
    let text = text.trim();
    let note = if let Ok(number) = text.parse::<i32>() {
        number
    } else {
        let mut chars = text.chars();
        let class = match chars.next()?.to_ascii_uppercase() {
            'C' => 0,
            'D' => 2,
            'E' => 4,
            'F' => 5,
            'G' => 7,
            'A' => 9,
            'B' => 11,
            _ => return None,
        };
        let rest = chars.as_str();
        let (shift, octave) = match rest.as_bytes().first()? {
            b'#' => (1, &rest[1..]),
            b'b' => (-1, &rest[1..]),
            _ => (0, rest),
        };
        if octave.is_empty() || !octave.chars().all(|c| c.is_ascii_digit() || c == '-') {
            return None;
        }
        octave
            .parse::<i32>()
            .ok()?
            .checked_add(1)?
            .checked_mul(12)?
            .checked_add(class + shift)?
    };
    (i32::from(*notes.start())..=i32::from(*notes.end()))
        .contains(&note)
        .then_some(note as u8)
}

/// The instrument's note and string ranges and edit record limits.
#[derive(Clone, Copy, Debug, Default)]
pub struct EditLimits {
    /// Lowest editable MIDI note, inclusive.
    pub first_note: u8,
    /// Highest editable MIDI note, inclusive.
    pub last_note: u8,
    /// Most editable strings on one note.
    pub strings_per_note: u8,
    /// Most per-note records in a state or preset.
    pub note_records: u16,
    /// Most per-string records in a state or preset.
    pub string_records: u16,
}

impl EditLimits {
    /// The inclusive range of editable MIDI notes.
    pub fn notes(self) -> RangeInclusive<u8> {
        self.first_note..=self.last_note
    }
}

/// One per-note edit (T-047 D5): a field of a note's edits and its value. The plugin checks
/// note, field and value when it applies a snapshot; this crate only carries them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteRecord {
    pub midi: u8,
    pub field: u16,
    pub value: f32,
}

impl NoteRecord {
    /// A field id that names no field: an unknown key in a preset's `[notes]`.
    pub const UNKNOWN_FIELD: u16 = u16::MAX;
    /// A MIDI number that is no key: an unknown note key in a preset's `[notes]`.
    pub const UNKNOWN_NOTE: u8 = 0;
}

/// The preset key of a field: its name in lower case, spaces as underscores (`hammer_contact`).
pub fn field_key(name: &str) -> String {
    name.to_ascii_lowercase().replace(' ', "_")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringRecord {
    pub midi: u8,
    pub string: u8,
    pub field: u16,
    pub value: f32,
}
impl StringRecord {
    pub const UNKNOWN_FIELD: u16 = u16::MAX;
    pub const UNKNOWN_NOTE: u8 = 0;
    pub const UNKNOWN_STRING: u8 = u8::MAX;
}
