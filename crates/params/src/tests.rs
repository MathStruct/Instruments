use super::*;

pub(super) const EDIT_LIMITS: EditLimits = EditLimits {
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

const A4: ParamDesc = ParamDesc {
    id: 3,
    name: "A4",
    key: "a4",
    short: "A4",
    description: "Test setting for a4.",
    group: "",
    unit: "Hz",
    labels: &[],
    min: 415.0,
    max: 466.0,
    default: 440.0,
    scale: Scale::Linear,
    class: Class::Recompute,
    decimals: 2,
    automatable: true,
};

const SUSTAIN: ParamDesc = ParamDesc {
    id: 2,
    name: "Sustain",
    key: "sustain",
    short: "Sustain",
    description: "Test setting for sustain.",
    unit: "×",
    labels: &[],
    min: 0.25,
    max: 4.0,
    default: 1.0,
    decimals: 2,
    ..A4
};

const TABLE: ParamTable = ParamTable::new(&[GAIN, SUSTAIN, A4]);
const LEGACY: &[&[u32]] = &[&[1], &[1, 2, 3]];

// Run every T-043 scenario for both the original Gain and a recompute parameter.
macro_rules! cell_tests {
    ($module:ident, $desc:expr, $gui:expr, $loaded:expr, $automated:expr) => {
        mod $module {
            use super::*;

            const DESC: ParamDesc = $desc;
            const GUI: f32 = $gui;
            const LOADED: f32 = $loaded;
            const AUTOMATED: f32 = $automated;

            fn cell() -> ParamCell {
                ParamCell::new(&DESC)
            }

            #[test]
            fn values_are_clamped() {
                let p = cell();
                p.set_from_host(1000.0);
                assert_eq!(p.value(), DESC.max);
                assert!(p.take_host_change().0, "a host-side set must set the flag");
                assert!(!p.take_host_change().0, "the flag must be taken once");
                p.set_from_gui(-1000.0);
                assert_eq!(p.value(), DESC.min);
                let mut events = Vec::new();
                let mut push = |event| {
                    events.push(event);
                    true
                };
                assert_eq!(p.emit_gui_change(&mut push), Some(DESC.min));
                assert_eq!(p.emit_gui_change(&mut push), None);
                let event = events.iter().find_map(|event| match event {
                    GuiEvent::Value(value) => Some(*value),
                    _ => None,
                });
                assert_eq!(event.unwrap(), DESC.min);
            }

            #[test]
            fn host_automation_preserves_the_pending_gui_value() {
                let p = cell();
                p.set_from_gui(GUI);
                p.publish_from_audio(LOADED, p.host_epoch());

                let mut events = Vec::new();
                assert_eq!(
                    p.emit_gui_change(&mut |event| {
                        events.push(event);
                        true
                    }),
                    Some(GUI)
                );
                let value = events.iter().find_map(|event| match event {
                    GuiEvent::Value(value) => Some(*value),
                    _ => None,
                });
                assert_eq!(value.unwrap(), GUI);
            }

            #[test]
            fn rejected_events_resume_without_duplicates() {
                let p = cell();
                p.set_from_gui(GUI);
                let mut events = Vec::new();
                let mut emit_one = || {
                    let mut remaining = 1;
                    p.emit_gui_change(&mut |event| {
                        if remaining == 0 {
                            return false;
                        }
                        remaining -= 1;
                        events.push(event);
                        true
                    })
                };

                // Accept begin, reject value.
                assert_eq!(emit_one(), None);
                assert!(p.needs_gui_flush());
                p.publish_from_audio(LOADED, p.host_epoch());

                // Accept the original value, reject end.
                assert_eq!(emit_one(), Some(GUI));
                assert!(p.needs_gui_flush());

                assert_eq!(emit_one(), None);
                assert!(!p.needs_gui_flush());
                assert_eq!(
                    events,
                    [GuiEvent::Begin, GuiEvent::Value(GUI), GuiEvent::End]
                );
            }

            #[test]
            fn state_load_discards_the_pending_gui_value() {
                let p = cell();
                p.set_from_gui(GUI);
                p.load_value(LOADED);
                assert_eq!(p.value(), LOADED);
                assert!(p.take_host_change().0);

                let mut events = Vec::new();
                assert_eq!(
                    p.emit_gui_change(&mut |event| {
                        events.push(event);
                        true
                    }),
                    None
                );
                assert!(
                    events
                        .iter()
                        .all(|event| !matches!(event, GuiEvent::Value(_)))
                );
                assert_eq!(p.applied_value(), LOADED);
            }

            #[test]
            fn state_load_wins_over_an_in_flight_gui_emit() {
                let p = cell();
                p.set_from_gui(GUI);
                let mut events = Vec::new();
                p.emit_gui_change(&mut |event| {
                    if matches!(event, GuiEvent::Value(_)) {
                        p.load_value(LOADED);
                    }
                    events.push(event);
                    true
                });

                assert!(p.take_host_change().0, "the load sets the flag");
                assert_eq!(p.applied_value(), LOADED, "the loaded value is kept");
                assert_eq!(p.value(), LOADED);
                assert_eq!(p.emit_gui_change(&mut |_| true), None);
            }

            #[test]
            fn a_new_gui_edit_with_the_same_value_survives_an_older_emit() {
                let p = cell();
                p.set_from_gui(GUI);
                let mut events = Vec::new();
                p.emit_gui_change(&mut |event| {
                    if matches!(event, GuiEvent::Value(_)) {
                        p.load_value(LOADED);
                        p.set_from_gui(GUI);
                    }
                    events.push(event);
                    true
                });
                assert!(p.needs_gui_flush(), "the new edit is still pending");
                assert_eq!(p.value(), GUI);
                assert_eq!(p.emit_gui_change(&mut |_| true), Some(GUI));
            }

            #[test]
            fn state_load_wins_over_a_concurrent_automation_write_back() {
                let p = cell();
                let since = p.host_epoch();
                p.load_value(LOADED);
                p.publish_from_audio(AUTOMATED, since);
                assert_eq!(p.applied_value(), LOADED);
                assert!(p.take_host_change().0);
            }

            fn audio_block(p: &ParamCell, dsp: &mut f32, automation: Option<f32>, load: bool) {
                let since = p.take_host_change();
                if load {
                    p.load_value(LOADED);
                }
                let (changed, since) = since;
                if changed {
                    *dsp = p.applied_value();
                }
                if let Some(value) = automation {
                    *dsp = value;
                    p.publish_from_audio(value, since);
                }
            }

            #[test]
            fn dsp_and_shared_value_agree_after_a_load_during_a_block() {
                for load_after_take in [false, true] {
                    let p = cell();
                    let mut dsp = DESC.default;
                    if !load_after_take {
                        p.load_value(LOADED);
                    }
                    audio_block(&p, &mut dsp, Some(AUTOMATED), load_after_take);
                    audio_block(&p, &mut dsp, None, false);
                    assert_eq!(dsp, p.applied_value(), "load after take: {load_after_take}");
                }
            }

            #[test]
            fn audio_thread_publish_sets_no_flag() {
                let p = cell();
                p.publish_from_audio(AUTOMATED, p.host_epoch());
                assert_eq!(p.value(), AUTOMATED);
                assert!(
                    !p.take_host_change().0,
                    "the audio thread's own write-back must not ask it to re-apply the value"
                );
                assert!(!p.needs_gui_flush());
            }
        }
    };
}

cell_tests!(gain, GAIN, -12.0, -3.0, -6.0);
cell_tests!(recompute_a4, A4, 450.0, 435.0, 445.0);

#[test]
fn rejects_invalid_tables() {
    for invalid in [
        &[ParamDesc { id: 0, ..GAIN }][..],
        &[GAIN, GAIN],
        &[ParamDesc {
            min: GAIN.max,
            ..GAIN
        }],
        &[ParamDesc {
            default: f32::NAN,
            ..GAIN
        }],
        &[ParamDesc {
            max: f32::INFINITY,
            ..GAIN
        }],
        &[ParamDesc {
            default: 7.0,
            ..GAIN
        }],
    ] {
        assert!(std::panic::catch_unwind(|| ParamTable::new(invalid)).is_err());
    }
}

#[test]
fn text_uses_the_description() {
    for (desc, expected) in [(GAIN, "0.0 dB"), (SUSTAIN, "1.00 ×"), (A4, "440.00 Hz")] {
        let mut text = String::new();
        desc.format(f64::from(desc.default), &mut text).unwrap();
        assert_eq!(text, expected);
        assert_eq!(desc.parse(&text), Some(f64::from(desc.default)));
        assert_eq!(desc.parse("   1e4  "), Some(f64::from(desc.max)));
        assert_eq!(desc.parse("-1e4"), Some(f64::from(desc.min)));
        for invalid in ["NaN", "inf", "-inf", "1e999", "1 invalid"] {
            assert_eq!(desc.parse(invalid), None);
        }
    }
}

#[test]
fn store_keeps_gestures_and_pending_values_independent() {
    let store = ParamStore::new(TABLE);
    let sustain = store.cell(1).unwrap();
    let a4 = store.cell(2).unwrap();
    assert!(sustain.set_gesture(true));
    assert!(a4.set_gesture(true));
    assert!(!a4.set_gesture(true));
    sustain.set_from_gui(2.0);
    a4.set_from_gui(450.0);

    let mut events = Vec::new();
    let mut emit = |reject_a4| {
        store.emit_gui_changes(
            |index, event| {
                if reject_a4 && index == 2 {
                    return false;
                }
                events.push((index, event));
                true
            },
            |_, _| {},
        );
    };
    emit(true);
    assert!(store.needs_gui_flush());
    assert!(sustain.set_gesture(false));
    emit(false);
    assert!(!store.needs_gui_flush());
    assert!(a4.set_gesture(false));
    emit(false);
    assert!(!store.needs_gui_flush());
    assert_eq!(
        events,
        [
            (1, GuiEvent::Begin),
            (1, GuiEvent::Value(2.0)),
            (1, GuiEvent::End),
            (2, GuiEvent::Begin),
            (2, GuiEvent::Value(450.0)),
            (2, GuiEvent::End),
        ]
    );
}

#[test]
fn state_is_keyed_and_legacy_loads_by_explicit_ids() {
    let store = ParamStore::new(TABLE);
    let reordered = ParamStore::new(ParamTable::new(&[A4, GAIN, SUSTAIN]));
    let v2 = [
        vec![2],
        [-12.5f32, 2.0, 450.0].map(f32::to_le_bytes).concat(),
    ]
    .concat();
    assert!(store.load_state(EDIT_LIMITS, &v2, LEGACY));
    store.cell(0).unwrap().set_from_gui(-13.0);
    let v4 = store.save_state();
    assert_eq!(&v4[..3], &[4, 2, 0]);
    assert!(reordered.load_state(EDIT_LIMITS, &v4, LEGACY));
    let values = || {
        reordered
            .cells()
            .iter()
            .map(ParamCell::value)
            .collect::<Vec<_>>()
    };
    assert_eq!(values(), [450.0, -13.0, 2.0]);

    let v1 = [vec![1], (-12.5f32).to_le_bytes().to_vec()].concat();
    assert!(reordered.load_state(EDIT_LIMITS, &v1, LEGACY));
    assert_eq!(values(), [440.0, -12.5, 1.0]);
    assert!(reordered.load_state(EDIT_LIMITS, &v2, LEGACY));
    assert_eq!(values(), [450.0, -12.5, 2.0]);

    let mut v3 = vec![3, 3, 0];
    for (id, value) in [(3u32, f32::NAN), (99, 123.0), (1, -100.0)] {
        v3.extend(id.to_le_bytes());
        v3.extend(value.to_le_bytes());
    }
    assert!(reordered.load_state(EDIT_LIMITS, &v3, LEGACY));
    assert_eq!(values(), [440.0, -60.0, 1.0]);

    let mut oversized = vec![3, 1, 4]; // 1025 records
    oversized.resize(3 + 1025 * 8, 0);
    for invalid in [
        &[][..],
        &[9],
        &[1, 0],
        &[1, 0, 0, 0, 0, 0],
        &[2, 0, 0, 0, 0],
        &v3[..2],
        &v3[..v3.len() - 1],
        &[&v3[..], &[0]].concat(),
        &oversized,
    ] {
        assert!(!reordered.load_state(EDIT_LIMITS, invalid, LEGACY));
        assert_eq!(values(), [440.0, -60.0, 1.0]);
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        transpose: 0,
        midi: None,
        params: vec![(3, 415.0), (1, -6.0)],
        model: Some(ModelId {
            name: "Test piano ♫".into(),
            version: "2026-12-02".into(),
        }),
        theme: Theme::System,
        editor_size: None,
        tuning: None,
        notes: Vec::new(),
        strings: Vec::new(),
    }
}

fn sectioned(sections: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut bytes = vec![4];
    bytes.extend((sections.len() as u16).to_le_bytes());
    for (tag, body) in sections {
        bytes.extend(*tag);
        bytes.extend((body.len() as u32).to_le_bytes());
        bytes.extend(*body);
    }
    bytes
}

#[test]
fn state_v4_round_trips_and_skips_unknown_sections() {
    let expected = snapshot();
    let bytes = expected.to_state(EDIT_LIMITS).unwrap();
    assert_eq!(&bytes[..11], b"\x04\x03\x00PARM\x12\x00\x00\x00");
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY),
        Some(expected.clone())
    );

    let mut with_unknown = sectioned(&[(b"TEST", b"future data")]);
    with_unknown[1] = 4;
    with_unknown.extend(&bytes[3..]);
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &with_unknown, LEGACY),
        Some(expected)
    );
}

#[test]
fn editor_theme_round_trips_and_unknown_or_legacy_states_use_system() {
    for (byte, theme) in [Theme::System, Theme::Light, Theme::Dark]
        .into_iter()
        .enumerate()
    {
        let expected = Snapshot {
            theme,
            editor_size: None,
            ..snapshot()
        };
        let bytes = expected.to_state(EDIT_LIMITS).unwrap();
        assert_eq!(
            &bytes[bytes.len() - 10..],
            &[b'E', b'D', b'I', b'T', 2, 0, 0, 0, 1, byte as u8]
        );
        assert_eq!(
            Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY),
            Some(expected)
        );
    }
    let old_v4 = sectioned(&[(b"PARM", &[0, 0])]);
    let v1 = [vec![1], vec![0; 4]].concat();
    let v2 = [vec![2], vec![0; 12]].concat();
    let v3 = vec![3, 0, 0];
    for bytes in [&v1, &v2, &v3, &old_v4] {
        assert_eq!(
            Snapshot::from_state(EDIT_LIMITS, bytes, LEGACY)
                .unwrap()
                .theme,
            Theme::System
        );
    }
    for payload in [&[1, 255][..], &[2, 2], &[]] {
        let bytes = sectioned(&[(b"EDIT", payload), (b"PARM", &[0, 0])]);
        assert_eq!(
            Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY)
                .unwrap()
                .theme,
            Theme::System
        );
    }
}

#[test]
fn editor_size_round_trips_in_edit_v2_and_v1_has_none() {
    let expected = Snapshot {
        theme: Theme::Dark,
        editor_size: Some([1100, 600]),
        ..snapshot()
    };
    let bytes = expected.to_state(EDIT_LIMITS).unwrap();
    assert_eq!(
        &bytes[bytes.len() - 14..],
        &[
            b'E', b'D', b'I', b'T', 6, 0, 0, 0, 2, 2, 0x4c, 0x04, 0x58, 0x02
        ]
    );
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY),
        Some(expected)
    );

    // Without a size the section stays v1, which older builds read.
    let v1 = sectioned(&[(b"EDIT", &[1, 1]), (b"PARM", &[0, 0])]);
    let loaded = Snapshot::from_state(EDIT_LIMITS, &v1, LEGACY).unwrap();
    assert_eq!((loaded.theme, loaded.editor_size), (Theme::Light, None));

    // A malformed v2 section is ignored as a whole, like an unknown v1 payload.
    for payload in [&[2, 1, 0, 4][..], &[2, 1, 0, 4, 0, 2, 0]] {
        let bytes = sectioned(&[(b"EDIT", payload), (b"PARM", &[0, 0])]);
        let loaded = Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY).unwrap();
        assert_eq!((loaded.theme, loaded.editor_size), (Theme::System, None));
    }
}

#[test]
fn malformed_v4_preserves_pending_values_and_state() {
    let store = ParamStore::new(TABLE);
    store.cells()[0].set_from_gui(-13.0);
    let initial = store.save_state();
    let mut past_end = sectioned(&[(b"PARM", &[0, 0])]);
    past_end[7..11].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut truncated = sectioned(&[(b"PARM", &[0, 0])]);
    truncated.pop();
    let too_many = [vec![1, 4], vec![0; 1025 * 8]].concat();
    let over_cap = vec![0; 64 * 1024];
    let invalid = [
        truncated,
        past_end,
        sectioned(&[(b"PARM", &[0, 0]), (b"PARM", &[0, 0])]),
        sectioned(&[(b"PARM", &[0, 0]), (b"EDIT", &[]), (b"EDIT", &[])]),
        sectioned(&[(b"EDIT", &[])]),
        sectioned(&[(b"PARM", &[0, 0]), (b"EDIT", &over_cap)]),
        sectioned(&[(b"PARM", &too_many)]),
        sectioned(&[(b"PARM", &[0, 0]), (b"MODL", &[1, 0, 255, 0, 0])]),
    ];
    for bytes in invalid {
        assert!(!store.load_state(EDIT_LIMITS, &bytes, LEGACY));
        assert_eq!(store.save_state(), initial);
        assert!(store.needs_gui_flush());
        assert_eq!(store.cells()[0].applied_value(), GAIN.default);
    }
}

const PRESET_HEADER: &str = r#"
format = "instruments-piano-preset"
format_version = 1
extra = "ignored"

[preset]
name = "Edited"
creator = "Test"
description = "A description"
extra = true
"#;

#[test]
fn preset_round_trips_metadata_identity_and_parameter_comments() {
    let mut expected = snapshot();
    expected.params.sort_by_key(|(id, _)| *id);
    let meta = PresetMetadata {
        name: "Edited \"preset\"".into(),
        creator: "Test".into(),
        description: "Line 1\nLine 2".into(),
    };
    let text = expected
        .to_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &meta,
            TABLE,
            ParamTable::new(&[]),
            ParamTable::new(&[]),
        )
        .unwrap();
    assert!(text.contains("\"1\" = -6.0 # Gain"), "{text}");
    assert!(text.contains("\"3\" = 415.0 # A4"), "{text}");
    assert_eq!(
        Snapshot::from_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &text,
            ParamTable::new(&[]),
            ParamTable::new(&[])
        )
        .unwrap(),
        (expected.clone(), meta.clone())
    );
    expected.theme = Theme::Dark;
    assert_eq!(
        expected
            .to_preset(
                PIANO_PRESET_FORMAT,
                EDIT_LIMITS,
                &meta,
                TABLE,
                ParamTable::new(&[]),
                ParamTable::new(&[])
            )
            .unwrap(),
        text
    );
}

#[test]
fn preset_load_tolerates_unknown_ids_and_keys_and_defaults_non_finite_values() {
    let text = format!(
        "{PRESET_HEADER}\n[params]\n\"1\" = nan\n\"2\" = +inf\n\"3\" = -inf\n\"999\" = 4\nfuture = true"
    );
    let (preset, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        ParamTable::new(&[]),
        ParamTable::new(&[]),
    )
    .unwrap();
    let store = ParamStore::new(TABLE);
    for (cell, value) in store.cells().iter().zip([-10.0, 2.0, 450.0]) {
        cell.set_from_gui(value);
    }
    store.apply_snapshot(&preset);
    for cell in store.cells() {
        assert_eq!(cell.value(), cell.desc().default);
    }
    assert!(!store.needs_gui_flush());
}

#[test]
fn preset_rejects_wrong_format_newer_version_and_excess_bytes() {
    let good = format!("{PRESET_HEADER}\n[params]\n\"1\" = -6.0");
    assert!(
        Snapshot::from_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &good,
            ParamTable::new(&[]),
            ParamTable::new(&[])
        )
        .is_ok()
    );
    for invalid in [
        good.replace("instruments-piano-preset", "other"),
        good.replace("format_version = 1", "format_version = 2"),
        format!("{good}\n#{}", "a".repeat(64 * 1024)),
    ] {
        assert!(
            Snapshot::from_preset(
                PIANO_PRESET_FORMAT,
                EDIT_LIMITS,
                &invalid,
                ParamTable::new(&[]),
                ParamTable::new(&[])
            )
            .is_err()
        );
    }
}

// T-019 review (Mistral): an unknown id with a non-numeric value refused the whole preset.
#[test]
fn preset_tolerates_non_numeric_values() {
    for value in ["\"hello\"", "true", "[1.0]"] {
        let text = format!(
            "{PRESET_HEADER}\n[params]\n\"999\" = {value}\n\"1\" = -6.0\n\"3\" = {value}\n"
        );
        let (snapshot, _) = Snapshot::from_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &text,
            ParamTable::new(&[]),
            ParamTable::new(&[]),
        )
        .expect("non-numeric values are tolerated");
        let store = ParamStore::new(TABLE);
        store.apply_snapshot(&snapshot);
        assert_eq!(store.cell(0).unwrap().value(), -6.0);
        assert_eq!(store.cell(2).unwrap().value(), A4.default);
    }
}

const STEPPED: ParamDesc = ParamDesc {
    id: 8,
    min: 0.0,
    max: 2.0,
    default: 1.0,
    labels: &["C", "C♯", "D"],
    ..GAIN
};
const STEPPED_TABLE: ParamTable = ParamTable::new(&[STEPPED]);

#[test]
fn stepped_parameters_round_on_every_write() {
    let store = ParamStore::new(STEPPED_TABLE);
    let cell = &store.cells()[0];
    cell.set_from_host(0.5);
    assert_eq!(cell.value(), 1.0);
    cell.set_from_host(19.0);
    assert_eq!(cell.value(), 2.0);
    cell.publish_from_audio(0.4, cell.host_epoch());
    assert_eq!(cell.value(), 0.0);
    cell.set_from_gui(1.7);
    assert_eq!(cell.value(), 2.0);
    store.emit_gui_changes(|_, _| true, |_, value| assert_eq!(value, 2.0));
    assert_eq!(cell.applied_value(), 2.0);

    let snapshot = Snapshot {
        transpose: 0,
        midi: None,
        params: vec![(STEPPED.id, 0.6)],
        model: None,
        theme: Theme::System,
        editor_size: None,
        tuning: None,
        notes: Vec::new(),
        strings: Vec::new(),
    };
    assert!(store.load_state(EDIT_LIMITS, &snapshot.to_state(EDIT_LIMITS).unwrap(), &[]));
    assert_eq!(cell.value(), 1.0);

    let preset = r#"
format = "instruments-piano-preset"
format_version = 1
[preset]
name = "Rounded"
creator = "Instruments"
description = "Stepped input test."
[params]
"8" = 1.6
"#;
    let (snapshot, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        preset,
        ParamTable::new(&[]),
        ParamTable::new(&[]),
    )
    .unwrap();
    store.apply_snapshot(&snapshot);
    assert_eq!(cell.value(), 2.0);
}

#[test]
fn stepped_parameter_text_is_the_label() {
    let mut text = String::new();
    STEPPED.format(1.2, &mut text).unwrap();
    assert_eq!(text, "C♯");
    assert_eq!(STEPPED.parse(" C♯ "), Some(1.0));
    assert_eq!(STEPPED.parse("1"), None);
    assert_eq!(STEPPED.parse("E"), None);
}

#[test]
fn invalid_stepped_descriptions_are_rejected() {
    for entries in [
        &[ParamDesc {
            min: -1.0,
            ..STEPPED
        }][..],
        &[ParamDesc {
            max: 3.0,
            ..STEPPED
        }],
        &[ParamDesc {
            default: 1.5,
            ..STEPPED
        }],
        &[ParamDesc {
            min: 1.0,
            scale: Scale::Log,
            ..STEPPED
        }],
    ] {
        assert!(std::panic::catch_unwind(|| ParamTable::new(entries)).is_err());
    }
}

fn tuning() -> TuningFiles {
    TuningFiles {
        scl_name: "meanquar.scl".into(),
        scl: "! meanquar.scl\n1/4-comma meantone\n 1\n 2/1\n".into(),
        kbm_name: "white.kbm".into(),
        kbm: "12\n0\n127\n60\n69\n440.0\n7\n0\nx\n1\n".into(),
    }
}

/// T-049 D6: the Scala files' text travels in a `SCAL` section.
#[test]
fn scala_tuning_round_trips_through_state_and_old_states_have_none() {
    for files in [
        tuning(),
        TuningFiles {
            kbm_name: String::new(),
            kbm: String::new(),
            ..tuning()
        },
    ] {
        let expected = Snapshot {
            tuning: Some(files),
            ..snapshot()
        };
        let bytes = expected.to_state(EDIT_LIMITS).unwrap();
        assert_eq!(
            Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY),
            Some(expected)
        );
    }
    let without = snapshot().to_state(EDIT_LIMITS).unwrap();
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &without, LEGACY)
            .unwrap()
            .tuning,
        None
    );
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &[3, 0, 0], LEGACY)
            .unwrap()
            .tuning,
        None
    );
}

#[test]
fn malformed_or_oversized_scala_sections_are_refused() {
    let string = |s: &[u8]| [(s.len() as u16).to_le_bytes().as_slice(), s].concat();
    let body = |version: u8, fields: [&[u8]; 4], tail: &[u8]| {
        let mut body = vec![version];
        for field in fields {
            body.extend(string(field));
        }
        body.extend(tail);
        body
    };
    let good = body(1, [b"a.scl", b"x\n1\n2/1\n", b"", b""], b"");
    assert!(
        Snapshot::from_state(
            EDIT_LIMITS,
            &sectioned(&[(b"PARM", &[0, 0]), (b"SCAL", &good)]),
            LEGACY
        )
        .is_some()
    );
    let big = vec![b'!'; TuningFiles::MAX_FILE_BYTES + 1];
    for bad in [
        body(2, [b"a.scl", b"x\n1\n2/1\n", b"", b""], b""), // unknown version
        body(1, [b"a.scl", b"x\n1\n2/1\n", b"", b""], b"?"), // trailing bytes
        body(1, [b"a.scl", &big, b"", b""], b""),           // over 16 KiB
        body(1, [b"a.scl", b"\xff", b"", b""], b""),        // not UTF-8
        good[..good.len() - 1].to_vec(),                    // truncated
    ] {
        let bytes = sectioned(&[(b"PARM", &[0, 0]), (b"SCAL", &bad)]);
        assert_eq!(Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY), None);
    }
    let oversized = Snapshot {
        tuning: Some(TuningFiles {
            scl: String::from_utf8(big).unwrap(),
            ..tuning()
        }),
        ..snapshot()
    };
    assert_eq!(oversized.to_state(EDIT_LIMITS), None);
}

#[test]
fn presets_carry_the_scala_tuning() {
    let metadata = PresetMetadata {
        name: "Meantone".into(),
        creator: "Instruments".into(),
        description: "".into(),
    };
    let expected = Snapshot {
        tuning: Some(tuning()),
        ..snapshot()
    };
    let text = expected
        .to_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata,
            TABLE,
            ParamTable::new(&[]),
            ParamTable::new(&[]),
        )
        .unwrap();
    assert!(text.contains("[tuning]"), "{text}");
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        ParamTable::new(&[]),
        ParamTable::new(&[]),
    )
    .unwrap();
    assert_eq!(loaded.tuning, expected.tuning);

    let oversized = format!(
        "format = \"instruments-piano-preset\"\nformat_version = 1\n[preset]\nname = \"\"\ncreator = \"\"\ndescription = \"\"\n[tuning]\nscl_name = \"a\"\nscl = \"{}\"\n",
        "!".repeat(TuningFiles::MAX_FILE_BYTES + 1)
    );
    assert!(matches!(
        Snapshot::from_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &oversized,
            ParamTable::new(&[]),
            ParamTable::new(&[])
        ),
        Err(PresetError::TuningTooLarge)
    ));
}

// T-047 D5, D6: per-note edits in state and presets.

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
const CONTACT: ParamDesc = ParamDesc {
    id: 6,
    name: "Hammer contact",
    key: "hammer_contact",
    short: "Hammer contact",
    description: "Test setting for hammer contact.",
    unit: "x",
    min: 0.5,
    max: 2.0,
    default: 1.0,
    ..TUNE
};
const FIELDS: ParamTable = ParamTable::new(&[TUNE, CONTACT]);

fn noted() -> Snapshot {
    Snapshot {
        notes: vec![
            NoteRecord {
                midi: 60,
                field: 1,
                value: 3.5,
            },
            NoteRecord {
                midi: 60,
                field: 6,
                value: 1.25,
            },
            NoteRecord {
                midi: 61,
                field: 1,
                value: -2.0,
            },
            NoteRecord {
                midi: 108,
                field: 9,
                value: 0.5,
            },
        ],
        ..snapshot()
    }
}

#[test]
fn note_edits_round_trip_in_state_and_no_edits_write_no_section() {
    let plain = snapshot().to_state(EDIT_LIMITS).unwrap();
    assert!(!plain.windows(4).any(|w| w == b"NOTE"));
    let bytes = noted().to_state(EDIT_LIMITS).unwrap();
    assert!(bytes.windows(4).any(|w| w == b"NOTE"));
    assert_eq!(
        Snapshot::from_state(EDIT_LIMITS, &bytes, &[]).unwrap(),
        noted()
    );
}

fn note_section(payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![4];
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(b"PARM");
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(0u16.to_le_bytes());
    bytes.extend(b"NOTE");
    bytes.extend((payload.len() as u32).to_le_bytes());
    bytes.extend(payload);
    bytes
}

#[test]
fn malformed_note_sections_are_refused_and_later_versions_skipped() {
    let mut one = vec![1];
    one.extend(1u16.to_le_bytes());
    one.push(60);
    one.extend(1u16.to_le_bytes());
    one.extend(3.0f32.to_le_bytes());
    let loaded = Snapshot::from_state(EDIT_LIMITS, &note_section(&one), &[]).unwrap();
    assert_eq!(
        loaded.notes,
        [NoteRecord {
            midi: 60,
            field: 1,
            value: 3.0
        }]
    );
    // truncated record, count past the records, count over the cap
    assert!(Snapshot::from_state(EDIT_LIMITS, &note_section(&one[..one.len() - 1]), &[]).is_none());
    let mut long = one.clone();
    long[1..3].copy_from_slice(&2u16.to_le_bytes());
    assert!(Snapshot::from_state(EDIT_LIMITS, &note_section(&long), &[]).is_none());
    let mut over = vec![1];
    over.extend(((88 * 16 + 1) as u16).to_le_bytes());
    over.extend(vec![0; (88 * 16 + 1) * 7]);
    assert!(Snapshot::from_state(EDIT_LIMITS, &note_section(&over), &[]).is_none());
    assert!(Snapshot::from_state(EDIT_LIMITS, &note_section(&[]), &[]).is_none());
    // a later version is skipped, the rest of the state loads
    let mut later = one.clone();
    later[0] = 2;
    let loaded = Snapshot::from_state(EDIT_LIMITS, &note_section(&later), &[]).unwrap();
    assert!(loaded.notes.is_empty());
    // too many records to write
    let many = Snapshot {
        notes: vec![
            NoteRecord {
                midi: 60,
                field: 1,
                value: 0.0
            };
            88 * 16 + 1
        ],
        ..snapshot()
    };
    assert_eq!(many.to_state(EDIT_LIMITS), None);
}

#[test]
fn presets_carry_note_edits_by_name_and_number() {
    let metadata = PresetMetadata {
        name: "Voiced".into(),
        creator: "Instruments".into(),
        description: "".into(),
    };
    let text = noted()
        .to_preset(
            PIANO_PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata,
            TABLE,
            FIELDS,
            ParamTable::new(&[]),
        )
        .unwrap();
    assert!(
        text.contains("[notes.C4]\ntune = 3.5 # Tune (cents)\nhammer_contact = 1.25"),
        "{text}"
    );
    assert!(text.contains("[notes.\"C#4\"]"), "{text}");
    assert!(text.contains("[notes.C8]\n\"9\" = 0.5"), "{text}");
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &text,
        FIELDS,
        ParamTable::new(&[]),
    )
    .unwrap();
    assert_eq!(loaded.notes, noted().notes);

    let by_number = r#"
format = "instruments-piano-preset"
format_version = 1
[preset]
name = ""
creator = ""
description = ""
[notes."60"]
tune = 2
[notes.Db4]
hammer_contact = 0.75
[notes.H9]
tune = 1.0
[notes.A0]
loudness = 1.0
tune = "x"
[notes.B0]
"#;
    let (loaded, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        by_number,
        FIELDS,
        ParamTable::new(&[]),
    )
    .unwrap();
    let got: Vec<_> = loaded
        .notes
        .iter()
        .map(|n| {
            (
                n.midi,
                n.field,
                n.value
                    .is_nan()
                    .then_some(f32::NAN)
                    .map_or(n.value, |_| -1.0),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (NoteRecord::UNKNOWN_NOTE, 1, 1.0),
            (21, 1, -1.0),
            (21, NoteRecord::UNKNOWN_FIELD, 1.0),
            (60, 1, 2.0),
            (61, 6, 0.75),
        ]
    );
    // a preset without [notes] has none
    let (plain, _) = Snapshot::from_preset(
        PIANO_PRESET_FORMAT,
        EDIT_LIMITS,
        &snapshot()
            .to_preset(
                PIANO_PRESET_FORMAT,
                EDIT_LIMITS,
                &metadata,
                TABLE,
                FIELDS,
                ParamTable::new(&[]),
            )
            .unwrap(),
        FIELDS,
        ParamTable::new(&[]),
    )
    .unwrap();
    assert!(plain.notes.is_empty());
}

#[test]
fn note_names_and_numbers_parse_within_the_keyboard() {
    assert_eq!(parse_note("C4", EDIT_LIMITS.notes()), Some(60));
    assert_eq!(parse_note("c#4", EDIT_LIMITS.notes()), Some(61));
    assert_eq!(parse_note("Db4", EDIT_LIMITS.notes()), Some(61));
    assert_eq!(parse_note("A0", EDIT_LIMITS.notes()), Some(21));
    assert_eq!(parse_note("C8", EDIT_LIMITS.notes()), Some(108));
    assert_eq!(parse_note(" 64 ", EDIT_LIMITS.notes()), Some(64));
    for bad in ["", "H4", "C", "Ab0", "C#8", "20", "109", "C4x", "-1"] {
        assert_eq!(parse_note(bad, EDIT_LIMITS.notes()), None, "{bad}");
    }
    assert_eq!(note_name(61), "C#4");
    assert_eq!(note_name(21), "A0");
    assert_eq!(field_key("Hammer contact"), "hammer_contact");
}

/// Review regression (L3): typed text for a whole-number control parses to the whole number
/// the store would hold (`clamp` rounds `Scale::Integer`), not a fractional value.
#[test]
fn integer_scale_parse_rounds_like_clamp() {
    const PARTIALS: ParamDesc = ParamDesc {
        id: 40,
        name: "Partials",
        key: "partials",
        short: "Partials",
        description: "Test setting for partials.",
        group: "",
        unit: "",
        labels: &[],
        min: 0.0,
        max: 64.0,
        default: 64.0,
        scale: Scale::Integer,
        class: Class::Recompute,
        decimals: 0,
        automatable: false,
    };
    assert_eq!(PARTIALS.parse("12.7"), Some(13.0));
    assert_eq!(PARTIALS.parse("12.2"), Some(12.0));
    assert_eq!(PARTIALS.parse("99.6"), Some(64.0));
    assert_eq!(
        PARTIALS.parse("12.7").map(|v| v as f32),
        Some(PARTIALS.clamp(12.7))
    );
    // Continuous controls keep their fraction.
    assert_eq!(GAIN.parse("-3.5 dB"), Some(-3.5));
}

#[test]
fn preset_format_belongs_to_the_instrument() {
    let empty = ParamTable::new(&[]);
    let format = PresetFormat {
        id: "organ",
        name: "Organ",
    };
    let text = Snapshot::default()
        .to_preset(
            format,
            EDIT_LIMITS,
            &PresetMetadata {
                name: "Example".into(),
                creator: String::new(),
                description: String::new(),
            },
            empty,
            empty,
            empty,
        )
        .unwrap();
    assert!(text.contains("format = \"instruments-organ-preset\""));
    assert!(Snapshot::from_preset(format, EDIT_LIMITS, &text, empty, empty).is_ok());
    let error = Snapshot::from_preset(
        PresetFormat {
            id: "piano",
            name: "Piano",
        },
        EDIT_LIMITS,
        &text,
        empty,
        empty,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("instruments-piano-preset"));
    assert!(error.contains("instruments-organ-preset"));
}

const PIANO_PRESET_FORMAT: PresetFormat = PresetFormat {
    id: "piano",
    name: "Piano",
};

#[test]
fn transpose_section_is_optional_signed_and_ignores_invalid_payloads() {
    let base = snapshot();
    let limits = EditLimits::default();
    let bytes = base.to_state(limits).unwrap();
    assert!(!bytes.windows(4).any(|tag| tag == b"TRNS"));
    for transpose in [-48, -1, 1, 48] {
        let expected = Snapshot {
            transpose,
            ..base.clone()
        };
        let bytes = expected.to_state(limits).unwrap();
        assert_eq!(Snapshot::from_state(limits, &bytes, &[]), Some(expected));
        let offset = bytes.windows(4).position(|tag| tag == b"TRNS").unwrap();
        for payload in [&[][..], &[1], &[1, 49], &[1, 207], &[2, 12], &[1, 12, 0]] {
            let mut invalid = bytes.clone();
            invalid[offset + 4..offset + 8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
            invalid.splice(offset + 8..offset + 10, payload.iter().copied());
            assert_eq!(
                Snapshot::from_state(limits, &invalid, &[]),
                Some(base.clone())
            );
        }
    }
}
