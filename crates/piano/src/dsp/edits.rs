//! Per-note edits on top of the fitted model (T-047 D1, D2): factors and offsets per key. Built and changed off the
//! audio thread; the coefficient worker applies them in [`CoeffSet`](super::coeffs::CoeffSet).

use crate::model_file::{FIRST_MIDI, KEYS};

/// One editable quantity of a note. The discriminant is the field's index in [`NoteEdits`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum NoteField {
    /// Cents; every mode of the key by one ratio, on top of the tuning.
    Tune = 0,
    /// dB, added to the key's excitation in every layer.
    Level = 1,
    /// dB per octave of partial number, added to the excitation (`b · log2 p`).
    Brightness = 2,
    /// Factor on the free decay times.
    Sustain = 3,
    /// Factor on the damped decay times (longer release above 1).
    Release = 4,
    /// Factor on the hammer contact time of every layer.
    Contact = 5,
    /// Factor on the physical hammer mass.
    HammerMass = 6,
    /// Factor on the physical felt stiffness.
    FeltStiffness = 7,
    /// Offset on the physical felt exponent.
    FeltExponent = 8,
    /// Factor on the physical strike position.
    StrikePosition = 9,
    /// Factor on the physical hammer width.
    HammerWidth = 10,
}

impl NoteField {
    pub const COUNT: usize = 11;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Tune,
        Self::Level,
        Self::Brightness,
        Self::Sustain,
        Self::Release,
        Self::Contact,
        Self::HammerMass,
        Self::FeltStiffness,
        Self::FeltExponent,
        Self::StrikePosition,
        Self::HammerWidth,
    ];

    /// The value that changes nothing.
    pub const fn neutral(self) -> f32 {
        if self.is_factor() { 1.0 } else { 0.0 }
    }

    /// Whether the field composes by multiplication (else by addition).
    pub const fn is_factor(self) -> bool {
        !matches!(
            self,
            Self::Tune | Self::Level | Self::Brightness | Self::FeltExponent
        )
    }

    /// The effective value of `note` on top of `instrument` (D2).
    pub fn compose(self, instrument: f32, note: f32) -> f32 {
        if self.is_factor() {
            instrument * note
        } else {
            instrument + note
        }
    }
}

/// The edits of all 88 keys: a value per field and whether the field is overridden. A field
/// that is not overridden holds its neutral value, so the coefficients only read `value`.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteEdits {
    values: [[f32; NoteField::COUNT]; KEYS],
    present: [u16; KEYS],
}

impl Default for NoteEdits {
    fn default() -> Self {
        Self {
            values: [NoteField::ALL.map(NoteField::neutral); KEYS],
            present: [0; KEYS],
        }
    }
}

impl NoteEdits {
    fn index(midi: u8) -> Option<usize> {
        let k = usize::from(midi.checked_sub(FIRST_MIDI)?);
        (k < KEYS).then_some(k)
    }

    /// The note's value of `field`, neutral when not overridden (or outside the keyboard).
    pub fn value(&self, midi: u8, field: NoteField) -> f32 {
        Self::index(midi).map_or(field.neutral(), |k| self.values[k][field as usize])
    }

    /// The same by key index 0..88 (A0 = 0).
    pub fn key_value(&self, k: usize, field: NoteField) -> f32 {
        self.values[k][field as usize]
    }

    /// The override, if the note has one.
    pub fn get(&self, midi: u8, field: NoteField) -> Option<f32> {
        let k = Self::index(midi)?;
        (self.present[k] & (1 << field as usize) != 0).then_some(self.values[k][field as usize])
    }

    /// Overrides `field` of `midi`. A non-finite value or a note outside the keyboard is
    /// ignored and returns `false`. An override equal to the neutral value is kept (Spec 003).
    pub fn set(&mut self, midi: u8, field: NoteField, value: f32) -> bool {
        let Some(k) = Self::index(midi).filter(|_| value.is_finite()) else {
            return false;
        };
        self.values[k][field as usize] = if field as usize >= NoteField::HammerMass as usize {
            crate::params::note_desc(field).clamp(value)
        } else {
            value
        };
        self.present[k] |= 1 << field as usize;
        true
    }

    /// Removes the override (reset).
    pub fn clear(&mut self, midi: u8, field: NoteField) {
        if let Some(k) = Self::index(midi) {
            self.values[k][field as usize] = field.neutral();
            self.present[k] &= !(1 << field as usize);
        }
    }

    /// Removes every override of one note.
    pub fn clear_note(&mut self, midi: u8) {
        for field in NoteField::ALL {
            self.clear(midi, field);
        }
    }

    /// Number of overridden fields of a note.
    pub fn count(&self, midi: u8) -> u32 {
        Self::index(midi).map_or(0, |k| self.present[k].count_ones())
    }

    pub fn is_empty(&self) -> bool {
        self.present.iter().all(|&p| p == 0)
    }

    /// Every override as `(midi, field, value)`, in note and field order.
    pub fn iter(&self) -> impl Iterator<Item = (u8, NoteField, f32)> + '_ {
        (0..KEYS).flat_map(move |k| {
            NoteField::ALL
                .into_iter()
                .filter(move |&f| self.present[k] & (1 << f as usize) != 0)
                .map(move |f| (FIRST_MIDI + k as u8, f, self.values[k][f as usize]))
        })
    }
}

/// Maximum physical strings per key supported by per-string edits (T-068).
pub const MAX_STRINGS: usize = 3;

/// One editable quantity of a single physical string (T-068 D1). The discriminant is the
/// field's index in [`StringEdits`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum StringField {
    /// Cents, added on top of the key's tuning and Note *Tune*.
    Detune = 0,
    /// Positive factor on the string's free decay times (composes with Instrument × Note).
    Sustain,
    /// Positive factor on the string's damped decay times (composes with Instrument × Note).
    Release,
    /// Positive factor on the string's stiffness constant `B` (fundamental stays fixed).
    Inharmonicity,
    /// Non-negative factor on `bridge_gamma` for both polarisations.
    BridgeCoupling,
    /// Non-negative factor on horizontal (`pol_idx == 1`) `bridge_gamma` relative to vertical.
    PolarisationCoupling,
}

impl StringField {
    pub const COUNT: usize = 6;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Detune,
        Self::Sustain,
        Self::Release,
        Self::Inharmonicity,
        Self::BridgeCoupling,
        Self::PolarisationCoupling,
    ];
    pub const fn neutral(self) -> f32 {
        if self.is_factor() { 1.0 } else { 0.0 }
    }
    pub const fn is_factor(self) -> bool {
        !matches!(self, Self::Detune)
    }
    pub fn compose(self, parent: f32, local: f32) -> f32 {
        if self.is_factor() {
            parent * local
        } else {
            parent + local
        }
    }
    pub const fn note_counterpart(self) -> Option<NoteField> {
        match self {
            Self::Detune => Some(NoteField::Tune),
            Self::Sustain => Some(NoteField::Sustain),
            Self::Release => Some(NoteField::Release),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StringEdits {
    values: [[[f32; StringField::COUNT]; MAX_STRINGS]; KEYS],
    present: [[u8; MAX_STRINGS]; KEYS],
}

impl Default for StringEdits {
    fn default() -> Self {
        Self {
            values: [[StringField::ALL.map(StringField::neutral); MAX_STRINGS]; KEYS],
            present: [[0; MAX_STRINGS]; KEYS],
        }
    }
}

impl StringEdits {
    fn index(midi: u8, string: u8) -> Option<(usize, usize)> {
        let k = NoteEdits::index(midi)?;
        let s = usize::from(string);
        (s < MAX_STRINGS).then_some((k, s))
    }
    pub fn value(&self, midi: u8, string: u8, field: StringField) -> f32 {
        self.get(midi, string, field).unwrap_or(field.neutral())
    }
    pub fn key_value(&self, k: usize, string: usize, field: StringField) -> f32 {
        self.values[k][string][field as usize]
    }
    pub fn get(&self, midi: u8, string: u8, field: StringField) -> Option<f32> {
        let (k, s) = Self::index(midi, string)?;
        (self.present[k][s] & (1 << field as usize) != 0).then_some(self.key_value(k, s, field))
    }
    pub fn set(&mut self, midi: u8, string: u8, field: StringField, value: f32) -> bool {
        let Some((k, s)) = Self::index(midi, string).filter(|_| value.is_finite()) else {
            return false;
        };
        self.values[k][s][field as usize] = value;
        self.present[k][s] |= 1 << field as usize;
        true
    }
    pub fn clear(&mut self, midi: u8, string: u8, field: StringField) {
        if let Some((k, s)) = Self::index(midi, string) {
            self.values[k][s][field as usize] = field.neutral();
            self.present[k][s] &= !(1 << field as usize);
        }
    }
    pub fn clear_string(&mut self, midi: u8, string: u8) {
        for field in StringField::ALL {
            self.clear(midi, string, field);
        }
    }
    pub fn clear_note(&mut self, midi: u8) {
        for s in 0..MAX_STRINGS as u8 {
            self.clear_string(midi, s);
        }
    }
    pub fn count(&self, midi: u8, string: u8) -> u32 {
        Self::index(midi, string).map_or(0, |(k, s)| self.present[k][s].count_ones())
    }
    pub fn count_note(&self, midi: u8) -> u32 {
        NoteEdits::index(midi).map_or(0, |k| self.present[k].iter().map(|p| p.count_ones()).sum())
    }
    pub fn is_empty(&self) -> bool {
        self.present.iter().flatten().all(|&p| p == 0)
    }
    pub fn iter(&self) -> impl Iterator<Item = (u8, u8, StringField, f32)> + '_ {
        (FIRST_MIDI..FIRST_MIDI + KEYS as u8).flat_map(move |midi| {
            (0..MAX_STRINGS as u8).flat_map(move |s| {
                StringField::ALL
                    .into_iter()
                    .filter_map(move |f| self.get(midi, s, f).map(|v| (midi, s, f, v)))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_clear_count_and_iterate() {
        let mut edits = NoteEdits::default();
        assert!(edits.is_empty());
        assert_eq!(edits.value(60, NoteField::Sustain), 1.0);
        assert!(edits.set(60, NoteField::Tune, 3.0));
        assert!(edits.set(60, NoteField::Sustain, 1.0)); // neutral, still an override
        assert!(edits.set(21, NoteField::Level, -2.0));
        assert!(!edits.set(20, NoteField::Level, 1.0));
        assert!(!edits.set(109, NoteField::Level, 1.0));
        assert!(!edits.set(60, NoteField::Level, f32::NAN));
        assert_eq!(edits.get(60, NoteField::Tune), Some(3.0));
        assert_eq!(edits.get(60, NoteField::Sustain), Some(1.0));
        assert_eq!(edits.get(60, NoteField::Level), None);
        assert_eq!(edits.count(60), 2);
        assert_eq!(
            edits.iter().collect::<Vec<_>>(),
            [
                (21, NoteField::Level, -2.0),
                (60, NoteField::Tune, 3.0),
                (60, NoteField::Sustain, 1.0)
            ]
        );
        edits.clear(60, NoteField::Tune);
        assert_eq!(edits.get(60, NoteField::Tune), None);
        assert_eq!(edits.value(60, NoteField::Tune), 0.0);
        edits.clear_note(60);
        edits.clear_note(21);
        assert!(edits.is_empty());
        assert_eq!(edits, NoteEdits::default());
    }

    #[test]
    fn composition_adds_offsets_and_multiplies_factors() {
        assert_eq!(NoteField::Tune.compose(-5.0, 3.0), -2.0);
        assert_eq!(NoteField::Brightness.compose(1.0, 0.5), 1.5);
        assert_eq!(NoteField::Sustain.compose(2.0, 0.5), 1.0);
        for field in NoteField::ALL {
            assert_eq!(field.compose(0.75, field.neutral()), 0.75);
        }
    }
}

#[cfg(test)]
mod physical_note_persistence {
    use super::*;
    use crate::params::{
        DESCRIPTIONS, EDIT_LIMITS, NOTE_FIELDS, STRING_FIELDS, note_edits_from, note_records,
    };
    use instruments_params::{NoteRecord, ParamTable, PresetMetadata, Snapshot};

    #[test]
    fn new_and_legacy_note_records_round_trip() {
        let metadata = PresetMetadata {
            name: "WP1".into(),
            creator: String::new(),
            description: String::new(),
        };
        let mut edits = NoteEdits::default();
        for fields in [
            &[(NoteField::Tune, 3.0)][..],
            &[
                (NoteField::HammerMass, 1.25),
                (NoteField::FeltStiffness, 2.0),
                (NoteField::FeltExponent, -0.5),
                (NoteField::StrikePosition, 0.75),
                (NoteField::HammerWidth, 0.0),
            ],
        ] {
            for &(field, value) in fields {
                assert!(edits.set(60, field, value));
            }
            let snapshot = Snapshot {
                notes: note_records(&edits),
                ..Snapshot::default()
            };
            let state = snapshot.to_state(EDIT_LIMITS).unwrap();
            let loaded = Snapshot::from_state(EDIT_LIMITS, &state, &[]).unwrap();
            assert_eq!(note_edits_from(&loaded.notes), (edits.clone(), 0));
            let text = snapshot
                .to_preset(
                    crate::PRESET_FORMAT,
                    EDIT_LIMITS,
                    &metadata,
                    ParamTable::new(&DESCRIPTIONS),
                    NOTE_FIELDS,
                    STRING_FIELDS,
                )
                .unwrap();
            let (loaded, _) = Snapshot::from_preset(
                crate::PRESET_FORMAT,
                EDIT_LIMITS,
                &text,
                NOTE_FIELDS,
                STRING_FIELDS,
            )
            .unwrap();
            assert_eq!(note_edits_from(&loaded.notes), (edits.clone(), 0));
            let mut records = loaded.notes;
            records.push(NoteRecord {
                midi: 60,
                field: 999,
                value: 1.0,
            });
            assert_eq!(note_edits_from(&records), (edits.clone(), 1));
        }
    }
}
