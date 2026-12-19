#![deny(unsafe_code)]

pub mod dsp;
pub mod model;
pub mod model_file;
pub mod params;
pub mod presets;
pub mod tuning;

pub use dsp::PianoEngine;
pub use dsp::readouts;

mod instrument;
pub use instrument::{LoadedPianoModel, Piano};
pub use instruments_instrument::travel;

pub const PRESET_FORMAT: instruments_params::PresetFormat =
    <Piano as instruments_instrument::Instrument>::INFO.preset_format();

/// The *Velocity curve* `c` (%) and *Hardest touch* `H` (MIDI) applied to a note-on velocity
/// `x` in 0..1: `min(1, x · 127 / H)^γ` with `γ = 4^(−c/100)` (T-018 D2, T-050 D2). At the
/// defaults (0 %, 127) the velocity passes unchanged, bit for bit.
pub fn shape_velocity(velocity: f32, curve: f32, hardest: f32) -> f32 {
    let velocity = if hardest < 127.0 {
        (velocity * (127.0 / hardest)).min(1.0)
    } else {
        velocity
    };
    if curve == 0.0 {
        return velocity;
    }
    let gamma = (-2.0 * (curve / 100.0)).exp2();
    velocity.powf(gamma)
}
#[cfg(test)]
mod tests {
    use super::shape_velocity;

    #[test]
    fn velocity_curve_identity_monotonicity_and_endpoints() {
        for step in 0..=127 {
            let input = step as f32 / 127.0;
            assert_eq!(shape_velocity(input, 0.0, 127.0).to_bits(), input.to_bits());
        }
        for curve in [-100.0, -50.0, 0.0, 50.0, 100.0] {
            assert_eq!(shape_velocity(0.0, curve, 127.0), 0.0);
            assert_eq!(shape_velocity(1.0, curve, 127.0), 1.0);
            for step in 0..127 {
                assert!(
                    shape_velocity(step as f32 / 127.0, curve, 127.0)
                        < shape_velocity((step + 1) as f32 / 127.0, curve, 127.0)
                );
            }
        }
        assert_eq!(shape_velocity(0.0625, 100.0, 127.0), 0.5);
        assert_eq!(shape_velocity(0.5, -100.0, 127.0), 0.0625);
    }

    /// T-050 D2: `v = min(1, x · 127 / H)^γ`; the input velocity `H` (MIDI) reaches the loudest
    /// strike, and everything above it is held there.
    #[test]
    fn hardest_touch_compresses_the_input_range() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-6;
        for hardest in [64.0, 90.0, 104.0, 126.0] {
            for curve in [-100.0, -25.6, 0.0, 60.0] {
                assert!(close(shape_velocity(hardest / 127.0, curve, hardest), 1.0));
                assert_eq!(shape_velocity(1.0, curve, hardest), 1.0);
                assert_eq!(shape_velocity(0.0, curve, hardest), 0.0);
                let mut last = 0.0;
                for step in 1..=127 {
                    let v = shape_velocity(step as f32 / 127.0, curve, hardest);
                    assert!(v >= last && v <= 1.0, "H {hardest} c {curve} step {step}");
                    if f32::from(step as u8) < hardest {
                        assert!(v > last);
                    }
                    last = v;
                }
            }
        }
        // γ = 4^(−c): c = −50 % is γ = 2; H = 104 maps input 52 to (52/104)² = 1/4
        assert!(close(shape_velocity(52.0 / 127.0, -50.0, 104.0), 0.25));
        // with c = 0 it is linear up to H
        assert!(close(shape_velocity(52.0 / 127.0, 0.0, 104.0), 0.5));
    }
}

#[cfg(feature = "editor")]
pub mod editor;
