//! Vibrato and chorus (Hammond organ 07): the LC line as a circuit, read by a rotating
//! capacitive scanner.
//!
//! The circuit is the published one ([`crate::model`]): a voltage source drives 18 series
//! inductors with shunt capacitors; the first six taps are voltage dividers. For chorus, a resistor
//! in the line's return lifts all taps by part of the dry signal. Voltages and currents are stepped
//! alternately (leapfrog) at 88.2 kHz or more, which moves the 7.1 kHz edge of the line by at most
//! 1.3 %.

use crate::Smooth;
use crate::model::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vibrato {
    V1,
    V2,
    V3,
    C1,
    C2,
    C3,
}

impl Vibrato {
    /// Depth, and whether it is a chorus.
    fn parts(self) -> (usize, bool) {
        match self {
            Self::V1 => (0, false),
            Self::V2 => (1, false),
            Self::V3 => (2, false),
            Self::C1 => (0, true),
            Self::C2 => (1, true),
            Self::C3 => (2, true),
        }
    }
}

const NODES: usize = LINE_SECTIONS + 1;

/// The LC ladder. Voltages are against its return rail, currents scaled by √(L/C).
#[derive(Clone)]
pub struct Line {
    /// Node voltages; the first is the source's.
    v: [f32; NODES],
    i: [f32; LINE_SECTIONS],
    step: f32,
    substeps: usize,
    /// Per node: factor of the old voltage and of the current into it.
    keep: [f32; NODES],
    charge: [f32; NODES],
    divider: [f32; NODES],
    /// √(L/C) over the first divider's resistance.
    first_load: f32,
    /// √(L/C)-scaled chorus resistance in parallel with the first divider.
    chorus: f32,
    before: f32,
}

impl Line {
    pub fn new(sample_rate: f64) -> Self {
        let (unit, section) = ((LINE_L / LINE_C).sqrt(), (LINE_L * LINE_C).sqrt());
        let step = 1.0 / (sample_rate * section);
        // The last, smaller capacitor makes 0.86 the stability limit; accuracy asks for less.
        let substeps = (step / 0.26).ceil() as usize;
        let step = step / substeps as f64;
        let (mut keep, mut charge, mut divider) = ([0.0; NODES], [0.0; NODES], [1.0; NODES]);
        for node in 0..NODES {
            let c = if node == NODES - 1 {
                LINE_C_END
            } else {
                LINE_C
            };
            let load = match LINE_DIVIDERS.get(node) {
                Some((up, down)) => {
                    divider[node] = (down / (up + down)) as f32;
                    1.0 / (up + down)
                }
                None if node == NODES - 1 => 1.0 / LINE_R_END,
                None => 0.0,
            };
            let into = step * LINE_C / c;
            let half = 0.5 * into * unit * load; // trapezoidal
            keep[node] = ((1.0 - half) / (1.0 + half)) as f32;
            charge[node] = (into / (1.0 + half)) as f32;
        }
        let first = LINE_DIVIDERS[0].0 + LINE_DIVIDERS[0].1;
        Self {
            v: [0.0; NODES],
            i: [0.0; LINE_SECTIONS],
            step: step as f32,
            substeps,
            keep,
            charge,
            divider,
            first_load: (unit / first) as f32,
            chorus: (LINE_R_CHORUS / unit / (1.0 + LINE_R_CHORUS / first)) as f32,
            before: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.v = [0.0; NODES];
        self.i = [0.0; LINE_SECTIONS];
        self.before = 0.0;
    }

    /// One sample. `open` is the chorus switch, `0.0` closed (vibrato) to `1.0` open. Returns the
    /// tap voltages against ground.
    #[inline]
    pub fn process(&mut self, input: f32, open: f32) -> [f32; NODES] {
        let a = self.step;
        let r = self.chorus * open;
        let mut taps = [0.0; NODES];
        for sub in 1..=self.substeps {
            let part = sub as f32 / self.substeps as f32;
            let x = self.before + (input - self.before) * part;
            // The source's current through the chorus resistor, with the first inductor's current
            // at the middle of its step.
            let change = a * (x * (1.0 - r * self.first_load) - r * self.i[0] - self.v[1])
                / (1.0 + 0.5 * a * r);
            let lift = r * (x * self.first_load + self.i[0] + 0.5 * change);
            self.v[0] = x - lift;
            if sub == self.substeps {
                for ((tap, v), d) in taps.iter_mut().zip(&self.v).zip(&self.divider) {
                    *tap = lift + v * d;
                }
            }
            for k in 0..LINE_SECTIONS {
                self.i[k] += a * (self.v[k] - self.v[k + 1]);
            }
            for k in 1..LINE_SECTIONS {
                self.v[k] = self.v[k] * self.keep[k] + self.charge[k] * (self.i[k - 1] - self.i[k]);
            }
            let end = NODES - 1;
            self.v[end] = self.v[end] * self.keep[end] + self.charge[end] * self.i[end - 1];
        }
        self.before = input;
        taps
    }
}

pub struct Scanner {
    line: Line,
    open: Smooth,
    sample_rate: f64,
    phase: f64,
    rate: f64,
    kind: Vibrato,
    /// Fades from the previous setting, 1 → 0.
    fade: f32,
    from: Vibrato,
    next: Option<Vibrato>,
    fade_step: f32,
}

impl Scanner {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            line: Line::new(sample_rate),
            open: Smooth::new(1.0, 0.002, sample_rate),
            sample_rate,
            phase: 0.0,
            rate: SCANNER_HZ / sample_rate,
            kind: Vibrato::C3,
            from: Vibrato::C3,
            next: None,
            fade: 0.0,
            fade_step: (1.0 / (0.005 * sample_rate)) as f32,
        }
    }

    /// The scanner is geared to the generator's shaft.
    pub fn set_speed(&mut self, ratio: f64) {
        self.rate = SCANNER_HZ * ratio / self.sample_rate;
    }

    pub fn set_kind(&mut self, kind: Vibrato) {
        self.next = Some(kind);
    }

    pub fn reset(&mut self) {
        self.line.reset();
        self.phase = 0.0;
        self.kind = self.next.take().unwrap_or(self.kind);
        self.fade = 0.0;
        self.open.target = f32::from(u8::from(self.kind.parts().1));
        self.open.snap();
    }

    /// Voltage at the rotor: it passes 16 plates per turn, wired up the line and back down, and
    /// fades from one to the next.
    #[inline]
    fn read(v: &[f32; NODES], kind: Vibrato, phase: f64) -> f32 {
        let (depth, _) = kind.parts();
        let place = phase * 16.0;
        let plate = place as usize;
        let across = (place - plate as f64) as f32;
        let tap = |plate: usize| {
            let p = plate % 16;
            v[usize::from(LINE_TAPS[depth][if p <= 8 { p } else { 16 - p }])]
        };
        tap(plate) * (1.0 - across) + tap(plate + 1) * across
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        if self.fade <= 0.0
            && let Some(kind) = self.next.take()
            && kind != self.kind
        {
            self.from = self.kind;
            self.kind = kind;
            self.fade = 1.0;
            self.open.target = f32::from(u8::from(kind.parts().1));
        }
        let v = self.line.process(input, self.open.next());
        let mut out = Self::read(&v, self.kind, self.phase);
        if self.fade > 0.0 {
            out += self.fade * (Self::read(&v, self.from, self.phase) - out);
            self.fade -= self.fade_step;
        }
        self.phase += self.rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{gap, golden};
    use core::f64::consts::TAU;

    type C = (f64, f64);
    fn mul(a: C, b: C) -> C {
        (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
    }
    fn add(a: C, b: C) -> C {
        (a.0 + b.0, a.1 + b.1)
    }
    fn div(a: C, b: C) -> C {
        let m = b.0 * b.0 + b.1 * b.1;
        let p = mul(a, (b.0, -b.1));
        (p.0 / m, p.1 / m)
    }

    /// The tap voltages of the circuit solved in the frequency domain, from the terminated end
    /// back to the source, in ohms and volts: independent of the time stepping.
    fn exact(hz: f64, chorus: bool) -> [C; NODES] {
        let w = TAU * hz;
        let mut v = [(0.0, 0.0); NODES];
        v[NODES - 1] = (1.0, 0.0);
        let mut i = (1.0 / LINE_R_END, w * LINE_C_END);
        for k in (0..LINE_SECTIONS).rev() {
            v[k] = add(v[k + 1], mul((0.0, w * LINE_L), i));
            let load = LINE_DIVIDERS
                .get(k)
                .map_or(0.0, |(up, down)| 1.0 / (up + down));
            let c = if k == 0 { 0.0 } else { w * LINE_C };
            i = add(i, mul((load, c), v[k]));
        }
        let lift = mul((if chorus { LINE_R_CHORUS } else { 0.0 }, 0.0), i);
        let source = add(v[0], lift);
        core::array::from_fn(|k| {
            let d = LINE_DIVIDERS
                .get(k)
                .map_or(1.0, |(up, down)| down / (up + down));
            div(add(lift, mul((d, 0.0), v[k])), source)
        })
    }

    #[test]
    fn line_matches_the_circuit() {
        for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for (hz, chorus) in [100.0, 500.0, 1_000.0, 2_000.0, 3_000.0, 5_000.0]
                .into_iter()
                .flat_map(|hz| [(hz, false), (hz, true)])
            {
                let mut line = Line::new(sr);
                let mut sum = [(0.0, 0.0); NODES];
                let (skip, count) = ((sr * 0.05) as usize, (sr * 0.1) as usize);
                for n in 0..skip + count {
                    let p = TAU * hz * n as f64 / sr;
                    let v = line.process(p.sin() as f32, f32::from(u8::from(chorus)));
                    if n >= skip {
                        for (s, v) in sum.iter_mut().zip(v) {
                            *s = add(*s, (f64::from(v) * p.sin(), f64::from(v) * p.cos()));
                        }
                    }
                }
                // The leapfrog step shows the circuit's response at a slightly lower frequency.
                let half = core::f64::consts::PI * hz / (sr * line.substeps as f64);
                let seen = hz * half.sin() / half;
                assert!(seen > 0.994 * hz);
                for (got, want) in sum.iter().zip(exact(seen, chorus)) {
                    let got = (got.0 * 2.0 / count as f64, got.1 * 2.0 / count as f64);
                    let gap = (got.0 - want.0).hypot(got.1 - want.1);
                    assert!(gap < 9.04, "{sr} {hz} {chorus}: {gap}");
                }
            }
        }
    }

    /// The turning scanner on the line, against nodal analysis in Julia.
    #[test]
    fn vibrato_matches_the_reference() {
        let sr = 48_000.0;
        let (hz, _) = golden("vibrato.hz", 1);
        let (times, _) = golden("vibrato.times", 1);
        let (waves, _) = golden("vibrato.wave", 2);
        let mut waves = waves.chunks(times.len());
        use Vibrato::*;
        for kind in [V1, V2, V3, C1, C2, C3] {
            for &hz in &hz {
                let mut s = Scanner::new(sr);
                s.set_kind(kind);
                s.reset();
                let out: Vec<f64> = (0..=times[times.len() - 1] as usize)
                    .map(|n| s.process((TAU * hz * n as f64 / sr).sin() as f32).into())
                    .collect();
                let got: Vec<f64> = times.iter().map(|&n| out[n as usize]).collect();
                let gap = gap(&got, waves.next().unwrap());
                assert!(gap < 0.025, "{kind:?} {hz}: {gap}");
            }
        }
    }

    /// Figures the paper gives beside the component values.
    #[test]
    fn line_has_the_published_divider_gains_and_edge() {
        let line = Line::new(48_000.0);
        for (gain, want) in line
            .divider
            .iter()
            .zip([-2.9, -2.8, -2.0, -1.5, -0.83, -0.56, 0.0])
        {
            assert!((20.0 * gain.log10() - want).abs() < 0.06, "{gain} {want}");
        }
        for sr in [44_100.0, 48_000.0] {
            let level = |hz: f64| {
                let mut line = Line::new(sr);
                let mut peak = 0.0f32;
                for n in 0..sr as usize / 2 {
                    let v = line.process((TAU * hz * n as f64 / sr).sin() as f32, 0.0);
                    if n > sr as usize / 4 {
                        peak = peak.max(v[NODES - 1].abs());
                    }
                }
                20.0 * peak.log10()
            };
            // Edge at 7075 Hz.
            assert!(level(6_800.0) > -12.0, "{}", level(6_800.0));
            assert!(level(7_400.0) < -30.0, "{}", level(7_400.0));
        }
    }

    #[test]
    fn line_rings_down_at_every_rate() {
        for sr in [22_050.0, 32_000.0, 44_100.0, 48_000.0, 88_200.0, 192_000.0] {
            for open in [0.0, 0.5, 1.0] {
                let mut line = Line::new(sr);
                line.process(1.0, open);
                for _ in 0..(sr as usize) {
                    let v = line.process(0.0, open);
                    assert!(v.iter().all(|x| x.abs() < 2.0));
                }
                assert!(line.v.iter().all(|x| x.abs() < 1e-4), "{sr}");
            }
        }
    }
}
