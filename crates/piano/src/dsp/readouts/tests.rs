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
