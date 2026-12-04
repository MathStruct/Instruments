use super::*;

const EQUAL: &str = "! 12tet.scl\n!\n12 tone equal temperament\n 12\n!\n 100.0\n 200.\n 300.0\n 400.0\n 500.0\n 600.0\n 700.0\n 800.0\n 900.0\n 1000.0\n 1100.0\n 2/1\n";

/// Scala's documentation example (`scl_format.html`), with its comments and trailing text.
const MEANTONE: &str = "! meanquar.scl
!
1/4-comma meantone scale. Pietro Aaron's temperament (1523)
 12
!
 76.04900
 193.15686
 310.26471
 5/4
 503.42157
 579.47057
 696.57843
 25/16
 889.73529
 1006.84314
 1082.89214
 2/1
";

fn hz(t: NoteTuning) -> f64 {
    match t {
        NoteTuning::Hz(hz) => hz,
        other => panic!("expected a frequency, got {other:?}"),
    }
}

#[test]
fn parses_the_reference_example() {
    let scale = Scale::parse(MEANTONE).unwrap();
    assert_eq!(
        scale.description,
        "1/4-comma meantone scale. Pietro Aaron's temperament (1523)"
    );
    assert_eq!(scale.len(), 12);
    assert!((scale.degree_cents(1) - 76.049).abs() < 1e-9);
    assert!((scale.degree_cents(4) - 1200.0 * 1.25_f64.log2()).abs() < 1e-9);
    assert_eq!(scale.period_cents(), 1200.0);
    assert_eq!(scale.degree_cents(0), 0.0);
    assert!((scale.degree_cents(-11) - (76.049 - 1200.0)).abs() < 1e-9);
    assert!((scale.degree_cents(13) - 1276.049).abs() < 1e-9);
}

#[test]
fn degrees_without_a_period_are_ratios_and_text_after_a_value_is_ignored() {
    let scale =
        Scale::parse("\n3\n3/2 fifth\n5 a whole number\n-50.5 cents may be negative\n").unwrap();
    assert_eq!(scale.description, "");
    assert!((scale.degree_cents(1) - 701.955).abs() < 1e-3);
    assert!((scale.degree_cents(2) - 1200.0 * 5.0_f64.log2()).abs() < 1e-9);
    assert_eq!(scale.degree_cents(3), -50.5);
}

#[test]
fn rejects_malformed_scales() {
    for (text, line) in [
        ("x\n2\n100.0\n", 0),      // fewer pitches than announced
        ("x\ntwelve\n100.0\n", 2), // count not a number
        ("x\n0\n", 2),             // no notes
        ("x\n1\n0/1\n", 3),        // zero ratio
        ("x\n1\n-3/2\n", 3),       // negative ratio
        ("x\n1\n3/0\n", 3),        // division by zero
        ("x\n1\nabc\n", 3),        // neither cents nor ratio
        ("x\n1\nnan.\n", 3),       // not finite
        ("! only comments\n", 0),  // no description
    ] {
        let error = Scale::parse(text).unwrap_err();
        assert_eq!(error.line, line, "{text:?}: {error}");
    }
    let long = format!("x\n1\n2/1\n!{}\n", "a".repeat(MAX_FILE_BYTES));
    assert!(Scale::parse(&long).is_err());
}

#[test]
fn equal_temperament_without_a_mapping_is_twelve_tet_at_a4() {
    let scale = Scale::parse(EQUAL).unwrap();
    for a4 in [440.0, 415.0, 466.0] {
        let notes = note_tunings(&scale, &KeyboardMap::linear(a4)).unwrap();
        for (note, tuning) in notes.iter().enumerate() {
            let expected = a4 * ((note as f64 - 69.0) / 12.0).exp2();
            assert!((hz(*tuning) / expected - 1.0).abs() < 1e-12, "note {note}");
        }
    }
}

#[test]
fn a_mapping_with_unmapped_keys_puts_a_seven_note_scale_on_the_white_keys() {
    // Pythagorean diatonic major on the white keys, black keys unmapped (Scala's example of a
    // map of size 12 with `x`; trailing unmapped entries left out), A4 = 440 at note 69.
    let scale = Scale::parse("diatonic\n7\n9/8\n81/64\n4/3\n3/2\n27/16\n243/128\n2/1\n").unwrap();
    let map = KeyboardMap::parse(
        "! white keys\n12\n0\n127\n60\n69\n440.0\n7\n0\nx\n1\nx\n2\n3\nx\n4\nx\n5\nx\n6\n",
    )
    .unwrap();
    assert_eq!(map.map.len(), 12);
    let notes = note_tunings(&scale, &map).unwrap();
    let c4 = 440.0 / (27.0 / 16.0);
    for (note, ratio) in [
        (60, 1.0),
        (62, 9.0 / 8.0),
        (64, 81.0 / 64.0),
        (65, 4.0 / 3.0),
        (67, 1.5),
        (69, 27.0 / 16.0),
        (71, 243.0 / 128.0),
        (72, 2.0),
        (48, 0.5),
        (84, 4.0),
    ] {
        assert!(
            (hz(notes[note]) / (c4 * ratio) - 1.0).abs() < 1e-12,
            "note {note}"
        );
    }
    for note in [61, 63, 66, 68, 70, 49, 85] {
        assert_eq!(notes[note], NoteTuning::Unmapped, "note {note}");
    }
}

#[test]
fn notes_outside_the_range_keep_their_tuning_and_an_unmapped_reference_is_an_error() {
    let scale = Scale::parse(EQUAL).unwrap();
    let map = KeyboardMap::parse("0\n21\n108\n60\n69\n432\n12\n").unwrap();
    let notes = note_tunings(&scale, &map).unwrap();
    assert_eq!(notes[20], NoteTuning::Untuned);
    assert_eq!(notes[109], NoteTuning::Untuned);
    assert!((hz(notes[69]) - 432.0).abs() < 1e-12);
    assert!((hz(notes[21]) - 432.0 / 16.0).abs() < 1e-12);

    let map = KeyboardMap::parse("2\n0\n127\n60\n61\n440\n12\n0\nx\n").unwrap();
    assert!(note_tunings(&scale, &map).is_err());
}

#[test]
fn rejects_malformed_mappings() {
    for text in [
        "12\n0\n127\n60\n69\n",                // truncated
        "12\n0\n128\n60\n69\n440\n12\n",       // note out of range
        "12\n100\n20\n60\n69\n440\n12\n",      // first above last
        "12\n0\n127\n60\n69\n-440\n12\n",      // negative frequency
        "12\n0\n127\n60\n69\n440\n12\n0\ny\n", // bad entry
        "-1\n0\n127\n60\n69\n440\n12\n",       // negative size
    ] {
        assert!(KeyboardMap::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn bohlen_pierce_repeats_at_the_tritave() {
    // 13 equal steps of 3/1; linear mapping, so note 60 + 13 is three times note 60.
    let mut text = String::from("Bohlen-Pierce\n13\n");
    for step in 1..13 {
        text.push_str(&format!(
            "{:.6}\n",
            1200.0 * 3.0_f64.log2() * step as f64 / 13.0
        ));
    }
    text.push_str("3/1\n");
    let scale = Scale::parse(&text).unwrap();
    let notes = note_tunings(&scale, &KeyboardMap::linear(440.0)).unwrap();
    assert!((hz(notes[73]) / hz(notes[60]) - 3.0).abs() < 1e-9);
    assert!((hz(notes[47]) / hz(notes[60]) - 1.0 / 3.0).abs() < 1e-9);
    assert!((hz(notes[60]) - 440.0 * (-9.0_f64 / 12.0).exp2()).abs() < 1e-9);
}

#[test]
fn negative_mapping_degrees_repeat_on_both_sides_of_the_middle_note() {
    let scale = Scale::parse(EQUAL).unwrap();
    let map = KeyboardMap::parse("2\n0\n127\n60\n60\n440\n-12\n0\n-1\n").unwrap();
    let notes = note_tunings(&scale, &map).unwrap();
    for (note, semitones) in [
        (58, 12.0),
        (59, 11.0),
        (60, 0.0),
        (61, -1.0),
        (62, -12.0),
        (63, -13.0),
    ] {
        let expected = 440.0 * (semitones / 12.0_f64).exp2();
        assert!((hz(notes[note]) - expected).abs() < 1e-9, "note {note}");
    }
}
