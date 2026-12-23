//! The tab organ from its busbars to the output jack: the filters with the tabs' switches (SE-26,
//! SE-35) and the amplifier with volume pedal and tone controls (SE-15).
//!
//! Busbars are divided by octaves, and those of 16′, 8′ and 4′ that hold the same pitches meet at
//! one of six low-passes, so that a flute sounds alike over the whole keyboard. What the six give
//! on their other side is mixed for the sharp voices.

use crate::model::{Tab, TabSet};
use crate::network::{Circuit, GND, OPEN};

/// Ports of the filters: the six busbars, then the booster's two light-dependent resistors.
pub const ROUND_LDR: usize = 6;
pub const SHARP_LDR: usize = 7;

/// Ports of the amplifier.
pub const TREBLE: usize = 0;
pub const BASS: usize = 1;
pub const PEDAL: usize = 2;
/// The reverberation's tank, at the grid behind it.
pub const RETURN: usize = 3;

/// Resistor from the emitter follower and from the bass volume control (its middle position).
pub const TREBLE_OHM: f64 = 4.7e3;
pub const BASS_OHM: f64 = 10e3 + 12.5e3;

/// Series resistance of the 2 H coils (estimated).
pub const COIL_OHM: f64 = 700.0;
/// Resistor in the trumpet's filter: 4.7 kΩ in the diagram, 47 kΩ on the drawing of the board.
pub const TRUMPET_OHM: f64 = 4.7e3;

/// Draws the filters. `coil` and `trumpet` in ohms.
pub fn draw(c: &mut Circuit, tabs: TabSet, coil: f64, trumpet: f64) {
    use Tab::*;
    c.clear();
    let booster = tabs.has(Booster);
    let down = |t: Tab| !booster && tabs.has(t);
    let mut last = 0;
    let mut node = || {
        last += 1;
        last
    };

    // FD 10. `sharp` is its point 1, `p10` to `p12` are its other outputs.
    let (sharp, p10, p11, p12) = (node(), node(), node(), node());
    let rows: [(f64, &[f64], f64, usize); 6] = [
        (33.0, &[33e3, 15e3, 33e3, 33e3], 22e3, p10),
        (15.0, &[33e3, 15e3, 33e3], 22e3, p11),
        (6.8, &[33e3, 15e3, 33e3], 22e3, p12),
        (3.9, &[33e3, 15e3, 33e3], 3.9e3, p12),
        (1.8, &[33e3, 15e3], 33e3, p12),
        (1.0, &[33e3, 15e3], 3.9e3, p12),
    ];
    for (k, (nf, resistors, end, out)) in rows.into_iter().enumerate() {
        let mut at = node();
        c.port(k, at);
        c.resistor(at, sharp, 15e3);
        for &ohm in resistors {
            let next = node();
            c.resistor(at, next, ohm);
            c.capacitor(next, GND, nf * 1e-9);
            at = next;
        }
        c.resistor(at, out, end);
    }
    c.resistor(p10, p11, 15e3);
    c.resistor(p11, p12, 15e3);
    // The 8′ flute joins points 10 and 11, the 4′ flute without it 10 and 12.
    c.switch(p10, p11, down(Flute8));
    c.switch(p10, p12, down(Flute4) && !down(Flute8));

    let (round, out) = (node(), node());
    c.capacitor(p10, round, 22e-9);
    c.capacitor(round, GND, 6.8e-9);
    let through = |ohm: f64, on: bool| if on { ohm } else { OPEN };
    c.resistor(
        round,
        out,
        through(47e3, [Flute8, Flute4, Strings16].map(down).contains(&true)),
    );
    c.resistor(round, out, through(22e3, down(Bass16)));
    c.resistor(out, GND, 100e3);
    c.resistor(out, GND, 470e3);
    c.capacitor(out, GND, 3.9e-9);

    // FA 10: trumpet, piccolo and 16′ strings.
    let (a, b, brass, bright) = (node(), node(), node(), node());
    c.capacitor(sharp, a, 10e-9);
    c.resistor(a, b, trumpet);
    c.capacitor(a, b, 4.7e-9);
    let coil_end = node();
    c.coil(b, coil_end, 2.0);
    c.resistor(coil_end, brass, coil);
    c.capacitor(brass, GND, 10e-9);
    let red = node();
    c.switch(brass, red, down(Piccolo4));
    c.capacitor(red, bright, 2.2e-9);
    c.resistor(brass, bright, 22e3);
    c.resistor(bright, out, through(22e3, down(Trumpet8) || down(Piccolo4)));
    let grey = node();
    c.resistor(bright, grey, 47e3);
    c.switch(grey, out, down(Strings16));

    // Oboe: a resonance at 1.1 kHz to ground.
    let (violet, brown) = (node(), node());
    c.capacitor(sharp, violet, 10e-9);
    c.resistor(violet, brown, 47e3);
    c.switch(violet, brown, !down(Strings8) && !down(Strings4));
    c.resistor(grey, brown, through(100e3, down(Strings16)));
    let coil_end = node();
    c.coil(brown, coil_end, 2.0);
    c.resistor(coil_end, GND, coil);
    c.capacitor(brown, GND, 10e-9);
    let reed = node();
    c.resistor(brown, reed, 22e3);
    let foot = node();
    c.capacitor(reed, foot, 22e-9);
    c.resistor(foot, GND, 22e3);
    c.resistor(reed, out, through(47e3, down(Oboe8)));

    // Strings of 8′ and 4′: a bridged T that takes away what is around 1.5 kHz.
    let (e, f) = (node(), node());
    c.capacitor(sharp, e, 1.8e-9);
    c.capacitor(e, f, 1.8e-9);
    c.resistor(sharp, f, 220e3);
    c.resistor(e, GND, 22e3);
    c.resistor(f, GND, 100e3);
    let orange = node();
    c.capacitor(f, orange, 4.7e-9);
    c.switch(orange, out, down(Strings8) || down(Strings4));

    // The booster takes point 10 directly and the sharp mixture through 3.9 nF.
    let pass = node();
    let fixed = tabs.has(AllBooster);
    c.switch(p10, out, booster);
    c.switch(sharp, pass, booster);
    c.capacitor(pass, out, 3.9e-9);
    let dimmed = node();
    c.capacitor(pass, dimmed, 100e-9);
    c.port(ROUND_LDR, if booster { out } else { GND });
    c.port(SHARP_LDR, if booster && !fixed { dimmed } else { GND });
    c.output(out);
}

/// One half of an ECC83 at about half a milliampere (data sheet, rounded).
const SIEMENS: f64 = 1.25e-3;
const PLATE_OHM: f64 = 80e3;

/// Resistors from the first stage to the tank's driver, and at the grid behind the tank.
pub const SEND_OHM: f64 = 330e3;
pub const RETURN_OHM: f64 = 470e3;

/// The reverberation's switches and its control, `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reverb {
    pub on: bool,
    /// *Long* instead of *medium*: twice the level.
    pub long: bool,
    pub depth: f64,
}

/// A stage of the reverberation (SE-15): 220 kΩ at the plate, 2.2 kΩ and only 0.1 µF at the
/// cathode, which holds low notes back, 10 nF behind it. Nodes: grid, cathode, plate, output.
fn reverb_stage(c: &mut Circuit, [grid, cathode, plate, out]: [usize; 4]) {
    c.stage(plate, cathode, grid, cathode, SIEMENS);
    c.resistor(plate, cathode, PLATE_OHM);
    c.resistor(cathode, GND, 2.2e3);
    c.capacitor(cathode, GND, 0.1e-6);
    c.resistor(plate, GND, 220e3);
    c.capacitor(plate, out, 10e-9);
}

/// The driver of the tank, for a current through [`SEND_OHM`]. What the tank itself takes is not
/// known; it hangs directly at the plate, so it must be much.
pub fn draw_send(c: &mut Circuit) {
    c.clear();
    c.port(0, 1);
    c.resistor(1, GND, SEND_OHM);
    c.resistor(1, GND, 220e3);
    reverb_stage(c, [1, 2, 3, 4]);
    c.resistor(4, GND, 470e3);
    c.output(4);
}

/// Draws the amplifier. `bass` and `treble` are the tone controls, `0.0..=1.0`. Its tap is where
/// the reverberation takes its signal, behind the volume pedal.
pub fn draw_amplifier(c: &mut Circuit, bass: f64, treble: f64, reverb: Reverb) {
    c.clear();
    // A control with "A" taper: a tenth of the resistance in the middle.
    let taper = |x: f64| ((81f64.powf(x.clamp(0.0, 1.0)) - 1.0) / 80.0).max(1e-4);

    let (input, mid, grid1, ldr, plate1, after1) = (1, 2, 3, 4, 5, 6);
    let (grid2, cathode2, plate2, after2, tone, volume, low) = (7, 8, 9, 10, 11, 12, 13);
    c.port(TREBLE, input);
    c.port(BASS, input);
    c.resistor(input, GND, TREBLE_OHM);
    c.resistor(input, GND, BASS_OHM);
    c.resistor(input, mid, 22e3);
    c.capacitor(mid, grid1, 6.8e-9);
    c.resistor(grid1, GND, 100e3);
    c.capacitor(grid1, ldr, 0.22e-6);
    c.resistor(ldr, GND, 10e6);
    c.port(PEDAL, ldr);
    c.stage(plate1, GND, grid1, GND, SIEMENS);
    c.resistor(plate1, GND, PLATE_OHM);
    c.resistor(plate1, GND, 220e3);
    c.capacitor(plate1, after1, 10e-9);
    c.resistor(after1, GND, SEND_OHM + 220e3);
    c.tap(after1);
    c.resistor(after1, grid2, 470e3);
    c.resistor(grid2, GND, 100e3);
    c.stage(plate2, cathode2, grid2, cathode2, SIEMENS);
    c.resistor(plate2, cathode2, PLATE_OHM);
    c.resistor(cathode2, GND, 3.3e3);
    c.resistor(plate2, GND, 100e3);
    c.capacitor(plate2, after2, 47e-9);
    c.resistor(after2, tone, 100e3);
    let (grid3, cathode3, plate3, long, medium, back) = (14, 15, 16, 17, 18, 19);
    c.port(RETURN, grid3);
    c.resistor(grid3, GND, RETURN_OHM);
    reverb_stage(c, [grid3, cathode3, plate3, long]);
    c.resistor(long, medium, 100e3);
    c.resistor(medium, GND, 100e3);
    c.switch(long, back, reverb.on && reverb.long);
    c.switch(medium, back, reverb.on && !reverb.long);
    c.switch(back, GND, !reverb.on);
    c.resistor(
        tone,
        back,
        47e3 + 250e3 * (1.0 - reverb.depth.clamp(0.0, 1.0)),
    );
    c.capacitor(tone, low, 10e-9);
    c.resistor(low, GND, 500e3 * taper(treble));
    c.capacitor(tone, volume, 1e-9);
    c.resistor(tone, volume, 250e3 * taper(1.0 - bass));
    c.resistor(volume, GND, 50e3);
    c.output(volume);
}

/// The amplifier of the bass section (SE-27), as three low-passes that turn the pulse into nearly a
/// sine. Corners derived from the parts; the gains between them from the printed voltages.
pub struct BassFilter {
    coefs: [f32; 3],
    states: [f32; 3],
}

impl BassFilter {
    /// Peak to peak at the output with the loudest tab, for one key (documented: 1.2 V).
    const GAIN: f32 = 4.4;

    pub fn new(sample_rate: f64) -> Self {
        // 47 kΩ against 15 kΩ and the input at 0.22 µF; 47 kΩ at 0.1 µF; 27 kΩ at 0.1 µF.
        let corners = [58.0, 34.0, 59.0];
        Self {
            coefs: corners
                .map(|hz| (1.0 - (-core::f64::consts::TAU * hz / sample_rate).exp()) as f32),
            states: [0.0; 3],
        }
    }

    #[inline]
    pub fn process(&mut self, mut x: f32) -> f32 {
        for (state, coef) in self.states.iter_mut().zip(self.coefs) {
            *state += coef * (x - *state);
            x = *state;
        }
        Self::GAIN * x
    }

    pub fn reset(&mut self) {
        self.states = [0.0; 3];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size([re, im]: [f64; 2]) -> f64 {
        re.hypot(im)
    }

    fn filters(tabs: &[Tab]) -> Circuit {
        let mut c = Circuit::default();
        let tabs = tabs.iter().fold(TabSet::default(), |s, &t| s.with(t, true));
        draw(&mut c, tabs, COIL_OHM, TRUMPET_OHM);
        c
    }

    /// Frequency between 200 Hz and 6 kHz where a voice is strongest, for a current into port 2.
    fn peak(tab: Tab) -> f64 {
        let c = filters(&[tab]);
        let hz = (0..200).map(|k| 200.0 * 30f64.powf(f64::from(k) / 199.0));
        hz.max_by(|&a, &b| {
            size(c.response(2, &[1.0 / 47e3], a)).total_cmp(&size(c.response(2, &[1.0 / 47e3], b)))
        })
        .unwrap()
    }

    #[test]
    fn oboe_and_trumpet_have_their_formants() {
        // 2 H with its own 10 nF and the coupling capacitor's: 796 Hz.
        let oboe = peak(Tab::Oboe8);
        assert!((750.0..840.0).contains(&oboe), "{oboe}");
        // The trumpet's 2 H and 10 nF lift 1.1 kHz over 700 Hz and cut what is above.
        let c = filters(&[Tab::Trumpet8]);
        let level = |hz| 20.0 * size(c.response(2, &[1.0 / 47e3], hz)).log10();
        assert!(level(1100.0) > level(700.0) + 0.5);
        assert!(level(1100.0) > level(4000.0) + 20.0);
        // The strings lack what is around 1.5 kHz.
        let c = filters(&[Tab::Strings8]);
        let level = |hz| 20.0 * size(c.response(2, &[1.0 / 47e3], hz)).log10();
        assert!(level(300.0) > level(1500.0) + 10.0 && level(5000.0) > level(1500.0) + 10.0);
        assert!(peak(Tab::Flute8) < 250.0, "{}", peak(Tab::Flute8));
    }

    #[test]
    fn no_tab_is_silent() {
        let c = filters(&[]);
        for port in 0..6 {
            // Into 1 V behind 47 kΩ.
            assert!(size(c.response(port, &[1.0 / 47e3], 1000.0)) / 47e3 < 1e-4);
        }
    }

    #[test]
    fn tone_controls_do_what_they_say() {
        let level = |bass, treble, hz| {
            let mut c = Circuit::default();
            let reverb = Reverb {
                on: false,
                long: false,
                depth: 0.5,
            };
            draw_amplifier(&mut c, bass, treble, reverb);
            20.0 * size(c.response(TREBLE, &[], hz)).log10()
        };
        assert!(level(0.5, 1.0, 5000.0) - level(0.5, 0.0, 5000.0) > 10.0);
        assert!(level(1.0, 0.5, 100.0) - level(0.0, 0.5, 100.0) > 6.0);
    }
}
