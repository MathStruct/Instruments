use instruments_params::midi_map::{
    CcTable, Mapper, Mapping, Message, MidiMap, Source, SwitchMode,
};
use instruments_params::{Class, EditLimits, ParamDesc, ParamTable, Scale, Snapshot, Theme};

const LINEAR: ParamDesc = ParamDesc {
    id: 1,
    name: "Linear",
    key: "linear",
    short: "Linear",
    description: "",
    group: "",
    unit: "",
    labels: &[],
    min: 0.,
    max: 1.,
    default: 0.5,
    scale: Scale::Linear,
    class: Class::Smoothed,
    decimals: 2,
    automatable: true,
};
const TABLE: ParamTable = ParamTable::new(&[
    LINEAR,
    ParamDesc {
        id: 2,
        min: 1.,
        max: 100.,
        default: 10.,
        scale: Scale::Log,
        ..LINEAR
    },
    ParamDesc {
        id: 3,
        max: 4.,
        default: 2.,
        scale: Scale::Integer,
        ..LINEAR
    },
    ParamDesc {
        id: 4,
        labels: &["A", "B", "C", "D", "E"],
        max: 4.,
        default: 2.,
        ..LINEAR
    },
    ParamDesc {
        id: 5,
        labels: &["Off", "On"],
        default: 0.,
        ..LINEAR
    },
    ParamDesc {
        id: 6,
        labels: &["Off", "On"],
        default: 0.,
        ..LINEAR
    },
]);

fn cc(channel: u8, number: u8, value: u8) -> Message {
    Message {
        channel,
        source: Source::Cc(number),
        value: u16::from(value),
    }
}

fn send(mapper: &mut Mapper, table: &CcTable, message: Message, values: &mut [f32; 6]) -> usize {
    let mut count = 0;
    for index in table.targets(message) {
        if let Some(value) = mapper.apply(table, index, message, values[index]) {
            values[index] = value;
            count += 1;
        }
    }
    count
}

#[test]
fn midi_invert_range_log_steps_bend_pressure_and_macro() {
    let mut map = MidiMap::new();
    map.insert(
        1,
        Mapping {
            invert: true,
            range: (0.25, 0.75),
            ..Mapping::new(Source::Cc(11), 0)
        },
    );
    map.insert(
        2,
        Mapping {
            channel: None,
            range: (0.5, 1.),
            ..Mapping::new(Source::Cc(11), 0)
        },
    );
    map.insert(3, Mapping::new(Source::PitchBend, 1));
    map.insert(4, Mapping::new(Source::ChannelPressure, 1));
    let table = CcTable::new(&map, TABLE);
    let mut mapper = Mapper::new(TABLE);
    let mut values = [0.; 6];
    assert_eq!(send(&mut mapper, &table, cc(0, 11, 0), &mut values), 2);
    assert_eq!(values[0], 0.75);
    assert!((values[1] - 10.).abs() < 1e-5);
    assert_eq!(send(&mut mapper, &table, cc(1, 11, 127), &mut values), 1);
    assert_eq!(values[0], 0.75);
    assert_eq!(values[1], 100.);
    send(
        &mut mapper,
        &table,
        Message {
            channel: 1,
            source: Source::PitchBend,
            value: 8192,
        },
        &mut values,
    );
    send(
        &mut mapper,
        &table,
        Message {
            channel: 1,
            source: Source::ChannelPressure,
            value: 90,
        },
        &mut values,
    );
    assert_eq!(&values[2..4], &[2., 3.]);
    let bend = Message::from_bytes([0xe1, 0, 64]).unwrap();
    assert_eq!(bend.value, 8192);
    assert_eq!(Message::from_bytes([0xd1, 90, 0]).unwrap().value, 90);
}

#[test]
fn midi_pick_up_reaches_crosses_and_releases_after_automation() {
    let mut map = MidiMap::new();
    map.insert(
        1,
        Mapping {
            pick_up: true,
            ..Mapping::new(Source::Cc(11), 0)
        },
    );
    let table = CcTable::new(&map, TABLE);
    let mut mapper = Mapper::new(TABLE);
    let mut values = [64. / 127., 0., 0., 0., 0., 0.];
    for (input, writes) in [(0, 0), (64, 1), (100, 1)] {
        assert_eq!(
            send(&mut mapper, &table, cc(0, 11, input), &mut values),
            writes
        );
    }
    values[0] = 0.9;
    assert_eq!(send(&mut mapper, &table, cc(0, 11, 105), &mut values), 0);
    assert_eq!(values[0], 0.9);
    assert_eq!(send(&mut mapper, &table, cc(0, 11, 127), &mut values), 1);
    assert_eq!(values[0], 1.);
}

#[test]
fn midi_switch_toggle_and_momentary() {
    let mut map = MidiMap::new();
    map.insert(
        5,
        Mapping {
            mode: SwitchMode::Toggle,
            ..Mapping::new(Source::Cc(11), 0)
        },
    );
    map.insert(6, Mapping::new(Source::Cc(11), 0));
    let table = CcTable::new(&map, TABLE);
    let mut mapper = Mapper::new(TABLE);
    let mut values = [0.; 6];
    for (input, toggle, momentary) in [
        (0, 0., 0.),
        (64, 1., 1.),
        (127, 1., 1.),
        (63, 1., 0.),
        (64, 0., 1.),
    ] {
        send(&mut mapper, &table, cc(0, 11, input), &mut values);
        assert_eq!(&values[4..], &[toggle, momentary]);
    }
}

#[test]
fn midi_table_replaces_source_and_ignores_channel_mode() {
    let mut map = MidiMap::new();
    map.insert(1, Mapping::new(Source::Cc(11), 0));
    map.insert(1, Mapping::new(Source::Cc(12), 0));
    for number in 120..=127 {
        map.insert(2, Mapping::new(Source::Cc(number), 0));
        let table = CcTable::new(&map, TABLE);
        assert_eq!(table.targets(cc(0, 11, 127)).count(), 0);
        assert_eq!(table.targets(cc(0, 12, 127)).collect::<Vec<_>>(), [0]);
        assert_eq!(table.targets(cc(0, number, 127)).count(), 0);
        assert!(Message::from_bytes([0xb0, number, 127]).is_none());
    }
}

#[test]
fn midi_state_round_trip_and_unknown_section_version() {
    let mut map = MidiMap::new();
    map.insert(
        1,
        Mapping {
            invert: true,
            pick_up: true,
            range: (0.2, 0.9),
            ..Mapping::new(Source::Cc(11), 3)
        },
    );
    map.insert(
        2,
        Mapping {
            channel: None,
            mode: SwitchMode::Toggle,
            ..Mapping::new(Source::PitchBend, 0)
        },
    );
    let base = Snapshot {
        params: vec![(1, 0.7)],
        theme: Theme::Dark,
        ..Snapshot::default()
    };
    let snapshot = Snapshot {
        midi: Some(map),
        ..base.clone()
    };
    let limits = EditLimits::default();
    let mut bytes = snapshot.to_state(limits).unwrap();
    assert_eq!(Snapshot::from_state(limits, &bytes, &[]), Some(snapshot));
    let offset = bytes.windows(4).position(|w| w == b"MIDI").unwrap();
    bytes[offset + 8] = 255;
    assert_eq!(Snapshot::from_state(limits, &bytes, &[]), Some(base));
    bytes[offset + 8] = 1;
    bytes[offset + 9..offset + 11].fill(0);
    assert!(
        Snapshot::from_state(limits, &bytes, &[])
            .unwrap()
            .midi
            .is_none()
    );
}

#[test]
fn midi_toggle_waits_for_a_rising_edge_on_activation_and_edit() {
    let toggle = Mapping {
        mode: SwitchMode::Toggle,
        ..Mapping::new(Source::Cc(11), 0)
    };
    let table = CcTable::new(&MidiMap::from([(5, toggle)]), TABLE);
    let edited = CcTable::new(
        &MidiMap::from([(
            5,
            Mapping {
                invert: true,
                ..toggle
            },
        )]),
        TABLE,
    );
    let mut mapper = Mapper::new(TABLE);

    for (input, expected) in [(127, None), (64, None), (63, None), (64, Some(1.0))] {
        assert_eq!(
            mapper.apply(&table, 4, cc(0, 11, input), 0.0),
            expected,
            "activation, input {input}"
        );
    }
    mapper.replace_table(&table, &edited);
    for (input, expected) in [(0, None), (63, None), (64, None), (63, Some(0.0))] {
        assert_eq!(
            mapper.apply(&edited, 4, cc(0, 11, input), 1.0),
            expected,
            "after edit, input {input}"
        );
    }
}

#[test]
fn midi_toggle_ignores_pick_up_while_momentary_still_waits() {
    let momentary = Mapping {
        pick_up: true,
        ..Mapping::new(Source::Cc(11), 0)
    };
    let toggle = Mapping {
        mode: SwitchMode::Toggle,
        ..momentary
    };
    let table = CcTable::new(&MidiMap::from([(5, toggle), (6, momentary)]), TABLE);
    let mut mapper = Mapper::new(TABLE);
    assert_eq!(mapper.apply(&table, 4, cc(0, 11, 55), 0.0), None);
    assert_eq!(mapper.apply(&table, 4, cc(0, 11, 75), 0.0), Some(1.0));
    assert_eq!(mapper.apply(&table, 5, cc(0, 11, 75), 0.0), None);
    assert_eq!(mapper.apply(&table, 5, cc(0, 11, 0), 0.0), Some(0.0));
}

#[test]
fn midi_pick_up_reaches_within_half_a_step_in_position_units() {
    let range = (0.25, 0.75);
    for (source, max) in [(Source::Cc(11), 127_u16), (Source::PitchBend, 16383)] {
        let mapping = Mapping {
            range,
            pick_up: true,
            ..Mapping::new(source, 0)
        };
        let table = CcTable::new(&MidiMap::from([(1, mapping)]), TABLE);
        let message = Message {
            source,
            channel: 0,
            value: max / 2,
        };
        let step = (range.1 - range.0) / f32::from(max);
        let position = range.0 + f32::from(message.value) / f32::from(max) * (range.1 - range.0);
        let mut mapper = Mapper::new(TABLE);
        assert_eq!(
            mapper.apply(&table, 0, message, position + 0.75 * step),
            None,
            "{source:?}"
        );
        assert_eq!(
            mapper.apply(&table, 0, message, position + 0.49 * step),
            Some(position),
            "{source:?}"
        );
    }
}

#[test]
fn midi_pick_up_catches_outside_targets_at_the_nearer_endpoint() {
    let mapping = Mapping {
        range: (0.25, 0.75),
        pick_up: true,
        ..Mapping::new(Source::Cc(11), 0)
    };
    let table = CcTable::new(&MidiMap::from([(1, mapping)]), TABLE);
    for (target, endpoint, expected) in [(0.1, 0, 0.25), (0.9, 127, 0.75)] {
        let mut mapper = Mapper::new(TABLE);
        assert_eq!(mapper.apply(&table, 0, cc(0, 11, 63), target), None);
        assert_eq!(
            mapper.apply(&table, 0, cc(0, 11, endpoint), target),
            Some(expected),
            "target {target}"
        );
    }
}

/// T-143: an inverted pedal mirrors its travel, and D1: silence or a reset means up.
#[test]
fn inverted_pedals_mirror_the_travel_and_are_up_until_they_move() {
    use instruments_params::midi_map::{Pedal, PedalInputs};

    let mut plain = PedalInputs::<2>::new([false; 3]);
    let mut inverted = PedalInputs::<2>::new([true, false, false]);
    assert_eq!(inverted.position(Pedal::Sustain), 0);
    for value in 0..=127 {
        assert_eq!(plain.set(Pedal::Sustain, 0, value), value);
        assert_eq!(inverted.set(Pedal::Sustain, 0, value), 127 - value);
        assert_eq!(inverted.set(Pedal::Soft, 0, value), value);
    }
    // Port 1 presses halfway: the furthest down counts, and leaving gives it back.
    assert_eq!(inverted.set(Pedal::Sustain, 1, 63), 64);
    assert_eq!(inverted.release(Pedal::Sustain, 0), None);
    assert_eq!(inverted.release(Pedal::Sustain, 1), Some(0));
    // The user turns a pedal round while it rests at 127.
    plain.clear();
    assert_eq!(plain.set_inverted(Pedal::Sustain, true), None);
    assert_eq!(plain.set_inverted(Pedal::Sustain, false), None);
    assert_eq!(plain.set(Pedal::Sustain, 0, 127), 127);
    assert_eq!(plain.set_inverted(Pedal::Sustain, true), Some(0));
    assert_eq!(plain.set_inverted(Pedal::Sustain, true), None);
    plain.set(Pedal::Sustain, 0, 0);
    plain.clear();
    assert_eq!(plain.position(Pedal::Sustain), 0);
}

#[test]
fn pedal_polarity_keeps_each_pedal_apart() {
    use instruments_params::midi_map::{Pedal, PedalPolarity};

    for bits in 0..8 {
        let inverted = [bits & 1 != 0, bits & 2 != 0, bits & 4 != 0];
        let polarity = PedalPolarity::new(inverted);
        assert_eq!(polarity.load(), inverted);
        for pedal in Pedal::ALL {
            let mut expected = inverted;
            for value in [true, false, inverted[pedal as usize]] {
                expected[pedal as usize] = value;
                polarity.set(pedal, value);
                assert_eq!(polarity.load(), expected);
            }
        }
    }
}
