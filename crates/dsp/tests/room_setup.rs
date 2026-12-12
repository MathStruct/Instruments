use instruments_dsp::room::RoomSetup;

const OCTAVE_SETUP: &str = "\
48000 76 18 -inf 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16
0 0 0
0 -2 0
0 2 0
octave 1
3 4 5 -0.1 0.2 0.3 0.4 0.5 0.6 0.7 0.8
2
";

#[test]
fn rust_setup_round_trip() {
    let setup = RoomSetup::parse(OCTAVE_SETUP).unwrap();
    let late = &setup.late;
    let [left, right] = setup.scene.capsules;
    let image = setup.octave_images.as_ref().unwrap()[0];
    let row = |values: &[f64]| {
        values
            .iter()
            .map(f64::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut raw = vec![late.u_w, late.u_0];
    raw.extend(late.u_decay);
    raw.extend(late.v_level);
    raw.extend(late.u_f);
    let encoded = format!(
        "{} {} {} {}\n{}\n{}\n{}\noctave 1\n{} {}\n{}\n",
        setup.rate,
        late.seed,
        raw.len(),
        row(&raw),
        row(&setup.scene.source),
        row(&left.position),
        row(&right.position),
        row(&image.position),
        row(&image.reflection),
        setup.scene.r0.unwrap(),
    );
    assert_eq!(encoded, OCTAVE_SETUP);
    assert!(setup.scene.images.is_empty());

    let broadband = OCTAVE_SETUP
        .replace("76 18", "76 17")
        .replace("14 15 16", "14 15")
        .replace("octave", "broadband")
        .replace("0.2 0.3 0.4 0.5 0.6 0.7 0.8\n2\n", "");
    let setup = RoomSetup::parse(&broadband).unwrap();
    assert!(setup.late.u_f.is_none());
    assert!(setup.scene.r0.is_none());
    assert!(setup.octave_images.is_none());
    assert_eq!(setup.scene.images[0].position, [3., 4., 5.]);
    assert_eq!(setup.scene.images[0].reflection, -0.1);
}

#[test]
fn malformed_setup_is_rejected() {
    let truncated = OCTAVE_SETUP.lines().take(5).collect::<Vec<_>>().join("\n");
    for invalid in [
        truncated,
        OCTAVE_SETUP.replace("-inf", "NaN"),
        OCTAVE_SETUP.replace("-0.1", "NaN"),
        OCTAVE_SETUP.replace("48000", "inf"),
        OCTAVE_SETUP.replace("76 18", "76 19"),
        OCTAVE_SETUP.replace("octave", "unknown"),
        OCTAVE_SETUP.replace("octave 1", "octave 18446744073709551615"),
        format!("{OCTAVE_SETUP}unexpected"),
    ] {
        assert!(RoomSetup::parse(&invalid).is_err(), "{invalid}");
    }
}
