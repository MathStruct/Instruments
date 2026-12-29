//! The guitar amplifier most of these organs were played through: 30 W from four EL84 without
//! negative feedback, a normal and a brilliant channel, and two 12″ speakers in an open cabinet.
//!
//! The circuit is that of the AC30/6 with treble and bass controls (drawings OS/010 of 1961 and
//! OS/013 of 1969, values checked against the redrawing by EME). The organ drives both channels
//! together. Valves are curves ([`valve`](crate::valve)), what lies between them is solved as
//! drawn, at four times the sample rate. Slow voltages move: the cathodes with the signal's mean,
//! the coupling capacitors with grid current, the supply with the load.
//!
//! The speakers' impedance (it shapes the sound, because nothing holds the output voltage) and
//! their sound are built from the maker's printed values: 6.4 Ω, 75 Hz, 75 to 5000 Hz. The rest of
//! the speakers and the output transformer are estimates.

use crate::Smooth;
use crate::network::{Circuit, Filter, GND, Network};
use crate::valve::{self, Stage, Table};
use core::f64::consts::TAU;
use instruments_dsp::half_band::HalfBand;
use std::sync::OnceLock;

/// Samples per sample.
const OVER: usize = 4;

/// Drawn: supply of the output valves, of the input stages and of the inverter (from its anodes).
const SUPPLY: f64 = 320.0;
const SUPPLY_INPUT: f64 = 290.0;
const SUPPLY_INVERTER: f64 = 280.0;
/// 68 kΩ twice in parallel at the input.
const SOURCE_OHM: f64 = 34e3;
/// Common cathode resistor and capacitor of the output valves.
const CATHODE_OHM: f64 = 50.0;
const CATHODE_F: f64 = 250e-6;
/// Rectifier, transformer and choke (estimated), and the capacitors behind them.
const SUPPLY_OHM: f64 = 120.0;
const SUPPLY_F: f64 = 64e-6;
/// Between the inverter and the output valves: 0.15 µF, 220 kΩ, and 1.5 kΩ for each of two grids.
const COUPLING_F: f64 = 0.15e-6;
const LEAK_OHM: f64 = 220e3;
const STOPPER_OHM: f64 = 750.0;
/// The transformer from anode to anode; each half sees a quarter.
const LOAD_OHM: f64 = 4e3 / 4.0;
/// Loss of the transformer (estimated).
const TRANSFORMER: f32 = 0.93;

/// Speaker: resistance of the coil and resonance (data sheet); inductance and its loss, electrical and
/// mechanical Q (estimated).
const COIL_OHM: f64 = 6.4;
const NOMINAL_OHM: f64 = 8.0;
const COIL_H: f64 = 0.5e-3;
const IRON_OHM: f64 = 25.0;
const RESONANCE_HZ: f64 = 75.0;
const Q_ELECTRICAL: f64 = 0.6;
const Q_MECHANICAL: f64 = 7.0;

/// The curves of all stages; the same for every amplifier.
struct Curves {
    input: Stage,
    tone: Stage,
    inverter: valve::Inverter,
    /// Grid against cathode of a pair of output valves.
    grid: Table,
    power: Table,
}

fn curves() -> &'static Curves {
    static CURVES: OnceLock<Curves> = OnceLock::new();
    CURVES.get_or_init(|| {
        let inverter = valve::inverter(SUPPLY_INVERTER, 100e3, 1.2e3, 47e3, 110e3);
        let ohm = inverter.ohm * LEAK_OHM / (inverter.ohm + LEAK_OHM) + STOPPER_OHM;
        Curves {
            input: valve::input_stage(SUPPLY_INPUT, 220e3, 1.5e3, SOURCE_OHM),
            tone: valve::follower_stage(SUPPLY_INPUT, 100e3, 1.5e3, 100e3, 56e3),
            inverter,
            grid: Table::new(-60.0, 60.0, |x| valve::clamped(x, 2.0 * ohm)),
            power: Table::new(-0.25, 0.02, valve::el84),
        }
    })
}

/// A control with "log" taper: a tenth of the resistance in the middle.
fn taper(x: f32) -> f64 {
    ((81f64.powf(x.clamp(0.0, 1.0).into()) - 1.0) / 80.0).clamp(1e-4, 1.0 - 1e-4)
}

/// Positions of the controls, `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Controls {
    pub normal: f32,
    pub brilliant: f32,
    pub bass: f32,
    pub treble: f32,
    pub cut: f32,
}

/// From the first anode over the brilliant channel's volume control to the tone stage.
fn draw_volume(c: &mut Circuit, source: f64, x: &Controls) {
    c.clear();
    c.port(0, 1);
    c.resistor(1, GND, source);
    c.capacitor(1, 2, 500e-12);
    let low = 500e3 * taper(x.brilliant);
    c.resistor(2, 3, 500e3 - low);
    c.capacitor(2, 3, 100e-12);
    c.resistor(3, GND, low);
    c.output(3);
}

/// From the cathode follower over the tone controls, and from the other first anode over the
/// normal channel's volume control, to the inverter's grid.
fn draw_tone(c: &mut Circuit, follower: f64, source: f64, x: &Controls) {
    c.clear();
    let treble = 1e6 * taper(x.treble);
    c.port(0, 1);
    c.resistor(1, GND, follower);
    c.capacitor(1, 2, 50e-12);
    c.resistor(2, 3, 1e6 - treble);
    c.resistor(3, 4, treble);
    c.capacitor(4, 5, 22e-9);
    c.resistor(1, 5, 100e3);
    c.capacitor(5, 6, 22e-9);
    c.resistor(4, 6, 1e6 * taper(x.bass));
    c.resistor(6, GND, 10e3);
    c.resistor(3, 7, 220e3);
    c.port(1, 8);
    c.resistor(8, GND, source);
    c.capacitor(8, 9, 47e-9);
    let low = 500e3 * taper(x.normal);
    c.resistor(9, 10, 500e3 - low);
    c.resistor(10, GND, low);
    c.resistor(10, 7, 220e3);
    c.capacitor(7, 11, 47e-9);
    // 1 MΩ to the tail, which follows with about half the input.
    c.resistor(11, GND, 2e6);
    c.output(11);
}

/// The difference between the inverter's two outputs, with the control that joins them.
fn draw_cut(c: &mut Circuit, source: f64, x: &Controls) {
    c.clear();
    c.port(0, 1);
    c.resistor(1, GND, source);
    // By symmetry half of the control and twice the capacitor to ground.
    c.resistor(1, 2, 125e3 * f64::from(1.0 - x.cut).max(1e-3));
    c.capacitor(2, GND, 2.0 * 4.7e-9);
    c.output(1);
}

/// Transformer and speakers, seen from half of the primary.
fn draw_speaker(c: &mut Circuit) {
    c.clear();
    let turns = LOAD_OHM / NOMINAL_OHM;
    let ohm = COIL_OHM * turns;
    let w = TAU * RESONANCE_HZ;
    c.port(0, 1);
    // The transformer lets through 25 Hz to 25 kHz (estimated).
    c.coil(1, GND, LOAD_OHM / (TAU * 25.0));
    c.capacitor(1, GND, 1.0 / (LOAD_OHM * TAU * 25e3));
    c.resistor(1, 2, ohm);
    c.coil(2, 3, COIL_H * turns);
    // Eddy currents in the iron.
    c.resistor(2, 3, IRON_OHM * turns);
    // The moving cone.
    c.resistor(3, GND, ohm * Q_MECHANICAL / Q_ELECTRICAL);
    c.capacitor(3, GND, Q_ELECTRICAL / (w * ohm));
    c.coil(3, GND, ohm / (w * Q_ELECTRICAL));
    c.output(1);
    c.tap(3);
}

/// A second-order section.
#[derive(Debug, Clone, Default)]
struct Section {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Section {
    /// `b` and `a` in powers of s over the angular frequency, highest first; `a` begins with 1.
    fn new(b: [f64; 3], a: [f64; 2], hz: f64, rate: f64) -> Self {
        let k = 1.0 / (core::f64::consts::PI * hz / rate).tan();
        let turn = |[x, y, z]: [f64; 3]| {
            [
                x * k * k + y * k + z,
                2.0 * (z - x * k * k),
                x * k * k - y * k + z,
            ]
        };
        let (b, a) = (turn(b), turn([1.0, a[0], a[1]]));
        Self {
            b: b.map(|x| (x / a[0]) as f32),
            a: [a[1], a[2]].map(|x| (x / a[0]) as f32),
            z: [0.0; 2],
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Below this the sound from the open back takes away from that of the front, down to
/// [`BACK_REST`] (estimated).
const BACK_HZ: f64 = 160.0;
const BACK_REST: f32 = 0.25;

/// What the cone of a 12″ speaker makes of its acceleration, on its axis. Fitted to the frequency
/// response in the maker's data sheet (Celestion Blue, 8 Ω), 200 Hz to 10 kHz, together with the
/// coil of [`draw_speaker`]: 0.8 dB off on average, 3.5 dB at most, at a small peak at 10 kHz. A dip at 1.4 kHz, more from 2 to 4 kHz.
/// `LEVEL` is free: the presets peak as high as before the fit.
fn speaker_sections(rate: f64) -> [Section; 4] {
    const LEVEL: f64 = 0.53;
    [
        Section::new([LEVEL, LEVEL * 0.202, LEVEL], [0.710, 1.0], 1_389.3, rate),
        Section::new([1.0, 3.767, 1.0], [0.950, 1.0], 2_080.8, rate),
        Section::new([0.0, 0.0, 1.0], [0.442, 1.0], 4_254.1, rate),
        Section::new([0.0, 0.0, 1.0], [0.604, 1.0], 12_851.0, rate),
    ]
}

/// Limits of the search for the output voltage: steps, and volts of 300.
const STEPS: usize = 16;
const CLOSE_V: f32 = 0.02;

/// State of the output stage.
#[derive(Debug, Clone, Copy)]
struct Power {
    /// Charge of the two coupling capacitors, in volts.
    coupling: [f32; 2],
    cathode: f32,
    supply: f32,
    voltage: f32,
}

pub(crate) struct Amplifier {
    rate: f64,
    circuit: Circuit,
    network: Network,
    controls: Controls,
    stale: bool,

    up: [HalfBand; 2],
    down: [HalfBand; 2],
    cathodes: [f32; 2],
    volume: Filter<2, 1>,
    tone: Filter<5, 2>,
    cut: Filter<1, 1>,
    load: Filter<5, 1>,
    power: Power,
    rest: Power,
    cone: f32,
    load_tap: f32,
    back: f32,
    back_coef: f32,
    sections: [Section; 4],
    /// Share of the speakers in the output; the remainder is the voltage at their terminals.
    pub speaker: Smooth,
    pub sag: f32,
}

impl Amplifier {
    pub fn new(sample_rate: f64) -> Self {
        let rate = sample_rate * OVER as f64;
        let controls = Controls {
            normal: 0.4,
            brilliant: 0.4,
            bass: 0.5,
            treble: 0.5,
            cut: 0.3,
        };
        let v = curves();
        let mut circuit = Circuit::default();
        draw_speaker(&mut circuit);
        let mut network = Network::new(&circuit, rate);
        let load = Filter::new(&circuit, &mut network);
        draw_volume(&mut circuit, v.input.ohm, &controls);
        let volume = Filter::new(&circuit, &mut network);
        draw_tone(&mut circuit, v.tone.ohm, v.input.ohm, &controls);
        let tone = Filter::new(&circuit, &mut network);
        draw_cut(&mut circuit, v.inverter.ohm, &controls);
        let cut = Filter::new(&circuit, &mut network);
        let mut new = Self {
            rate,
            circuit,
            network,
            controls,
            stale: false,
            up: [HalfBand::new(), HalfBand::new()],
            down: [HalfBand::new(), HalfBand::new()],
            cathodes: [0.0; 2],
            volume,
            tone,
            cut,
            load,
            power: Power {
                coupling: [0.0; 2],
                cathode: 10.0,
                supply: SUPPLY as f32,
                voltage: 0.0,
            },
            rest: Power {
                coupling: [0.0; 2],
                cathode: 10.0,
                supply: SUPPLY as f32,
                voltage: 0.0,
            },
            cone: 0.0,
            load_tap: 0.0,
            back: 0.0,
            back_coef: (1.0 - (-TAU * BACK_HZ / rate).exp()) as f32,
            sections: speaker_sections(rate),
            speaker: Smooth::new(1.0, 0.02, sample_rate),
            sag: 1.0,
        };
        // Lets the output valves find their rest.
        for _ in 0..(0.2 * rate) as usize {
            new.output_stage([0.0; 2]);
        }
        new.rest = Power {
            voltage: 0.0,
            ..new.power
        };
        new.reset();
        new
    }

    pub fn controls(&mut self) -> &mut Controls {
        self.stale = true;
        &mut self.controls
    }

    pub fn set_controls(&mut self, controls: Controls) {
        if self.controls != controls {
            self.controls = controls;
            self.stale = true;
        }
    }

    /// Takes changed controls over. Does not allocate.
    pub fn redraw(&mut self) {
        if !self.stale {
            return;
        }
        self.stale = false;
        let v = curves();
        let (c, n) = (&mut self.circuit, &mut self.network);
        draw_volume(c, v.input.ohm, &self.controls);
        self.volume.redraw(c, n);
        draw_tone(c, v.tone.ohm, v.input.ohm, &self.controls);
        self.tone.redraw(c, n);
        draw_cut(c, v.inverter.ohm, &self.controls);
        self.cut.redraw(c, n);
    }

    pub fn reset(&mut self) {
        self.up.iter_mut().for_each(HalfBand::clear);
        self.down.iter_mut().for_each(HalfBand::clear);
        let v = curves();
        self.cathodes = [v.input.cathode, v.tone.cathode];
        self.volume.reset();
        self.tone.reset();
        self.cut.reset();
        self.load.reset();
        self.power = self.rest;
        self.cone = 0.0;
        self.load_tap = 0.0;
        self.back = 0.0;
        self.sections.iter_mut().for_each(|s| s.z = [0.0; 2]);
        self.speaker.snap();
    }

    /// One sample: volts at the input to the sound.
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let share = self.speaker.next();
        let [a, b] = self.up[0].up(x);
        let mut out = [0.0; 2];
        for (x, out) in [a, b].into_iter().zip(&mut out) {
            let y = self.up[1].up(x).map(|x| self.step(x, share));
            *out = self.down[1].down(y);
        }
        self.down[0].down(out)
    }

    #[inline]
    fn step(&mut self, x: f32, share: f32) -> f32 {
        let v = curves();
        let rate = self.rate as f32;
        // Cathodes with 1.5 kΩ and 25 µF; two halves share the first.
        let follow = 1.0 / (1.5e3 * 25e-6 * rate);
        let first = v.input.curve.at(x - self.cathodes[0]);
        let rest = v.input.cathode;
        let current = 2.0 * 1.5e3 * v.input.siemens * first;
        self.cathodes[0] += follow * (rest + current - self.cathodes[0]);

        let into = first / v.input.ohm as f32;
        let [grid, _] = self.volume.process([into]);
        let second = v.tone.curve.at(grid - self.cathodes[1]);
        let rest = v.tone.cathode;
        let current = 1.5e3 * v.tone.siemens * second;
        self.cathodes[1] += follow * (rest + current - self.cathodes[1]);

        let [mixed, _] = self.tone.process([second / v.tone.ohm as f32, into]);
        let sides = [0, 1].map(|k| v.inverter.curves[k].at(mixed));
        let ohm = v.inverter.ohm as f32;
        let [half, _] = self.cut.process([0.5 * (sides[0] - sides[1]) / ohm]);
        let mean = 0.5 * (sides[0] + sides[1]);
        let voltage = self.output_stage([mean + half, mean - half]);

        // The cone's acceleration, by the rate of change of the voltage it makes.
        let cone = self.load_tap;
        let speed = (cone - self.cone) * rate * (CONE as f32);
        self.cone = cone;
        self.back += self.back_coef * (speed - self.back);
        let mut sound = speed - (1.0 - BACK_REST) * self.back;
        for s in &mut self.sections {
            sound = s.process(sound);
        }
        FULL * (share * sound + (1.0 - share) * voltage)
    }

    /// From the inverter's outputs to the voltage at half of the primary.
    #[inline]
    fn output_stage(&mut self, sides: [f32; 2]) -> f32 {
        let v = curves();
        let rate = self.rate as f32;
        let p = &mut self.power;
        let source = v.inverter.ohm as f32;
        let part = LEAK_OHM as f32 / (LEAK_OHM as f32 + source);
        let screen = (p.supply - p.cathode).max(1.0);
        let scale = screen.powf(valve::EL84_EXPONENT as f32);
        let mut drive = [0.0; 2];
        for k in 0..2 {
            let open = (sides[k] - p.coupling[k]) * part;
            let grid = v.grid.at(open - p.cathode);
            let at_leak = grid + p.cathode;
            // What the source gives and the leak does not take charges the capacitor.
            let current = (sides[k] - p.coupling[k] - at_leak) / source;
            p.coupling[k] += current / (COUPLING_F as f32 * rate);
            drive[k] = 2.0 * scale * v.power.at(grid / screen);
        }
        // Plate currents need the voltage they make. Newton alone jumps to and fro over the
        // sharp knee of the valves, so it is kept between bounds.
        let [rest, _] = self.load.rest();
        let ohm = self.load.at_once();
        const KNEE: f32 = valve::EL84_KNEE as f32;
        const SLOPE: f32 = (1.0 / valve::EL84_SLOPE) as f32;
        let currents = |u: f32| {
            let [a, b] = [screen - u, screen + u].map(|plate| {
                let x = plate.max(0.0) / KNEE;
                let more = 1.0 + (plate.max(0.0) - screen) * SLOPE;
                let (y, own) = (x.atan(), f32::from(u8::from(plate > 0.0)));
                [y * more, own * (more / (KNEE * (1.0 + x * x)) + y * SLOPE)]
            });
            // Current, and its change with the voltage.
            [
                drive[0] * a[0] - drive[1] * b[0],
                drive[0] * a[1] + drive[1] * b[1],
                drive[0] * a[0] + drive[1] * b[0],
            ]
        };
        // The solution lies between what the two sides could do alone.
        let mut low = rest - 3.0 * ohm * drive[1];
        let mut high = rest + 3.0 * ohm * drive[0];
        let mut u = p.voltage.clamp(low, high);
        for _ in 0..STEPS {
            let [push, slope, _] = currents(u);
            let error = u - rest - ohm * push;
            if error > 0.0 {
                high = u;
            } else {
                low = u;
            }
            let mut next = u - error / (1.0 + ohm * slope);
            if !(low..=high).contains(&next) {
                next = 0.5 * (low + high);
            }
            let done = (next - u).abs() < CLOSE_V;
            u = next;
            if done {
                break;
            }
        }
        let [push, _, plates] = currents(u);
        let [voltage, cone] = self.load.process([push]);
        p.voltage = voltage;
        self.load_tap = cone;

        let all = plates + valve::EL84_SCREEN as f32 * (drive[0] + drive[1]);
        p.cathode += (all - p.cathode / CATHODE_OHM as f32) / (CATHODE_F as f32 * rate);
        let empty = SUPPLY as f32 + QUIESCENT_A * SUPPLY_OHM as f32 * self.sag;
        let into = (empty - p.supply) / (SUPPLY_OHM as f32 * self.sag.max(0.01));
        p.supply += (into - all) / (SUPPLY_F as f32 * rate);
        TRANSFORMER * voltage
    }
}

/// Current of the output valves at rest: 10 V on 50 Ω (drawn).
const QUIESCENT_A: f32 = 0.2;
/// The cone's capacitor times the coil's resistance: turns acceleration back into volts.
const CONE: f64 = Q_ELECTRICAL / (TAU * RESONANCE_HZ);
/// Volts at half of the primary to 1. About twice a loud clean sine: a chord has higher peaks.
const FULL: f32 = 1.0 / 550.0;

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn amp(set: impl Fn(&mut Controls)) -> Amplifier {
        let mut a = Amplifier::new(SR);
        set(a.controls());
        a.redraw();
        a.reset();
        a
    }

    /// Output for a sine after half a second.
    fn sine(a: &mut Amplifier, volts: f64, hz: f64) -> Vec<f32> {
        let y: Vec<f32> = (0..36_000)
            .map(|n| a.process((volts * (TAU * hz * f64::from(n) / SR).sin()) as f32))
            .collect();
        y[24_000..].to_vec()
    }

    fn level(x: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &v) in x.iter().enumerate() {
            let w = 1.0 - (TAU * k as f64 / x.len() as f64).cos();
            let (s, c) = (TAU * hz * k as f64 / SR).sin_cos();
            re += w * c * f64::from(v);
            im += w * s * f64::from(v);
        }
        2.0 * re.hypot(im) / x.len() as f64
    }

    /// Everything on the normal channel, heard at the speakers' terminals.
    fn line(volume: f32) -> Amplifier {
        let mut a = amp(|c| {
            (c.normal, c.brilliant) = (volume, 0.0);
        });
        a.speaker.target = 0.0;
        a.speaker.snap();
        a
    }

    #[test]
    fn gives_thirty_watts_where_the_drawing_says() {
        // "12.5 V at 30 watts, quiescent 10 V" at the cathodes of the output valves.
        let mut a = line(1.0);
        assert!((a.power.cathode - 10.0).abs() < 0.7, "{}", a.power.cathode);
        let y = sine(&mut a, 0.024, 1000.0);
        let volts = level(&y, 1000.0) / f64::from(FULL);
        let watts = volts * volts / 2.0 / LOAD_OHM;
        assert!((26.0..36.0).contains(&watts), "{watts} W");
        assert!((a.power.cathode - 12.5).abs() < 1.0, "{}", a.power.cathode);
        // Still nearly a sine there, and hardly more power however hard it is driven.
        let third = level(&y, 3000.0) / level(&y, 1000.0);
        assert!((0.02..0.2).contains(&third), "{third}");
        let y = sine(&mut line(1.0), 0.5, 1000.0);
        assert!(level(&y, 3000.0) / level(&y, 1000.0) > 0.25);
        let rms = y.iter().map(|x| (x / FULL).powi(2)).sum::<f32>() / y.len() as f32;
        assert!((36.0..66.0).contains(&(rms / 1e3)), "{rms}");
    }

    #[test]
    fn push_pull_leaves_out_even_harmonics() {
        let y = sine(&mut line(1.0), 0.01, 1000.0);
        assert!(level(&y, 2000.0) < 0.02 * level(&y, 1000.0));
        assert!(level(&y, 2000.0) < 0.5 * level(&y, 3000.0));
    }

    #[test]
    fn small_signals_follow_the_drawings() {
        // The curves' slopes and the drawings, by hand, against the amplifier in motion.
        let v = curves();
        let size = |[re, im]: [f64; 2]| re.hypot(im);
        let slope = |t: &Table, x: f32| f64::from(t.at(x + 0.1) - t.at(x - 0.1)) / 0.2;
        let mut a = line(0.5);
        a.controls().cut = 0.0;
        a.redraw();
        let mut c = Circuit::default();
        let mut want = Vec::new();
        for hz in [250.0, 1000.0, 4000.0] {
            draw_tone(&mut c, v.tone.ohm, v.input.ohm, &a.controls);
            let first = slope(&v.input.curve, -v.input.cathode) / v.input.ohm;
            let inverter = slope(&v.inverter.curves[0], 0.0) - slope(&v.inverter.curves[1], 0.0);
            let tone = size(c.response(1, &[], hz));
            draw_cut(&mut c, v.inverter.ohm, &a.controls);
            let cut = size(c.response(0, &[], hz)) / v.inverter.ohm;
            draw_speaker(&mut c);
            // With the resistance of four valves of 38 kΩ (data sheet) beside it.
            let load = size(c.response(0, &[4.0 / 38e3], hz));
            want.push(first * tone * inverter * cut * load);
        }
        let got = [250.0, 1000.0, 4000.0].map(|hz| {
            a.reset();
            level(&sine(&mut a, 1e-3, hz), hz)
        });
        // The output valves' slope is the same at all three.
        for k in [0, 2] {
            let off = 20.0 * ((got[k] / got[1]) / (want[k] / want[1])).abs().log10();
            assert!(off.abs() < 0.5, "{k}: {off}");
        }
    }

    #[test]
    fn speakers_answer_as_in_the_makers_data_sheet() {
        // Sound over terminal voltage, without what the open back takes away. In decibels, read
        // from the printed curve.
        let gain = |hz: f64| {
            let [sound, volts] = [1.0, 0.0].map(|share| {
                let mut a = line(0.5);
                a.speaker.target = share;
                a.speaker.snap();
                level(&sine(&mut a, 1e-3, hz), hz)
            });
            // 1 − (1 − BACK_REST) / (1 + i r)
            let (r, take) = (hz / BACK_HZ, 1.0 - f64::from(BACK_REST));
            let back = (1.0 - take + r * r).hypot(r * take) / (1.0 + r * r);
            20.0 * (sound / volts / back).log10()
        };
        let at = gain(400.0);
        for (hz, want) in [
            (200.0, 97.5),
            (1_000.0, 100.3),
            (1_450.0, 95.2),
            (2_000.0, 104.6),
            (3_000.0, 105.5),
            (4_000.0, 105.1),
            (5_000.0, 100.0),
            (6_000.0, 91.2),
            (8_000.0, 83.6),
        ] {
            let off = gain(hz) - at - (want - 99.1);
            assert!(off.abs() < 2.0, "{hz} Hz: {off} dB");
        }
    }

    #[test]
    fn controls_do_what_they_say() {
        let gain = |hz: f64, set: &dyn Fn(&mut Controls)| {
            let mut a = amp(|c| {
                (c.normal, c.brilliant) = (0.0, 0.5);
                set(c);
            });
            20.0 * level(&sine(&mut a, 3e-4, hz), hz).log10()
        };
        assert!(gain(4000.0, &|c| c.treble = 1.0) > gain(4000.0, &|c| c.treble = 0.0) + 10.0);
        assert!(gain(100.0, &|c| c.bass = 1.0) > gain(100.0, &|c| c.bass = 0.0) + 3.0);
        assert!(gain(4000.0, &|c| c.cut = 0.0) > gain(4000.0, &|c| c.cut = 1.0) + 8.0);
        // The normal channel has more low notes than the brilliant one.
        let slope = |set: &dyn Fn(&mut Controls)| gain(100.0, set) - gain(2000.0, set);
        assert!(slope(&|c| (c.normal, c.brilliant) = (0.5, 0.0)) > slope(&|_| ()) + 3.0);
    }

    #[test]
    fn aliases_stay_low() {
        // 3.1 kHz driven hard: below it there is nothing that belongs to it.
        let hz = 3_100.0;
        let mut a = line(0.8);
        let y = sine(&mut a, 0.3, hz);
        let own = level(&y, hz);
        assert!(level(&y, 3.0 * hz) > 0.1 * own);
        for k in 2..200 {
            let f = (hz * f64::from(k)).rem_euclid(SR);
            let f = f.min(SR - f);
            if (100.0..2_900.0).contains(&f) {
                let off = 20.0 * (level(&y, f) / own).log10();
                assert!(off < -50.0, "harmonic {k} at {f} Hz: {off} dB");
            }
        }
    }
}
