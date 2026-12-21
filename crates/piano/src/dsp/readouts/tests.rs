use std::path::Path;

use super::*;

#[test]
fn rigid_contact_matches_rk4() {
    let (mass, stiffness, speed) = (0.008, 1e8, 2.0);
    for exponent in [2.0, 2.5, 3.5] {
        let expected = rigid_contact_seconds(mass, stiffness, exponent, speed);
        let dt = expected / 1000.0;
        let acceleration = |x: f64| -stiffness / mass * x.max(0.0).powf(exponent);
        let (mut x, mut v) = (0.0, speed);
        let mut crossing = None;
        for step in 0..2000 {
            let a = acceleration(x);
            let b = acceleration(x + dt * v / 2.0);
            let c = acceleration(x + dt * (v + dt * a / 2.0) / 2.0);
            let d = acceleration(x + dt * (v + dt * b / 2.0));
            let next = x + dt * (6.0 * v + dt * (a + b + c)) / 6.0;
            v += dt * (a + 2.0 * b + 2.0 * c + d) / 6.0;
            if next <= 0.0 {
                crossing = Some(dt * (f64::from(step) + x / (x - next)));
                break;
            }
            x = next;
        }
        assert!((crossing.unwrap() / expected - 1.0).abs() < 1e-3);
    }
}

#[test]
fn real_models_report_first_partial_decay_and_only_stored_geometry() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let k = 39;
    for (name, physical, geometry) in [
        ("salamander-c5-physical/2026-12-10", true, false),
        ("salamander-c5/2026-12-18", false, false),
        ("parlour-grand-piano-1/2026-12-21-r2", true, true),
    ] {
        let model = PianoModelV8::load(&root.join(name)).unwrap();
        let data = readouts(
            &model,
            &Settings::default(),
            &NoteEdits::default(),
            &StringEdits::default(),
            0.0,
            127.0,
            None,
        )
        .unwrap();
        let key = &data.keys[k];
        let (frequency, decay, damped) = if physical {
            let model = PhysicalModelData::new(&model).unwrap();
            let mode = model.keys[k]
                .modes
                .iter()
                .find(|mode| mode.partial == 1)
                .unwrap();
            (mode.freq_hz, mode.sigma_int, mode.sigma_damped)
        } else {
            let model = PianoModel::new(&model).unwrap();
            let (i, _) = model.keys[k]
                .partial
                .iter()
                .enumerate()
                .find(|(_, p)| **p == 1)
                .unwrap();
            let mode = &model.keys[k].modes[i];
            (mode.freq, mode.decay, mode.damped)
        };
        assert_eq!(key.f0_hz, Some(frequency));
        assert_eq!(key.free_t60_s, Some(1000f64.ln() / decay));
        assert_eq!(key.damped_t60_s, Some(1000f64.ln() / damped.max(decay)));
        assert_eq!(key.hammer.is_some(), physical);
        assert_eq!(data.instrument.bridge_admittance_s_kg.is_some(), physical);
        assert_eq!(!key.strings.is_empty(), physical);
        assert_eq!(key.geometry.is_some(), geometry);
        if let Some(geometry) = key.geometry {
            for (name, actual, scale) in [
                ("length_m", geometry.length_mm, 1000.0),
                ("tension_n", geometry.tension_n, 1.0),
                ("core_diameter_mm", geometry.core_diameter_mm, 1.0),
                ("linear_density_kg_m", geometry.linear_density_g_m, 1000.0),
            ] {
                let curve = &model.curves()[name];
                let i = curve.knots.iter().position(|&midi| midi == 60.0).unwrap();
                assert_eq!(actual, f64::from(curve.values[i]) * scale);
            }
        }
    }
}

#[test]
fn editor_readouts_cache_model_settings_and_edits() {
    use std::sync::Arc;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let load = |name| Arc::new(PianoModelV8::load(&root.join(name)).unwrap());
    let physical = load("salamander-c5-physical/2026-12-10");
    let measured = load("salamander-c5/2026-12-18");
    let parlour = load("parlour-grand-piano-1/2026-12-21-r2");
    let params = crate::params::SharedParams::default();
    let mut cache = ReadoutCache::default();
    let original = cache.get(physical.clone(), &params, 60).unwrap();
    assert_eq!(
        cache.get(physical.clone(), &params, 60),
        Some(original.clone())
    );
    assert_eq!(
        cache.get(physical.clone(), &params, 61).unwrap().key.midi,
        61
    );
    assert_eq!(cache.builds, 1, "key selection reuses the all-key cache");

    params.store.cells()[crate::params::SUSTAIN].set_from_gui(1.5);
    assert!(
        cache
            .get(physical.clone(), &params, 60)
            .unwrap()
            .key
            .free_t60_s
            > original.key.free_t60_s
    );
    assert_eq!(cache.builds, 2);
    let mut notes = NoteEdits::default();
    notes.set(60, NoteField::HammerMass, 1.1);
    params.recompute.set_note_edits(&notes);
    let edited = cache.get(physical.clone(), &params, 60).unwrap();
    assert!(edited.key.hammer.unwrap().mass_g > original.key.hammer.unwrap().mass_g);
    assert_eq!(cache.builds, 3);

    let mut strings = StringEdits::default();
    strings.set(60, 0, StringField::Detune, 5.0);
    params.recompute.set_string_edits(&strings);
    assert_ne!(
        cache
            .get(physical.clone(), &params, 60)
            .unwrap()
            .key
            .strings,
        edited.key.strings
    );
    assert_eq!(cache.builds, 4);

    let fitted = cache.get(measured, &params, 60).unwrap();
    assert!(fitted.baseline.is_none());
    assert!(fitted.key.f0_hz.is_some() && fitted.key.free_t60_s.is_some());
    assert!(fitted.key.contact_mf_ms > 0.0);
    assert!(fitted.key.geometry.is_none());
    assert_eq!(params.recompute.note_edits(), notes);
    assert_eq!(
        cache.get(physical, &params, 60).unwrap().key.hammer,
        edited.key.hammer
    );
    assert!(
        cache
            .get(parlour, &params, 60)
            .unwrap()
            .key
            .geometry
            .is_some()
    );
    assert_eq!(cache.builds, 7);
}

#[test]
fn single_string_has_no_unison_beat_and_string_one_has_no_self_beat() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let model = PianoModelV8::load(&root.join("salamander-c5-physical/2026-12-10")).unwrap();
    let data = readouts(
        &model,
        &Settings::default(),
        &NoteEdits::default(),
        &StringEdits::default(),
        0.0,
        127.0,
        None,
    )
    .unwrap();
    // A0 (index 0, MIDI 21) is a single-string bass key: no unison beat.
    assert_eq!(data.keys[0].strings.len(), 1);
    assert_eq!(data.keys[0].unison_beat_hz, None);
    assert_eq!(data.keys[0].strings[0].beat_against_first_hz, None);
    // C4 (index 39, MIDI 60) has 3 strings: string 0 has no beat against itself, strings 1..2 do.
    assert_eq!(data.keys[39].strings.len(), 3);
    assert!(data.keys[39].unison_beat_hz.is_some());
    assert_eq!(data.keys[39].strings[0].beat_against_first_hz, None);
    assert!(data.keys[39].strings[1].beat_against_first_hz.is_some());
    assert!(data.keys[39].strings[2].beat_against_first_hz.is_some());
}

#[test]
fn degenerate_edits_and_tiny_denominators_stay_finite() {
    assert_eq!(t60(0.0), None);
    assert_eq!(t60(-1.0), None);
    assert_eq!(t60(1e-310), None);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let phys_file = PianoModelV8::load(&root.join("salamander-c5-physical/2026-12-10")).unwrap();
    for bad_y0 in [0.0, 1e-310] {
        let mut parsed = ParsedModel::from_file(&phys_file).unwrap();
        if let ParsedModel::Physical(m) = &mut parsed {
            m.soundboard.y0 = bad_y0;
        }
        let data = readouts_from_parsed(
            &phys_file,
            &parsed,
            &Settings::default(),
            &NoteEdits::default(),
            &StringEdits::default(),
            0.0,
            127.0,
            None,
        );
        assert_eq!(data.instrument.bridge_impedance_kg_s, None);
    }
    for name in [
        "salamander-c5/2026-12-18",
        "salamander-c5-physical/2026-12-10",
    ] {
        let model = std::sync::Arc::new(PianoModelV8::load(&root.join(name)).unwrap());
        let params = crate::params::SharedParams::default();
        let mut notes = NoteEdits::default();
        notes.set(60, NoteField::Sustain, 0.0);
        notes.set(60, NoteField::Release, -1.0);
        notes.set(60, NoteField::Contact, 0.0);
        params.recompute.set_note_edits(&notes);
        let mut cache = ReadoutCache::default();
        let values = cache.get(model, &params, 60).unwrap();
        assert!(values.key.contact_mf_ms.is_finite() && values.key.contact_mf_ms >= 0.0);
        if let Some(t) = values.key.free_t60_s {
            assert!(t.is_finite() && t > 0.0);
        }
        if let Some(t) = values.key.damped_t60_s {
            assert!(t.is_finite() && t > 0.0);
        }
        if let Some(h) = values.key.hammer {
            assert!(h.felt_k_n_mm_p.is_finite() && h.felt_k_n_mm_p > 0.0);
            assert!(h.mass_g.is_finite() && h.mass_g > 0.0);
        }
    }
    assert!(rigid_contact_seconds(0.008, 1e8, 2.5, 0.0).is_finite());
    assert!(rigid_contact_seconds(0.0, 1e8, 2.5, 2.0).is_finite());
    assert!(rigid_contact_seconds(0.008, 0.0, 2.5, 2.0).is_finite());
}

#[test]
fn felt_stiffness_neutral_power_law_matches_voiced_hammer_exactly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let model = std::sync::Arc::new(
        PianoModelV8::load(&root.join("salamander-c5-physical/2026-12-10")).unwrap(),
    );
    let params = crate::params::SharedParams::default();
    params.store.cells()[crate::params::BRIGHTNESS].set_from_gui(3.5);
    params.store.cells()[crate::params::CONTACT].set_from_gui(0.75);
    let mut notes = NoteEdits::default();
    notes.set(60, NoteField::Brightness, -1.5);
    notes.set(60, NoteField::Contact, 1.4);
    notes.set(60, NoteField::HammerMass, 1.3);
    notes.set(60, NoteField::FeltExponent, -0.6);
    notes.set(60, NoteField::FeltStiffness, 2.4);
    params.recompute.set_note_edits(&notes);

    let mut cache = ReadoutCache::default();
    for (exp_offset, stiffness) in [(-0.6f32, 2.4f32), (-1.0, 0.25), (1.0, 4.0)] {
        notes.set(60, NoteField::FeltExponent, exp_offset);
        notes.set(60, NoteField::FeltStiffness, stiffness);
        params.recompute.set_note_edits(&notes);
        let values = cache.get(model.clone(), &params, 60).unwrap();
        let actual = values.key.hammer.unwrap().felt_k_n_mm_p;
        let neutral = values.felt_k_neutral_n_mm_p.unwrap();
        let power = values.felt_stiffness_exponent.unwrap();
        let predicted = neutral * f64::from(stiffness).powf(power);
        assert!(
            (predicted / actual - 1.0).abs() < 1e-12,
            "exp={exp_offset} k={stiffness}: predicted {predicted} vs actual {actual}"
        );
    }
}

#[test]
fn readouts_estimate_inharmonicity_from_partials_when_log10_b_is_absent() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    for name in [
        "salamander-c5/2026-12-18",
        "salamander-c5-physical/2026-12-10",
    ] {
        let file = PianoModelV8::load(&root.join(name)).unwrap();
        let mut parsed = ParsedModel::from_file(&file).unwrap();
        match &mut parsed {
            ParsedModel::Physical(m) => m.log10_b = None,
            ParsedModel::Measured(m) => m.log10_b = None,
        }
        let data = readouts_from_parsed(
            &file,
            &parsed,
            &Settings::default(),
            &NoteEdits::default(),
            &StringEdits::default(),
            0.0,
            127.0,
            None,
        );
        // C4 (key 39) has stretched partials: fallback must recover a plausible B > 0.
        let b = data.keys[39]
            .inharmonicity_b
            .unwrap_or_else(|| panic!("{name}: expected fallback B from stretched partials"));
        assert!(
            (1e-5..1e-2).contains(&b),
            "{name}: unexpected fallback B = {b:e}"
        );
    }
}
