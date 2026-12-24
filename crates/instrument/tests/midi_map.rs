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
    save(&file, &expected, [false; 3], TABLE).unwrap();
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

/// T-143: pedal polarities share the map file, and neither writer loses the other's part.
#[test]
fn inverted_pedals_and_mappings_survive_each_others_edits() {
    use instruments_instrument::midi_map_file::{UserPedals, load_pedals, merge_edits};
    use instruments_params::midi_map::Pedal;
    use std::collections::BTreeMap;

    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("new").join("MIDI map.toml");
    let pedals = UserPedals::open(file.clone(), TABLE);
    assert_eq!(pedals.polarity.load(), [false; 3]);
    pedals.set(Pedal::Sustain, true).unwrap();
    let mapping = Mapping::new(Source::Cc(11), 0);
    merge_edits(&file, &BTreeMap::from([(4, Some(mapping))]), TABLE).unwrap();
    assert_eq!(load_pedals(&file), [true, false, false]);
    // Another instance that opened the file earlier only changes its own pedal.
    let other = UserPedals::open(file.clone(), TABLE);
    pedals.set(Pedal::Sustain, false).unwrap();
    other.set(Pedal::Soft, true).unwrap();
    assert_eq!(load_pedals(&file), [false, false, true]);
    assert_eq!(load(&file, TABLE), MidiMap::from([(4, mapping)]));
    // It takes over what the first saved, and so does the first with its next edit.
    assert_eq!(other.polarity.load(), [false, false, true]);
    pedals.set(Pedal::Sostenuto, true).unwrap();
    assert_eq!(pedals.polarity.load(), [false, true, true]);
    // A file the player broke by hand is not overwritten, by neither writer.
    let good = std::fs::read_to_string(&file).unwrap();
    for broken in [
        "broken".to_owned(),
        good.replace("soft", "sofft"),
        good.replace("invert = [", "inverted = ["),
        good.replace("invert = [", "invet = ['sustain']\ninvert = ["),
    ] {
        assert_ne!(broken, good);
        std::fs::write(&file, &broken).unwrap();
        assert!(pedals.set(Pedal::Sustain, true).is_err(), "{broken}");
        assert!(merge_edits(&file, &BTreeMap::from([(4, None)]), TABLE).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);
    }
    // What was heard but not saved is saved with the next edit.
    std::fs::write(&file, &good).unwrap();
    pedals.set(Pedal::Soft, false).unwrap();
    assert_eq!(pedals.polarity.load(), [true, true, false]);
    assert_eq!(load_pedals(&file), [true, true, false]);
}

/// T-143: no writer drops the mappings that this build does not understand.
#[test]
fn mappings_of_other_versions_and_mistakes_survive_edits() {
    use instruments_instrument::midi_map_file::{UserPedals, load_pedals, merge_edits};
    use instruments_params::midi_map::Pedal;
    use std::collections::BTreeMap;

    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("MIDI map.toml");
    let entry = "source = 'cc'\nnumber = 11\n";
    let text = format!(
        "format = 'instruments-midi-map'\nformat_version = 1\n\
         [map.4]\n{entry}channel = 0\n[map.4000000]\n{entry}[map]\nodd = 7\n"
    );
    std::fs::write(&file, &text).unwrap();
    let entries = || {
        let text = std::fs::read_to_string(&file).unwrap();
        text.parse::<toml::Table>().unwrap()["map"].clone()
    };
    let before = entries();
    assert!(load(&file, TABLE).is_empty());
    let pedals = UserPedals::open(file.clone(), TABLE);
    pedals.set(Pedal::Sustain, true).unwrap();
    assert_eq!(load_pedals(&file), [true, false, false]);
    assert_eq!(entries(), before);
    // Neither is a field of another version dropped from a mapping that works.
    let good = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, good.replace("channel = 0", "curve = 'square'")).unwrap();
    let extended = entries();
    assert_eq!(extended["4"]["curve"].as_str(), Some("square"));
    pedals.set(Pedal::Soft, false).unwrap();
    assert_eq!(entries(), extended);
    assert_eq!(load(&file, TABLE).len(), 1);
    // An edit replaces this entry, and only this one.
    let mapping = Mapping::new(Source::Cc(12), 0);
    merge_edits(&file, &BTreeMap::from([(4, Some(mapping))]), TABLE).unwrap();
    assert_eq!(load(&file, TABLE), MidiMap::from([(4, mapping)]));
    assert_eq!(load_pedals(&file), [true, false, false]);
    for key in ["4000000", "odd"] {
        assert_eq!(entries()[key], before[key], "{key}");
    }
}

/// T-143: two clients that turn the same pedal at once leave the file as it sounds.
#[test]
fn simultaneous_pedal_edits_save_what_is_heard() {
    use instruments_instrument::midi_map_file::{UserPedals, load_pedals};
    use instruments_params::midi_map::Pedal;

    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("MIDI map.toml");
    let pedals = UserPedals::open(file.clone(), TABLE);
    for _ in 0..30 {
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for inverted in [false, true] {
                let (pedals, start) = (&pedals, &start);
                scope.spawn(move || {
                    start.wait();
                    pedals.set(Pedal::Sustain, inverted).unwrap();
                });
            }
        });
        assert_eq!(pedals.polarity.load(), load_pedals(&file));
    }
}

#[test]
fn unknown_or_malformed_pedals_are_skipped() {
    use instruments_instrument::midi_map_file::decode_pedals;

    let header = "format = 'instruments-midi-map'\nformat_version = 1\n";
    for (text, expected) in [
        ("", [false; 3]),
        (
            "[pedals]\ninvert = ['sostenuto', 'swell', 3]\n",
            [false, true, false],
        ),
        ("[pedals]\ninvert = true\n", [false; 3]),
        ("pedals = 1\n", [false; 3]),
    ] {
        assert_eq!(
            decode_pedals(&format!("{header}{text}")),
            Ok(expected),
            "{text}"
        );
    }
    assert!(decode_pedals("format = 'other'").is_err());
}
