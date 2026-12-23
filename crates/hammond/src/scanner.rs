//! Vibrato and chorus (Hammond organ 07): the LC line as a circuit, read by a rotating
//! capacitive scanner.
//!
//! The line is a ladder of series inductors and shunt capacitors, driven and terminated by its
//! characteristic resistance. Voltages and currents are stepped alternately (leapfrog), which
//! conserves the lossless ladder's energy and is stable while the time step is shorter than one
//! section's delay (44.7 µs, so above 22.4 kHz; below, it is stepped twice per sample). An input
//! sample counts for the middle of its step, so the line runs half a sample ahead.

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
    fn parts(self) -> (usize, f32) {
        match self {
            Self::V1 => (0, 0.0),
            Self::V2 => (1, 0.0),
            Self::V3 => (2, 0.0),
            Self::C1 => (0, 0.5),
            Self::C2 => (1, 0.5),
            Self::C3 => (2, 0.5),
        }
    }
}

const NODES: usize = LINE_SECTIONS + 1;

/// The LC ladder. Currents are scaled by the characteristic resistance.
#[derive(Clone)]
pub struct Line {
    v: [f32; NODES],
    i: [f32; LINE_SECTIONS],
    step: f32,
    substeps: usize,
}

impl Line {
    pub fn new(sample_rate: f64) -> Self {
        let step = 1.0 / (sample_rate * LINE_SECTION_S);
        let substeps = (step / 0.75).ceil() as usize;
        Self {
            v: [0.0; NODES],
            i: [0.0; LINE_SECTIONS],
            step: (step / substeps as f64) as f32,
            substeps,
        }
    }

    pub fn reset(&mut self) {
        self.v = [0.0; NODES];
        self.i = [0.0; LINE_SECTIONS];
    }

    /// One sample; the node voltages are scaled so that a low frequency passes at 1.
    #[inline]
    pub fn process(&mut self, input: f32) -> &[f32; NODES] {
        let a = self.step;
        for _ in 0..self.substeps {
            for k in 0..LINE_SECTIONS {
                self.i[k] += a * (self.v[k] - self.v[k + 1]);
            }
            for k in 1..LINE_SECTIONS {
                self.v[k] += a * (self.i[k - 1] - self.i[k]);
            }
            // Half capacitors at the ends, with the source and the termination (trapezoidal).
            let (first, last) = (self.v[0], self.v[NODES - 1]);
            self.v[0] = (first * (1.0 - a) + 2.0 * a * (2.0 * input - self.i[0])) / (1.0 + a);
            self.v[NODES - 1] =
                (last * (1.0 - a) + 2.0 * a * self.i[LINE_SECTIONS - 1]) / (1.0 + a);
        }
        &self.v
    }
}

pub struct Scanner {
    line: Line,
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
    }

    /// Voltage at the rotor: it passes 16 plates per turn, wired up the line and back down, and
    /// fades from one to the next.
    #[inline]
    fn read(v: &[f32; NODES], kind: Vibrato, phase: f64, dry: f32) -> f32 {
        let (depth, mix) = kind.parts();
        let place = phase * 16.0;
        let plate = place as usize;
        let across = (place - plate as f64) as f32;
        let tap = |plate: usize| {
            let p = plate % 16;
            v[usize::from(LINE_TAPS[depth][if p <= 8 { p } else { 16 - p }])]
        };
        let scanned = tap(plate) * (1.0 - across) + tap(plate + 1) * across;
        scanned * (1.0 - mix) + dry * mix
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
        }
        let v = self.line.process(input);
        let mut out = Self::read(v, self.kind, self.phase, input);
        if self.fade > 0.0 {
            out += self.fade * (Self::read(v, self.from, self.phase, input) - out);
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

    /// The circuit solved in the frequency domain, from the terminated end back to the source:
    /// independent of the time stepping.
    fn exact(hz: f64) -> [C; NODES] {
        let x = TAU * hz * LINE_SECTION_S;
        let mut v = [(0.0, 0.0); NODES];
        v[NODES - 1] = (1.0, 0.0);
        let mut i = mul((1.0, x / 2.0), v[NODES - 1]);
        for k in (0..LINE_SECTIONS).rev() {
            v[k] = add(v[k + 1], mul((0.0, x), i));
            let c = if k == 0 { x / 2.0 } else { x };
            i = add(i, mul((0.0, c), v[k]));
        }
        let source = add(v[0], i);
        v.map(|n| mul((2.0, 0.0), div(n, source)))
    }

    #[test]
    fn line_matches_the_circuit() {
        for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for hz in [100.0, 500.0, 1_000.0, 2_000.0, 3_000.0] {
                // Phase per section of the ladder, sin(k/2) = ωT/2, against its stepped form,
                // sin(k/2) = sin(ωΔ/2)·T/Δ, over the whole line.
                let half = TAU * hz * LINE_SECTION_S / 2.0;
                let step = TAU * hz / sr / 2.0;
                let stepped = step.sin() * half / step;
                let dispersion = 2.0 * (half.asin() - stepped.asin()) * LINE_SECTIONS as f64;
                let mut line = Line::new(sr);
                let mut sum = [(0.0, 0.0); NODES];
                let (skip, count) = ((sr * 0.05) as usize, (sr * 0.1) as usize);
                for n in 0..skip + count {
                    let p = TAU * hz * n as f64 / sr;
                    let v = line.process(p.sin() as f32);
                    if n >= skip {
                        for (s, v) in sum.iter_mut().zip(v) {
                            // e^{−jp}·j: a sine of phase 0 gives a real sum
                            *s = add(*s, (f64::from(*v) * p.sin(), f64::from(*v) * p.cos()));
                        }
                    }
                }
                for (node, (got, want)) in sum.iter().zip(exact(hz)).enumerate() {
                    let ahead = TAU * hz * 0.5 / sr;
                    let want = mul(want, (ahead.cos(), ahead.sin()));
                    let got = (got.0 * 2.0 / count as f64, got.1 * 2.0 / count as f64);
                    let gap = (got.0 - want.0).hypot(got.1 - want.1);
                    assert!(
                        gap < 0.03 + dispersion,
                        "{sr} Hz, tone {hz} Hz, node {node}: {got:?} {want:?}"
                    );
                    let level = 20.0 * (got.0.hypot(got.1) / want.0.hypot(want.1)).log10();
                    // The time step's dispersion grows towards the line's 7.1 kHz cutoff.
                    let limit = if hz < 2_500.0 { 0.1 } else { 0.25 };
                    assert!(level.abs() < limit, "{sr} {hz} {node}: {level} dB");
                }
            }
        }
    }

    #[test]
    fn line_rings_down_at_every_rate() {
        for sr in [22_050.0, 32_000.0, 44_100.0, 48_000.0, 88_200.0, 192_000.0] {
            let mut line = Line::new(sr);
            line.process(1.0);
            for _ in 0..(sr as usize) {
                let v = line.process(0.0);
                assert!(v.iter().all(|x| x.abs() < 2.0));
            }
            assert!(line.v.iter().all(|x| x.abs() < 1e-4), "{sr}");
        }
    }
}
