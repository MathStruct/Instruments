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
        ("parlour-grand-piano-1/2026-12-19", true, true),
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
