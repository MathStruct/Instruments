use instruments_instrument::midi_map_file::{decode, encode, load, save};
use instruments_params::midi_map::{Mapping, MidiMap, Source, SwitchMode};
use instruments_params::{Class, ParamDesc, ParamTable, Scale};

const TABLE: ParamTable = ParamTable::new(&[ParamDesc {
    id: 4,
    name: "Hammer hardness",
    key: "hammer",
    short: "Hammer",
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
}]);

#[test]
fn midi_map_file_round_trips_and_skips_unknown_or_invalid_entries() {
    let mapping = Mapping {
        invert: true,
        range: (0.2, 0.8),
        mode: SwitchMode::Momentary,
        pick_up: true,
        ..Mapping::new(Source::Cc(11), 0)
    };
    let mut expected = MidiMap::new();
    expected.insert(4, mapping);
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("MIDI map.toml");
    save(&file, &expected, TABLE).unwrap();
    assert_eq!(load(&file, TABLE), expected);
    let encoded = encode(&expected, TABLE);
    assert!(encoded.contains("[map.\"4\"] # Hammer hardness"));
    assert!(encoded.contains("channel = 1"));
    let extended = format!("{encoded}\n[map.\"999\"]\nsource = 'cc'\nnumber = 11\n");
    assert_eq!(decode(&extended, TABLE).unwrap(), expected);
    assert!(
        decode(&encoded.replace("number = 11", "number = 120"), TABLE)
            .unwrap()
            .is_empty()
    );
    assert!(
        decode(
            &encoded.replace("range = [0.2, 0.8]", "range = [0.8, 0.2]"),
            TABLE
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn midi_map_file_accepts_minimal_entries_and_rejects_malformed_options() {
    let header = "format = 'instruments-midi-map'\nformat_version = 1\n[map.'4']\n";
    let cc = format!("{header}source = 'cc'\nnumber = 11\n");
    let expected = Mapping {
        channel: None,
        ..Mapping::new(Source::Cc(11), 0)
    };
    assert_eq!(decode(&cc, TABLE).unwrap(), MidiMap::from([(4, expected)]));
    for (name, source) in [
        ("pitch-bend", Source::PitchBend),
        ("channel-pressure", Source::ChannelPressure),
    ] {
        let text = format!("{header}source = '{name}'\nchannel = 16\n");
        assert_eq!(
            decode(&text, TABLE).unwrap(),
            MidiMap::from([(4, Mapping::new(source, 15))])
        );
    }
    for option in [
        "invert = 1",
        "range = [0.0]",
        "range = ['0', 1]",
        "range = [0.8, 0.2]",
        "mode = false",
        "mode = 'other'",
        "pick_up = 'yes'",
        "channel = 0",
        "channel = 'any'",
    ] {
        assert!(
            decode(&format!("{cc}{option}\n"), TABLE)
                .unwrap()
                .is_empty(),
            "{option}"
        );
    }
    for required in ["number = 11", "source = 'cc'"] {
        assert!(
            decode(&format!("{header}{required}\n"), TABLE)
                .unwrap()
                .is_empty(),
            "{required}"
        );
    }
}
