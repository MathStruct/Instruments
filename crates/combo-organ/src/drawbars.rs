//! The drawbar organ from its busbars to the volume pedal, as one circuit (V301H, figure 13).
//!
//! Each drawbar is a switch with eight steps on a chain of resistors. The chain of the footages
//! ends in the input of the first stage; the chain of the two tone colours is fed by its output.
//! *Flute* takes two capacitors that round the wave, *reed* passes as it is.

use crate::network::{Circuit, GND};

/// Both chains, from the first step to the last (documented).
const LADDER: [f64; 8] = [1e3, 330.0, 1e3, 1.5e3, 2.2e3, 3.3e3, 4.7e3, 5.6e3];

/// Transconductance and input resistance of both transistors at about 1 mA (estimated). Feedback
/// makes the gain depend on them little.
const SIEMENS: f64 = 0.04;
const INPUT_OHM: f64 = 4e3;
/// The trimmer for the gain, 250 kΩ (documented), set to this (estimated).
const TRIMMER: f64 = 100e3;

pub const DRAWBARS: usize = 6;

const B1: usize = 8;
const C1: usize = 16;
const B2: usize = 17;
const C2: usize = 18;
const PEDAL: usize = 19;

/// Coupling capacitors of 10 µF are left out: they pass everything above 5 Hz.
pub fn draw(c: &mut Circuit, steps: [u8; DRAWBARS]) {
    c.clear();
    // Node `base + n` is step n; step 0 is ground.
    let step = |base: usize, n: u8| match n.min(8) {
        0 => GND,
        n => base + usize::from(n),
    };
    for base in [0, 8] {
        for (k, ohm) in LADDER.into_iter().enumerate() {
            c.resistor(step(base, k as u8), step(base, k as u8 + 1), ohm);
        }
    }
    for (bus, &n) in steps[..4].iter().enumerate() {
        c.port(bus, step(0, n));
    }
    let transistor = |c: &mut Circuit, base: usize, collector: usize| {
        c.resistor(base, GND, INPUT_OHM);
        c.resistor(base, collector, 1e6);
        c.resistor(collector, GND, 4.7e3);
        c.stage(collector, GND, base, GND, SIEMENS);
    };
    transistor(c, B1, C1);
    c.resistor(B1, C1, 6.8e3);

    let (f1, f2, r1, r2) = (20, 21, 22, 23);
    c.resistor(step(8, steps[4]), f1, 10e3);
    c.capacitor(f1, GND, 0.05e-6);
    c.resistor(f1, f2, 10e3);
    c.capacitor(f2, GND, 0.05e-6);
    c.resistor(f2, B2, 10e3);
    c.resistor(step(8, steps[5]), r1, 10e3);
    c.resistor(r1, GND, 47e3);
    c.resistor(r1, r2, 10e3);
    c.resistor(r2, GND, 47e3);
    c.resistor(r2, B2, 10e3);

    transistor(c, B2, C2);
    c.resistor(B2, C2, 4.7e3 + TRIMMER);
    c.resistor(C2, PEDAL, 56e3);
    c.resistor(PEDAL, GND, 68e3);
    c.resistor(PEDAL, GND, 100e3);
    c.output(PEDAL);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size([re, im]: [f64; 2]) -> f64 {
        re.hypot(im)
    }

    #[test]
    fn steps_of_a_drawbar_rise_evenly() {
        let mut c = Circuit::default();
        let mut last = 0.0;
        for n in 1..=8 {
            draw(&mut c, [n, 0, 0, 0, 0, 8]);
            let level = 20.0 * size(c.response(0, &[], 440.0)).log10();
            if n > 1 {
                assert!(
                    (1.5..6.5).contains(&(level - last)),
                    "step {n}: {}",
                    level - last
                );
            }
            last = level;
        }
    }

    #[test]
    fn flute_is_dark_and_reed_is_flat() {
        let mut c = Circuit::default();
        let mut fall = |steps| {
            draw(&mut c, steps);
            20.0 * (size(c.response(0, &[], 4000.0)) / size(c.response(0, &[], 100.0))).log10()
        };
        let reed = fall([8, 0, 0, 0, 0, 8]);
        assert!(reed.abs() < 0.5, "{reed}");
        // Two corners: 12 dB per octave over more than three octaves.
        let flute = fall([8, 0, 0, 0, 8, 0]);
        assert!((-45.0..-30.0).contains(&flute), "{flute}");
    }

    #[test]
    fn the_first_stage_makes_a_virtual_earth() {
        // A busbar drawn fully hardly gives way: 40 contacts cost under 2 dB.
        let mut c = Circuit::default();
        draw(&mut c, [8, 0, 0, 0, 0, 8]);
        let free = size(c.response(0, &[], 440.0));
        let full = size(c.response(0, &[40e-5], 440.0));
        assert!((0.8..1.0).contains(&(full / free)), "{}", full / free);
    }
}
