//! Spec-driven tests of the per-string records (T-068) in state v4 (`STRG` v1) and in preset
//! TOML (`[strings]`), written from the specification and the agreed public API only, before
//! the implementation exists: this file has not been compiled or executed.
//!
//! The plugin's `NOTE_FIELDS` and `STRING_FIELDS` tables name the fields; here two small
//! stand-ins with the same ids and field keys (Tune 1; Detune 1, Sustain 2, Release 3,
//! Inharmonicity 4, Bridge coupling 5, Polarisation coupling 6) keep the format under test.

use instruments_params::{
    Class, EditLimits, NoteRecord, ParamDesc, ParamTable, PresetMetadata, Scale, Snapshot,
    StringRecord, TuningFiles,
};

const EDIT_LIMITS: EditLimits = EditLimits {
    first_note: 21,
    last_note: 108,
    strings_per_note: 3,
    note_records: 88 * 16,
    string_records: 88 * 3 * 16,
};

const GAIN: ParamDesc = ParamDesc {
    id: 1,
    name: "Gain",
    key: "gain",
    short: "Gain",
    description: "Test setting for gain.",
    group: "",
    unit: "dB",
    labels: &[],
    min: -60.0,
    max: 6.0,
    default: 0.0,
    scale: Scale::Linear,
    class: Class::Smoothed,
    decimals: 1,
    automatable: true,
};

/// The parameter table a preset's `[params]` comments come from.
const TABLE: ParamTable = ParamTable::new(&[GAIN]);

const TUNE: ParamDesc = ParamDesc {
    id: 1,
    name: "Tune",
    key: "tune",
    short: "Tune",
    description: "Test setting for tune.",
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
};

const NOTE_FIELDS: ParamTable = ParamTable::new(&[TUNE]);

const DETUNE: ParamDesc = ParamDesc {
    id: 1,
    name: "Detune",
    key: "detune",
    short: "Detune",
    description: "Test setting for detune.",
    group: "String",
    unit: "cents",
    labels: &[],
    min: -100.0,
    max: 100.0,
    default: 0.0,
    scale: Scale::Linear,
    class: Class::Recompute,
    decimals: 1,
    automatable: false,
};

const SUSTAIN: ParamDesc = ParamDesc {
    id: 2,
    name: "Sustain",
    key: "sustain",
    short: "Sustain",
    description: "Test setting for sustain.",
    group: "String",
    unit: "×",
    labels: &[],
    min: 0.25,
    max: 4.0,
    default: 1.0,
    scale: Scale::Log,
    class: Class::Recompute,
    decimals: 2,
    automatable: false,
};

const RELEASE: ParamDesc = ParamDesc {
    id: 3,
    name: "Release",
    key: "release",
    short: "Release",
    description: "Test setting for release.",
    group: "String",
    unit: "×",
    labels: &[],
    min: 0.25,
    max: 4.0,
    default: 1.0,
    scale: Scale::Log,
    class: Class::Recompute,
    decimals: 2,
    automatable: false,
};

const INHARMONICITY: ParamDesc = ParamDesc {
    id: 4,
    name: "Inharmonicity",
    key: "inharmonicity",
    short: "Inharmonicity",
    description: "Test setting for inharmonicity.",
    group: "String",
    unit: "×",
    labels: &[],
    min: 0.25,
    max: 4.0,
    default: 1.0,
    scale: Scale::Log,
    class: Class::Recompute,
    decimals: 2,
    automatable: false,
};

const BRIDGE_COUPLING: ParamDesc = ParamDesc {
    id: 5,
    name: "Bridge coupling",
    key: "bridge_coupling",
    short: "Bridge coupling",
    description: "Test setting for bridge coupling.",
    group: "String",
    unit: "×",
    labels: &[],
    min: 0.25,
    max: 4.0,
    default: 1.0,
    scale: Scale::Log,
    class: Class::Recompute,
    decimals: 2,
    automatable: false,
};

const POLARISATION_COUPLING: ParamDesc = ParamDesc {
    id: 6,
    name: "Polarisation coupling",
    key: "polarisation_coupling",
    short: "Polarisation",
    description: "Test setting for polarisation coupling.",
    group: "String",
    unit: "×",
    labels: &[],
    min: 0.25,
    max: 4.0,
    default: 1.0,
    scale: Scale::Log,
    class: Class::Recompute,
    decimals: 2,
    automatable: false,
};

const STRING_FIELDS: ParamTable = ParamTable::new(&[
    DETUNE,
    SUSTAIN,
    RELEASE,
    INHARMONICITY,
    BRIDGE_COUPLING,
    POLARISATION_COUPLING,
]);

/// Every combination of key, string and field: 88 x 3 x 16 = 4224 records.
fn cap_records() -> Vec<StringRecord> {
    (0..88 * 3 * 16)
        .map(|i| StringRecord {
            midi: 21 + (i % 88) as u8,
            string: (i / 88 % 3) as u8,
            field: (i % 16) as u16 + 1,
            value: 1.0,
        })
        .collect()
}

fn snapshot() -> Snapshot {
    Snapshot {
        params: vec![(1, 0.0)],
        ..Snapshot::default()
    }
}

fn metadata() -> PresetMetadata {
    PresetMetadata {
        name: "Voiced".into(),
        creator: "Instruments".into(),
        description: "".into(),
    }
}

/// A v4 state byte string: version, section count, then the sections.
fn state(sections: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut bytes = vec![4];
    bytes.extend((sections.len() as u16).to_le_bytes());
    for (tag, payload) in sections {
        bytes.extend(*tag);
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(*payload);
    }
    bytes
}

/// One parameter (id 1, value 0.0), matching `snapshot()`.
const PARM: &[u8] = &[1, 0, 1, 0, 0, 0, 0, 0, 0, 0];

/// The exact `STRG` v1 payload: `[1, count LE, count × (midi, string, field LE, value LE)]`.
fn strg_payload(records: &[StringRecord]) -> Vec<u8> {
    let mut payload = vec![1u8];
    payload.extend((records.len() as u16).to_le_bytes());
    for record in records {
        payload.push(record.midi);
        payload.push(record.string);
        payload.extend(record.field.to_le_bytes());
        payload.extend(record.value.to_le_bytes());
    }
    payload
}

// -----------------------------------------------------------------------------------------
// State v4: the STRG section
// -----------------------------------------------------------------------------------------

#[test]
fn strings_round_trip_in_state_and_none_write_no_strg_section() {
    assert_eq!(StringRecord::UNKNOWN_NOTE, 0);
    assert_eq!(StringRecord::UNKNOWN_STRING, u8::MAX);
    assert_eq!(StringRecord::UNKNOWN_FIELD, u16::MAX);

    let plain = snapshot().to_state(EDIT_LIMITS).unwrap();
    let empty = Snapshot {
        strings: Vec::new(),
        ..snapshot()
    }
    .to_state(EDIT_LIMITS)
    .unwrap();
    assert_eq!(
        empty, plain,
        "no strings and empty strings write the same bytes"
    );
    assert!(!plain.windows(4).any(|w| w == b"STRG"));

    let records = vec![
        StringRecord {
            midi: 60,
            string: 0,
            field: 1,
            value: 25.5,
        },
        StringRecord {
            midi: 108,
            string: 2,
            field: 6,
            value: -3.0,
        },
    ];
    let with = Snapshot {
        strings: records.clone(),
        ..snapshot()
    }
    .to_state(EDIT_LIMITS)
    .unwrap();
    assert!(with.windows(4).any(|w| w == b"STRG"));
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &with, &[])
            .unwrap()
            .strings,
        records
    );

    // the exact bytes of the section
    let at = with.windows(4).position(|w| w == b"STRG").unwrap();
    let len = u32::from_le_bytes(with[at + 4..at + 8].try_into().unwrap()) as usize;
    assert_eq!(len, 3 + 2 * 8);
    assert_eq!(
        &with[at + 8..at + 8 + len],
        strg_payload(&records).as_slice()
    );
}

#[test]
fn malformed_strg_sections_are_refused_and_later_versions_skipped() {
    let one = strg_payload(&[StringRecord {
        midi: 60,
        string: 1,
        field: 2,
        value: 1.0,
    }]);
    let strg = (b"STRG", one.as_slice());
    let loaded = Snapshot::from_state(EDIT_LIMITS, &state(&[(b"PARM", PARM), strg]), &[]).unwrap();
    assert_eq!(
        loaded.strings,
        [StringRecord {
            midi: 60,
            string: 1,
            field: 2,
            value: 1.0
        }]
    );

    // a truncated header, a truncated record, a count past the records
    assert!(
        Snapshot::from_state(EDIT_LIMITS, &state(&[(b"PARM", PARM), (b"STRG", &[])]), &[])
            .is_none()
    );
    assert!(
        Snapshot::from_state(
            EDIT_LIMITS,
            &state(&[(b"PARM", PARM), (b"STRG", &one[..one.len() - 1])]),
            &[]
        )
        .is_none()
    );
    let mut two = one.clone();
    two[1..3].copy_from_slice(&2u16.to_le_bytes());
    assert!(
        Snapshot::from_state(
            EDIT_LIMITS,
            &state(&[(b"PARM", PARM), (b"STRG", two.as_slice())]),
            &[]
        )
        .is_none()
    );

    // the cap: 88 x 3 x 16 = 4224 records load and round trip, one more is refused
    let cap = cap_records();
    assert_eq!(cap.len(), 4224);
    let saved = Snapshot {
        strings: cap.clone(),
        ..snapshot()
    }
    .to_state(EDIT_LIMITS)
    .unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &saved, &[])
            .unwrap()
            .strings,
        cap
    );
    let mut over = cap;
    over.push(StringRecord {
        midi: 60,
        string: 0,
        field: 1,
        value: 1.0,
    });
    assert_eq!(
        Snapshot {
            strings: over.clone(),
            ..snapshot()
        }
        .to_state(EDIT_LIMITS),
        None,
        "to_state refuses more than the cap"
    );
    let over_payload = strg_payload(&over);
    assert!(
        Snapshot::from_state(
            EDIT_LIMITS,
            &state(&[(b"PARM", PARM), (b"STRG", over_payload.as_slice())]),
            &[]
        )
        .is_none(),
        "from_state refuses more than the cap"
    );

    // a duplicate STRG section refuses the whole state
    assert!(
        Snapshot::from_state(EDIT_LIMITS, &state(&[(b"PARM", PARM), strg, strg]), &[]).is_none(),
        "a duplicate STRG section"
    );

    // a later version is skipped cleanly: no strings, the rest of the state loads
    let mut later = one.clone();
    later[0] = 2;
    let loaded = Snapshot::from_state(
        EDIT_LIMITS,
        &state(&[(b"PARM", PARM), (b"STRG", later.as_slice())]),
        &[],
    )
    .unwrap();
    assert!(loaded.strings.is_empty());
    assert_eq!(loaded.params, snapshot().params);
}

#[test]
fn the_state_still_fits_in_64_kib() {
    let strings = cap_records();
    let snap = Snapshot {
        tuning: Some(TuningFiles {
            scl_name: "scale".into(),
            scl: "x".repeat(TuningFiles::MAX_FILE_BYTES),
            kbm_name: "map".into(),
            kbm: "y".repeat(TuningFiles::MAX_FILE_BYTES),
        }),
        strings,
        ..snapshot()
    };
    assert_eq!(
        snap.to_state(EDIT_LIMITS),
        None,
        "strings and a tuning together exceed the 64 KiB state cap"
    );
}

// -----------------------------------------------------------------------------------------
// Presets: the [strings] section
// -----------------------------------------------------------------------------------------

#[test]
fn presets_carry_string_edits_by_name_and_number() {
    let snap = Snapshot {
        strings: vec![
            StringRecord {
                midi: 61,
                string: 1,
                field: 2,
                value: 2.0,
            },
            StringRecord {
                midi: 60,
                string: 0,
                field: 1,
                value: 50.0,
            },
            StringRecord {
                midi: 60,
                string: 2,
                field: 6,
                value: 1.5,
            },
        ],
        ..snapshot()
    };
    let text = snap
        .to_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata(),
            TABLE,
            NOTE_FIELDS,
            STRING_FIELDS,
        )
        .unwrap();
    // one-based string keys, sections sorted by (midi, string)
    let c4_first = text.find("[strings.C4.\"1\"]").expect("C4's first string");
    let c4_third = text.find("[strings.C4.\"3\"]").expect("C4's third string");
    let cs4_second = text
        .find("[strings.\"C#4\".\"2\"]")
        .expect("C#4's second string");
    assert!(c4_first < c4_third && c4_third < cs4_second, "{text}");
    assert!(text.contains("detune = 50.0"), "{text}");
    assert!(text.contains("polarisation_coupling = 1.5"), "{text}");
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        NOTE_FIELDS,
        STRING_FIELDS,
    )
    .unwrap();
    assert_eq!(
        loaded.strings,
        [
            StringRecord {
                midi: 60,
                string: 0,
                field: 1,
                value: 50.0
            },
            StringRecord {
                midi: 60,
                string: 2,
                field: 6,
                value: 1.5
            },
            StringRecord {
                midi: 61,
                string: 1,
                field: 2,
                value: 2.0
            },
        ],
        "records come back sorted by (midi, string, field)"
    );

    // a MIDI number names the note, a number the field
    let by_number = r#"
format = "instruments-piano-preset"
format_version = 1
[preset]
name = ""
creator = ""
description = ""
[strings."60"."2"]
detune = 2
sustain = 1.5
[strings."61"."1"]
"1" = 3.0
"#;
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        by_number,
        NOTE_FIELDS,
        STRING_FIELDS,
    )
    .unwrap();
    assert_eq!(
        loaded.strings,
        [
            StringRecord {
                midi: 60,
                string: 1,
                field: 1,
                value: 2.0
            },
            StringRecord {
                midi: 60,
                string: 1,
                field: 2,
                value: 1.5
            },
            StringRecord {
                midi: 61,
                string: 0,
                field: 1,
                value: 3.0
            },
        ]
    );
}

#[test]
fn keys_that_name_nothing_map_to_unknown_records() {
    let text = r#"
format = "instruments-piano-preset"
format_version = 1
[preset]
name = ""
creator = ""
description = ""
[strings]
A0 = 5.0
[strings.C4]
"1" = 5.0
[strings.C4."0"]
detune = 1.0
[strings.C4."2"]
loudness = 1.0
detune = "x"
[strings.C4."4"]
sustain = 1.0
[strings.C4.abc]
release = 1.0
[strings.H9."1"]
detune = 1.0
"#;
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        text,
        NOTE_FIELDS,
        STRING_FIELDS,
    )
    .unwrap();
    // NaN never equals itself, so it is compared through a sentinel
    let value = |v: f32| if v.is_nan() { -1.0 } else { v };
    let got: Vec<(u8, u8, u16, f32)> = loaded
        .strings
        .iter()
        .map(|r| (r.midi, r.string, r.field, value(r.value)))
        .collect();
    let unknown_string = StringRecord::UNKNOWN_STRING;
    let unknown_field = StringRecord::UNKNOWN_FIELD;
    assert_eq!(
        got,
        [
            (StringRecord::UNKNOWN_NOTE, 0, 1, 1.0),
            (21, unknown_string, unknown_field, -1.0), // A0 = 5.0: no table under the note
            (60, 0, unknown_field, -1.0),              // "1" = 5.0: no table under the string
            (60, 1, 1, -1.0),                          // detune = "x": no number
            (60, 1, unknown_field, 1.0),               // loudness: no field
            (60, unknown_string, 1, 1.0),              // "0" names no string
            (60, unknown_string, 2, 1.0),              // "4" names no string
            (60, unknown_string, 3, 1.0),              // abc names no string
        ]
    );
}

#[test]
fn to_preset_filters_records_that_name_no_key_or_no_string() {
    let snap = Snapshot {
        strings: vec![
            StringRecord {
                midi: 60,
                string: 0,
                field: 1,
                value: 1.0,
            },
            StringRecord {
                midi: 5,
                string: 0,
                field: 1,
                value: 2.0,
            },
            StringRecord {
                midi: 109,
                string: 0,
                field: 1,
                value: 3.0,
            },
            StringRecord {
                midi: 61,
                string: 3,
                field: 1,
                value: 4.0,
            },
        ],
        ..snapshot()
    };
    let text = snap
        .to_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata(),
            TABLE,
            NOTE_FIELDS,
            STRING_FIELDS,
        )
        .unwrap();
    assert_eq!(text.matches("[strings").count(), 1, "{text}");
    assert!(text.contains("[strings.C4.\"1\"]"), "{text}");
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        NOTE_FIELDS,
        STRING_FIELDS,
    )
    .unwrap();
    assert_eq!(
        loaded.strings,
        [StringRecord {
            midi: 60,
            string: 0,
            field: 1,
            value: 1.0
        }]
    );

    // a preset without [strings] carries none
    let plain = snapshot()
        .to_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata(),
            TABLE,
            NOTE_FIELDS,
            STRING_FIELDS,
        )
        .unwrap();
    assert!(!plain.contains("[strings"), "{plain}");
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &plain,
        NOTE_FIELDS,
        STRING_FIELDS,
    )
    .unwrap();
    assert!(loaded.strings.is_empty());
}

#[test]
fn presets_carry_notes_and_strings_together() {
    let snap = Snapshot {
        notes: vec![NoteRecord {
            midi: 60,
            field: 1,
            value: 10.0,
        }],
        strings: vec![StringRecord {
            midi: 60,
            string: 1,
            field: 1,
            value: 5.0,
        }],
        ..snapshot()
    };
    let text = snap
        .to_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata(),
            TABLE,
            NOTE_FIELDS,
            STRING_FIELDS,
        )
        .unwrap();
    assert!(text.contains("[notes.C4]"), "{text}");
    assert!(text.contains("[strings.C4.\"2\"]"), "{text}");
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        NOTE_FIELDS,
        STRING_FIELDS,
    )
    .unwrap();
    assert_eq!(loaded.notes, snap.notes);
    assert_eq!(loaded.strings, snap.strings);
}

const PIANO_PRESET_FORMAT: instruments_params::PresetFormat = instruments_params::PresetFormat {
    id: "piano",
    name: "Piano",
};
