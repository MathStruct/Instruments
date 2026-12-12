use crate::PianoEngine;
use crate::dsp::{
    EngineRateCap, MAX_STRINGS, NoteEdits, NoteField, PedalSettings, PhantomKeyCap, QualityLevel,
    QualityProfile, QualitySettings, Settings, SettingsRequests, StringEdits, StringField,
    SympatheticRate,
};
use crate::model_file::{FIRST_MIDI, KEYS, PianoModelV8};
use instruments_params::{
    Class, EditLimits, NoteRecord, ParamCell, ParamDesc, ParamStore, ParamTable, Scale,
    StringRecord,
};
use std::sync::Arc;

use crate::tuning::ScalaSlot;

/// The note and string limits of piano state and presets.
pub const EDIT_LIMITS: EditLimits = EditLimits {
    first_note: FIRST_MIDI,
    last_note: FIRST_MIDI + KEYS as u8 - 1,
    strings_per_note: MAX_STRINGS as u8,
    note_records: KEYS as u16 * 16,
    string_records: KEYS as u16 * MAX_STRINGS as u16 * 16,
};

pub const GAIN: usize = 0;
pub const SUSTAIN: usize = 1;
pub const A4: usize = 2;
pub const VELOCITY_CURVE: usize = 3;
pub const TUNING: usize = 4;
pub const STRETCH: usize = 5;
pub const TEMPERAMENT: usize = 6;
pub const ROOT: usize = 7;
pub const HARDEST_TOUCH: usize = 8;
pub const MTS: usize = 9;
pub const BRIGHTNESS: usize = 10;
pub const RELEASE: usize = 11;
pub const CONTACT: usize = 12;
pub const HALF_PEDAL_START: usize = 13;
pub const HALF_PEDAL_END: usize = 14;
pub const SOFT_DEPTH: usize = 15;
pub const SYMPATHETIC: usize = 16;
pub const RELEASE_NOISE: usize = 17;
pub const PEDAL_NOISE: usize = 18;
pub const QUALITY_LEVEL: usize = 19;
pub const PARTIAL_FMAX_HZ: usize = 20;
pub const CULL_DB: usize = 21;
pub const SEPARATE_STRING_PARTIALS: usize = 22;
pub const SECOND_POLARISATION_PARTIALS: usize = 23;
pub const SYMPATHETIC_PARTIALS: usize = 24;
pub const SYMPATHETIC_FMAX_HZ: usize = 25;
pub const SYMPATHETIC_RATE: usize = 26;
pub const PHANTOM_MAX_KEY: usize = 27;
pub const ENGINE_RATE_CAP: usize = 28;
pub const ADAPTIVE_QUALITY: usize = 29;
pub const ROOM: usize = 30;
pub const ROOM_LEVEL: usize = 31;
pub const PARAM_COUNT: usize = 32;

// IDs are stable forever. Hosts store automation and state by id.
pub const GAIN_ID: u32 = 1;
pub const SUSTAIN_ID: u32 = 2;
pub const A4_ID: u32 = 3;
pub const VELOCITY_CURVE_ID: u32 = 4;
pub const TUNING_ID: u32 = 5;
pub const STRETCH_ID: u32 = 6;
pub const TEMPERAMENT_ID: u32 = 7;
pub const ROOT_ID: u32 = 8;
pub const HARDEST_TOUCH_ID: u32 = 9;
pub const MTS_ID: u32 = 10;
pub const BRIGHTNESS_ID: u32 = 11;
pub const RELEASE_ID: u32 = 12;
pub const CONTACT_ID: u32 = 13;
pub const HALF_PEDAL_START_ID: u32 = 14;
pub const HALF_PEDAL_END_ID: u32 = 15;
pub const SOFT_DEPTH_ID: u32 = 16;
pub const SYMPATHETIC_ID: u32 = 17;
pub const RELEASE_NOISE_ID: u32 = 18;
pub const PEDAL_NOISE_ID: u32 = 19;
pub const ROOM_ID: u32 = 31;
pub const ROOM_LEVEL_ID: u32 = 32;
pub const LEGACY_STATE: &[&[u32]] = &[&[GAIN_ID], &[GAIN_ID, SUSTAIN_ID, A4_ID]];

pub const GAIN_MIN_DB: f32 = -60.0;
pub const GAIN_MAX_DB: f32 = 6.0;
pub const GAIN_DEFAULT_DB: f32 = 0.0;

pub const DESCRIPTIONS: [ParamDesc; PARAM_COUNT] = [
    ParamDesc {
        id: GAIN_ID,
        name: "Gain",
        group: "Output",
        unit: "dB",
        labels: &[],
        min: GAIN_MIN_DB,
        max: GAIN_MAX_DB,
        default: GAIN_DEFAULT_DB,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: SUSTAIN_ID,
        name: "String sustain",
        group: "Strings",
        unit: "×",
        labels: &[],
        min: Settings::SUSTAIN_MIN,
        max: Settings::SUSTAIN_MAX,
        default: Settings::SUSTAIN_DEFAULT,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    ParamDesc {
        id: A4_ID,
        name: "A4",
        group: "Tuning",
        unit: "Hz",
        labels: &[],
        min: Settings::A4_MIN,
        max: Settings::A4_MAX,
        default: Settings::A4_DEFAULT,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    ParamDesc {
        id: VELOCITY_CURVE_ID,
        name: "Velocity curve",
        group: "Hammer",
        unit: "%",
        labels: &[],
        min: -100.0,
        max: 100.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: TUNING_ID,
        name: "Tuning",
        group: "Tuning",
        unit: "",
        // T-049 D4: *Scala* appended, so saved indices keep their meaning.
        labels: &["Recorded", "Stretched from B", "Scala"],
        min: Settings::TUNING_MIN as f32,
        max: Settings::TUNING_MAX as f32,
        default: Settings::TUNING_DEFAULT as f32,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: STRETCH_ID,
        name: "Stretch",
        group: "Tuning",
        unit: "%",
        labels: &[],
        min: Settings::STRETCH_MIN,
        max: Settings::STRETCH_MAX,
        default: Settings::STRETCH_DEFAULT,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: TEMPERAMENT_ID,
        name: "Temperament",
        group: "Tuning",
        unit: "",
        labels: &[
            "Equal",
            "Pythagorean",
            "¼-comma meantone",
            "Werckmeister III",
            "Kirnberger III",
            "Vallotti",
            "Young (1799)",
        ],
        min: Settings::TEMPERAMENT_MIN as f32,
        max: Settings::TEMPERAMENT_MAX as f32,
        default: Settings::TEMPERAMENT_DEFAULT as f32,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: ROOT_ID,
        name: "Root",
        group: "Tuning",
        unit: "",
        labels: &[
            "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
        ],
        min: Settings::ROOT_MIN as f32,
        max: Settings::ROOT_MAX as f32,
        default: Settings::ROOT_DEFAULT as f32,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    // T-050 D2: the input MIDI velocity that strikes as hard as the loudest key press; the input
    // range below it is stretched to the full range (`audio::shape_velocity`). Appended so that
    // index = id − 1 stays true; the editor shows it beside the Velocity curve (same group).
    ParamDesc {
        id: HARDEST_TOUCH_ID,
        name: "Hardest touch",
        group: "Hammer",
        unit: "",
        labels: &[],
        min: 64.0,
        max: 127.0,
        default: 127.0,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 0,
        automatable: true,
    },
    // T-049 D4: follow an MTS-ESP master when one is connected; it then overrides the other
    // tuning controls. Appended (index = id − 1); the editor shows it on the Edit tab.
    ParamDesc {
        id: MTS_ID,
        name: "MTS-ESP",
        group: "Microtuning",
        unit: "",
        labels: &["Off", "On"],
        min: 0.0,
        max: 1.0,
        default: 1.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    // T-047 D3: the instrument-wide counterparts of the note fields *Brightness*, *Release*
    // and *Hammer contact*, in the group *Voicing* of the inspector's Instrument scope.
    ParamDesc {
        id: BRIGHTNESS_ID,
        name: "Brightness",
        group: "Voicing",
        unit: "dB/oct",
        labels: &[],
        min: Settings::BRIGHTNESS_MIN,
        max: Settings::BRIGHTNESS_MAX,
        default: Settings::BRIGHTNESS_DEFAULT,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    ParamDesc {
        id: RELEASE_ID,
        name: "Release",
        group: "Voicing",
        unit: "×",
        labels: &[],
        min: Settings::RELEASE_MIN,
        max: Settings::RELEASE_MAX,
        default: Settings::RELEASE_DEFAULT,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    // D3 proposed `AtStrike`; it goes through the coefficients like the note field (the
    // contact factor is read at the strike from the current set), so `Recompute`.
    ParamDesc {
        id: CONTACT_ID,
        name: "Hammer contact",
        group: "Voicing",
        unit: "×",
        labels: &[],
        min: Settings::CONTACT_MIN,
        max: Settings::CONTACT_MAX,
        default: Settings::CONTACT_DEFAULT,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: true,
    },
    // T-010 D1: the sustain pedal's half-pedal zone, in percent of its travel: below the
    // start the dampers rest on the strings, above the end they are lifted. Placeholders (no
    // shippable recording shows half-pedalling), applied by the audio thread per block.
    ParamDesc {
        id: HALF_PEDAL_START_ID,
        name: "Half-pedal start",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: PedalSettings::HALF_START_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: HALF_PEDAL_END_ID,
        name: "Half-pedal end",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: 0.0,
        max: 100.0,
        default: PedalSettings::HALF_END_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    // T-010 D4: how much quieter a strike with the soft pedal fully down is; it strikes at the
    // velocity of that level, so also with its duller timbre. A placeholder like the zone.
    ParamDesc {
        id: SOFT_DEPTH_ID,
        name: "Soft pedal depth",
        group: "Resonance & noises",
        unit: "dB",
        labels: &[],
        min: 0.0,
        max: PedalSettings::SOFT_DEPTH_MAX,
        default: PedalSettings::SOFT_DEPTH_DEFAULT,
        scale: Scale::Linear,
        class: Class::AtStrike,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: SYMPATHETIC_ID,
        name: "Sympathetic resonance",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: PianoEngine::SYMPATHETIC_MIN * 100.0,
        max: PianoEngine::SYMPATHETIC_MAX * 100.0,
        default: PianoEngine::SYMPATHETIC_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: RELEASE_NOISE_ID,
        name: "Key release noise",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: PianoEngine::RELEASE_NOISE_MIN * 100.0,
        max: PianoEngine::RELEASE_NOISE_MAX * 100.0,
        default: PianoEngine::RELEASE_NOISE_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: PEDAL_NOISE_ID,
        name: "Pedal noise",
        group: "Resonance & noises",
        unit: "%",
        labels: &[],
        min: PianoEngine::PEDAL_NOISE_MIN * 100.0,
        max: PianoEngine::PEDAL_NOISE_MAX * 100.0,
        default: PianoEngine::PEDAL_NOISE_DEFAULT * 100.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 20,
        name: "Quality",
        group: "Quality",
        unit: "",
        labels: &["Ultra", "High", "Medium", "Low", "Custom"],
        min: 0.,
        max: 4.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 21,
        name: "Partial cap",
        group: "Quality",
        unit: "Hz",
        labels: &[],
        min: 2000.,
        max: 20000.,
        default: 20000.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 22,
        name: "Cull threshold",
        group: "Quality",
        unit: "dB",
        labels: &[],
        min: -100.,
        max: -60.,
        default: -100.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: 23,
        name: "Separate strings",
        group: "Quality",
        unit: "",
        labels: &[],
        min: 0.,
        max: 64.,
        default: 64.,
        scale: Scale::Integer,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 24,
        name: "Second polarisation",
        group: "Quality",
        unit: "",
        labels: &[],
        min: 0.,
        max: 64.,
        default: 64.,
        scale: Scale::Integer,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 25,
        name: "Sympathetic partials",
        group: "Quality",
        unit: "",
        labels: &[],
        min: 0.,
        max: 16.,
        default: 16.,
        scale: Scale::Integer,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 26,
        name: "Sympathetic cap",
        group: "Quality",
        unit: "Hz",
        labels: &[],
        min: 500.,
        max: 4000.,
        default: 4000.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 27,
        name: "Sympathetic rate",
        group: "Quality",
        unit: "",
        labels: &["Full", "¼ rate"],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 28,
        name: "Phantom max key",
        group: "Quality",
        unit: "",
        labels: &["Off", "A1", "C3", "C4"],
        min: 0.,
        max: 3.,
        default: 3.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 29,
        name: "Engine rate cap",
        group: "Quality",
        unit: "",
        labels: &["Off", "96 kHz", "48 kHz"],
        min: 0.,
        max: 2.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: 30,
        name: "Adaptive quality",
        group: "Quality",
        unit: "",
        labels: &["Off", "On"],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: ROOM_ID,
        name: "Room",
        group: "Room",
        unit: "",
        labels: &["Off", "On"],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    },
    ParamDesc {
        id: ROOM_LEVEL_ID,
        name: "Room level",
        group: "Room",
        unit: "dB",
        labels: &[],
        min: -24.,
        max: 12.,
        default: 0.,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
];
const ROOM_HELP: &str = "Adds a modelled room. The piano model already carries the colour of the hall it was recorded in (Salamander); the room adds a second one.";
pub const PARAMETERS: ParamTable =
    ParamTable::new(&DESCRIPTIONS).with_help(&[(ROOM_ID, ROOM_HELP)]);

/// T-047 D1: the per-note fields, offsets on top of the fit that compose with the instrument
/// value (D2). Ids are stable forever (state `NOTE`, presets `[notes]`): id = the
/// [`NoteField`]'s index + 1. Not host parameters; the table only lends them metadata.
pub const NOTE_FIELD_DESCRIPTIONS: [ParamDesc; NoteField::COUNT] = [
    ParamDesc {
        id: 1,
        name: "Tune",
        group: "Note",
        unit: "cents",
        labels: &[],
        min: -100.0,
        max: 100.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: false,
    },
    ParamDesc {
        id: 2,
        name: "Level",
        group: "Note",
        unit: "dB",
        labels: &[],
        min: -24.0,
        max: 12.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: false,
    },
    ParamDesc {
        id: 3,
        name: "Brightness",
        group: "Note",
        unit: "dB/oct",
        labels: &[],
        min: -6.0,
        max: 6.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 4,
        name: "Sustain",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.25,
        max: 4.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 5,
        name: "Release",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.25,
        max: 4.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
    ParamDesc {
        id: 6,
        name: "Hammer contact",
        group: "Note",
        unit: "×",
        labels: &[],
        min: 0.5,
        max: 2.0,
        default: 1.0,
        scale: Scale::Log,
        class: Class::Recompute,
        decimals: 2,
        automatable: false,
    },
];
pub const NOTE_FIELDS: ParamTable = ParamTable::new(&NOTE_FIELD_DESCRIPTIONS);

/// What each note field does and when it is heard, for the inspector's rows (Spec 003: each
/// row with the model's exact meaning).
pub const NOTE_HELP: [&str; NoteField::COUNT] = [
    "Moves every partial of the note by the same interval, on top of the tuning. Heard at once.",
    "Adds to the strike's level at every velocity. Heard from the next strike.",
    "Adds this many dB per octave of partial number to the strike (the fundamental keeps its level). Heard from the next strike.",
    "Multiplies how long the partials ring while the key is held or the pedal is down. Heard at once.",
    "Multiplies how long the partials ring once the damper is down. Heard at once.",
    "Multiplies the hammer's contact time: shorter is brighter. Heard from the next strike.",
];

/// The description of a note field.
pub fn note_desc(field: NoteField) -> &'static ParamDesc {
    &NOTE_FIELDS.entries()[field as usize]
}

/// The instrument parameter a note field composes with (D2), if it has one as a parameter;
/// *Tune* and *Level* inherit from the tuning controls and *Gain* instead (D3).
pub fn instrument_index(field: NoteField) -> Option<usize> {
    match field {
        NoteField::Sustain => Some(SUSTAIN),
        NoteField::Brightness => Some(BRIGHTNESS),
        NoteField::Release => Some(RELEASE),
        NoteField::Contact => Some(CONTACT),
        NoteField::Tune | NoteField::Level => None,
    }
}

/// The records of every override, for state and presets (D5).
pub fn note_records(edits: &NoteEdits) -> Vec<NoteRecord> {
    edits
        .iter()
        .map(|(midi, field, value)| NoteRecord {
            midi,
            field: note_desc(field).id as u16,
            value,
        })
        .collect()
}

/// The edits saved records describe, values clamped to their field's range, and how many
/// records named no key, no field or no number (dropped, D5). The last record of a field wins.
pub fn note_edits_from(records: &[NoteRecord]) -> (NoteEdits, usize) {
    let mut edits = NoteEdits::default();
    let mut dropped = 0;
    for record in records {
        let field = NoteField::ALL
            .into_iter()
            .find(|&field| note_desc(field).id == u32::from(record.field));
        match field {
            Some(field)
                if record.value.is_finite()
                    && edits.set(record.midi, field, note_desc(field).clamp(record.value)) => {}
            _ => dropped += 1,
        }
    }
    (edits, dropped)
}

pub const STRING_FIELD_DESCRIPTIONS: [ParamDesc; StringField::COUNT] = [
    ParamDesc {
        id: 1,
        name: "Detune",
        group: "Tuning & unison",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Tune as usize]
    },
    ParamDesc {
        id: 2,
        name: "Sustain",
        group: "Losses & decay",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
    ParamDesc {
        id: 3,
        name: "Release",
        group: "Losses & decay",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Release as usize]
    },
    ParamDesc {
        id: 4,
        name: "Inharmonicity",
        group: "Dispersion",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
    ParamDesc {
        id: 5,
        name: "Bridge coupling",
        group: "Coupling",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
    ParamDesc {
        id: 6,
        name: "Polarisation coupling",
        group: "Coupling",
        ..NOTE_FIELD_DESCRIPTIONS[NoteField::Sustain as usize]
    },
];
pub const STRING_FIELDS: ParamTable = ParamTable::new(&STRING_FIELD_DESCRIPTIONS);
pub const STRING_HELP: [&str; StringField::COUNT] = [
    "Shifts every mode of this string by the same number of cents. Heard while the string rings.",
    "Scales the free decay time of this string while the damper is lifted.",
    "Scales the damped decay time after release, limited to the free decay time.",
    "Scales the fitted stiffness, shifting upper partials while keeping the fundamental fixed. Heard while ringing.",
    "Scales bridge coupling for both polarisations, changing energy transfer while the string rings.",
    "Scales horizontal bridge coupling relative to vertical, changing the aftersound while the string rings.",
];
pub fn string_desc(field: StringField) -> &'static ParamDesc {
    &STRING_FIELD_DESCRIPTIONS[field as usize]
}
pub fn string_counts(model: &PianoModelV8) -> Option<[u8; KEYS]> {
    model
        .physical()
        .map(|p| std::array::from_fn(|k| p.n_strings().at(&[k])))
}
pub fn string_records(edits: &StringEdits) -> Vec<StringRecord> {
    edits
        .iter()
        .map(|(midi, string, field, value)| StringRecord {
            midi,
            string,
            field: string_desc(field).id as u16,
            value,
        })
        .collect()
}

/// The edits saved records describe, values clamped to their field's range, and how many
/// records named no key, no field or no number (dropped, D5). The last record of a field wins.
pub fn string_edits_from(
    records: &[StringRecord],
    counts: Option<&[u8; KEYS]>,
) -> (StringEdits, usize) {
    let mut edits = StringEdits::default();
    let Some(counts) = counts else {
        return (edits, records.len());
    };
    let mut dropped = 0;
    for record in records {
        let field = StringField::ALL
            .into_iter()
            .find(|&field| string_desc(field).id == u32::from(record.field));
        match field {
            Some(field)
                if record.value.is_finite()
                    && (21..=108).contains(&record.midi)
                    && record.string < counts[usize::from(record.midi - 21)]
                    && edits.set(
                        record.midi,
                        record.string,
                        field,
                        string_desc(field).clamp(record.value),
                    ) => {}
            _ => dropped += 1,
        }
    }
    (edits, dropped)
}

/// Whether a tuning control has no effect at the moment (T-049 D4, D5); the editor greys it.
/// `mts_following`: *MTS-ESP* is on and a master is connected.
pub fn is_inactive(
    index: usize,
    cells: &[ParamCell],
    mts_following: bool,
    scala_has_mapping: bool,
) -> bool {
    let scala = cells[TUNING].value() as usize == Settings::TUNING_SCALA;
    match index {
        PARTIAL_FMAX_HZ..=ADAPTIVE_QUALITY if cells[QUALITY_LEVEL].value() != 4. => true,
        SYMPATHETIC_FMAX_HZ | SYMPATHETIC_RATE if cells[SYMPATHETIC_PARTIALS].value() < 0.5 => true,
        A4 => mts_following || (scala && scala_has_mapping),
        TUNING => mts_following,
        STRETCH | TEMPERAMENT | ROOT => mts_following || scala,
        _ => false,
    }
}

pub fn param_index(id: u32) -> Option<usize> {
    PARAMETERS.index(id)
}

pub struct SharedParams {
    pub store: ParamStore,
    pub recompute: Arc<SettingsRequests>,
    /// The loaded Scala tuning (T-049).
    pub scala: ScalaSlot,
}

impl Default for SharedParams {
    fn default() -> Self {
        Self {
            store: ParamStore::new(PARAMETERS),
            recompute: Arc::new(SettingsRequests::default()),
            scala: ScalaSlot::default(),
        }
    }
}

impl SharedParams {
    /// Refreshes the worker mailbox from the applied store, including on activation and
    /// after a concurrent state load and audio callback crossed while updating the mailbox.
    pub fn sync_recompute(&self) {
        let cells = self.store.cells();
        let settings = Settings {
            quality: QualitySettings {
                level: QualityLevel::from_index(cells[QUALITY_LEVEL].applied_value() as usize),
                custom: QualityProfile {
                    partial_fmax_hz: cells[PARTIAL_FMAX_HZ].applied_value(),
                    cull_db: cells[CULL_DB].applied_value(),
                    separate_string_partials: cells[SEPARATE_STRING_PARTIALS]
                        .applied_value()
                        .round() as u16,
                    second_polarisation_partials: cells[SECOND_POLARISATION_PARTIALS]
                        .applied_value()
                        .round() as u16,
                    sympathetic_partials: cells[SYMPATHETIC_PARTIALS].applied_value().round()
                        as u16,
                    sympathetic_fmax_hz: cells[SYMPATHETIC_FMAX_HZ].applied_value(),
                    sympathetic_rate: SympatheticRate::from_index(
                        cells[SYMPATHETIC_RATE].applied_value() as usize,
                    ),
                    phantom_max_key: PhantomKeyCap::from_index(
                        cells[PHANTOM_MAX_KEY].applied_value() as usize,
                    ),
                    engine_rate_cap: EngineRateCap::from_index(
                        cells[ENGINE_RATE_CAP].applied_value() as usize,
                    ),
                    adaptive_quality: cells[ADAPTIVE_QUALITY].applied_value() >= 0.5,
                },
            },
            sustain: cells[SUSTAIN].applied_value(),
            a4_hz: cells[A4].applied_value(),
            tuning: cells[TUNING].applied_value() as usize,
            stretch: cells[STRETCH].applied_value(),
            temperament: cells[TEMPERAMENT].applied_value() as usize,
            root: cells[ROOT].applied_value() as usize,
            mts: cells[MTS].applied_value() >= 0.5,
            brightness: cells[BRIGHTNESS].applied_value(),
            release: cells[RELEASE].applied_value(),
            contact: cells[CONTACT].applied_value(),
        };
        if self.recompute.settings() != settings {
            self.recompute.request(settings);
        }
    }

    pub fn update_recompute(&self, index: usize) {
        let value = self.store.cells()[index].applied_value();
        match index {
            SUSTAIN => self.recompute.set_sustain(value),
            A4 => self.recompute.set_a4_hz(value),
            TUNING => self.recompute.set_tuning(value as usize),
            STRETCH => self.recompute.set_stretch(value),
            TEMPERAMENT => self.recompute.set_temperament(value as usize),
            ROOT => self.recompute.set_root(value as usize),
            MTS => self.recompute.set_mts(value >= 0.5),
            BRIGHTNESS => self.recompute.set_brightness(value),
            RELEASE => self.recompute.set_release(value),
            CONTACT => self.recompute.set_contact(value),
            QUALITY_LEVEL => self.recompute.set_quality_level(value as usize),
            PARTIAL_FMAX_HZ => self.recompute.set_partial_fmax_hz(value),
            CULL_DB => self.recompute.set_cull_db(value),
            SEPARATE_STRING_PARTIALS => self
                .recompute
                .set_separate_string_partials(value.round() as u16),
            SECOND_POLARISATION_PARTIALS => self
                .recompute
                .set_second_polarisation_partials(value.round() as u16),
            SYMPATHETIC_PARTIALS => self
                .recompute
                .set_sympathetic_partials(value.round() as u16),
            SYMPATHETIC_FMAX_HZ => self.recompute.set_sympathetic_fmax_hz(value),
            SYMPATHETIC_RATE => self.recompute.set_sympathetic_rate(value as usize),
            PHANTOM_MAX_KEY => self.recompute.set_phantom_max_key(value as usize),
            ENGINE_RATE_CAP => self.recompute.set_engine_rate_cap(value as usize),
            ADAPTIVE_QUALITY => self.recompute.set_adaptive_quality(value >= 0.5),

            _ => {}
        }
    }
}

pub const STRETCH_WARNING: &str =
    "Instruments Piano: model has no curve.log10_B. Using 0% stretch.";

impl SharedParams {
    pub fn stretch_unavailable(&self, model: &PianoModelV8) -> bool {
        self.store.cells()[TUNING].applied_value() as usize == Settings::TUNING_STRETCHED
            && !model.curves().contains_key("log10_B")
    }

    /// The half-pedal zone and the soft pedal's depth from their parameters (T-010 D1, D4).
    pub fn apply_pedal_settings(&self, engine: &mut PianoEngine) {
        let cells = self.store.cells();
        engine.set_pedal_settings(PedalSettings {
            half_start: cells[HALF_PEDAL_START].applied_value() / 100.0,
            half_end: cells[HALF_PEDAL_END].applied_value() / 100.0,
            soft_depth_db: cells[SOFT_DEPTH].applied_value(),
        });
    }

    pub fn apply_sympathetic(&self, engine: &mut PianoEngine) {
        let value = self.store.cells()[SYMPATHETIC].applied_value();
        engine.set_sympathetic_amount(value / 100.0);
    }

    pub fn apply_noises(&self, engine: &mut PianoEngine) {
        let cells = self.store.cells();
        engine.set_release_noise_amount(cells[RELEASE_NOISE].applied_value() / 100.0);
        engine.set_pedal_noise_amount(cells[PEDAL_NOISE].applied_value() / 100.0);
    }

    pub(crate) fn room_settings(&self) -> (bool, f32) {
        let cells = self.store.cells();
        (
            cells[ROOM].applied_value() >= 0.5,
            cells[ROOM_LEVEL].applied_value(),
        )
    }

    pub fn apply_room(&self, engine: &mut PianoEngine) {
        let (enabled, db) = self.room_settings();
        engine.set_room(enabled, db);
    }

    /// Whether the active tuning leaves `key` unmapped (T-049 D4, D5): the MTS-ESP master's
    /// note filter while it is followed, else the Scala mapping's `x` keys.
    pub fn is_filtered(&self, key: u8) -> bool {
        let cells = self.store.cells();
        if cells[MTS].applied_value() >= 0.5
            && let Some(source) = self.recompute.external()
            && source.has_master()
        {
            return source.should_filter_note(key);
        }
        cells[TUNING].applied_value() as usize == Settings::TUNING_SCALA
            && self.scala.is_unmapped(key)
    }
}
