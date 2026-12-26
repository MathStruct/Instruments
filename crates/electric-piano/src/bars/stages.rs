//! The linear stages after the sum of all keys: first-order filters as the circuit has them.

use crate::model_file::{Stage, StageKind};

use super::mode::mean;

/// One pole, exact for an input that runs along the cubic through its last four samples. The
/// bilinear transform would bend the response by 0.3 dB at 10 kHz.
#[derive(Debug, Clone)]
struct OnePole {
    kind: StageKind,
    pole: f64,
    taps: [f64; 4],
    past: [f64; 3],
    out: f64,
}

impl OnePole {
    fn new(stage: &Stage, rate: f64) -> Self {
        const PARTS: usize = 16;
        let a = core::f64::consts::TAU * stage.corner_hz / rate;
        let mut taps = [0.0; 4];
        for part in 0..PARTS {
            // `s` samples ago, weighted by what the pole leaves of it.
            let share = mean(|x| {
                let s = (part as f64 + x) / PARTS as f64;
                let g = a * (-a * s).exp();
                [
                    g * (1.0 - s) * (2.0 - s) * (3.0 - s) / 6.0,
                    g * s * (2.0 - s) * (3.0 - s) / 2.0,
                    -g * s * (1.0 - s) * (3.0 - s) / 2.0,
                    g * s * (1.0 - s) * (2.0 - s) / 6.0,
                ]
            });
            for (t, x) in taps.iter_mut().zip(share) {
                *t += x / PARTS as f64;
            }
        }
        Self {
            kind: stage.kind,
            pole: (-a).exp(),
            taps,
            past: [0.0; 3],
            out: 0.0,
        }
    }

    fn next(&mut self, x: f64) -> f64 {
        let [a, b, c] = self.past;
        let t = &self.taps;
        self.out = self.pole * self.out + t[0] * x + t[1] * a + t[2] * b + t[3] * c;
        self.past = [x, a, b];
        match self.kind {
            StageKind::OnePoleLowpass => self.out,
            StageKind::OnePoleHighpass => x - self.out,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Chain {
    poles: Vec<OnePole>,
    /// Samples until an impulse has died away (below 1e-8).
    pub tail: u64,
}

impl Chain {
    pub fn new(stages: &[Stage], rate: f64) -> Self {
        let decay = |s: &Stage| 1e8_f64.ln() * rate / (core::f64::consts::TAU * s.corner_hz);
        Self {
            poles: stages.iter().map(|s| OnePole::new(s, rate)).collect(),
            tail: stages.iter().map(decay).sum::<f64>().ceil() as u64 + 4,
        }
    }

    pub fn clear(&mut self) {
        for p in &mut self.poles {
            p.past = [0.0; 3];
            p.out = 0.0;
        }
    }

    pub fn process(&mut self, block: &mut [f32]) {
        for p in &mut self.poles {
            for x in block.iter_mut() {
                *x = p.next(f64::from(*x)) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::TAU;

    #[test]
    fn stages_respond_as_the_circuit() {
        let rate = 96_000.0;
        for corner_hz in [1050.0, 2270.0, 30_000.0] {
            for kind in [StageKind::OnePoleLowpass, StageKind::OnePoleHighpass] {
                for hz in [50.0, 1000.0, 5000.0, 10_000.0, 15_000.0] {
                    let mut chain = Chain::new(&[Stage { kind, corner_hz }], rate);
                    // Response by correlation over whole periods, after the start has died away.
                    let (mut re, mut im) = (0.0, 0.0);
                    for i in 0..19_200 {
                        let (sin, cos) = (TAU * hz * f64::from(i) / rate).sin_cos();
                        let mut y = [sin as f32];
                        chain.process(&mut y);
                        if i >= 9600 {
                            re += f64::from(y[0]) * sin / 4800.0;
                            im += f64::from(y[0]) * cos / 4800.0;
                        }
                    }
                    let r = hz / corner_hz;
                    let low = [1.0 / (1.0 + r * r), -r / (1.0 + r * r)];
                    let e = match kind {
                        StageKind::OnePoleLowpass => low,
                        StageKind::OnePoleHighpass => [1.0 - low[0], -low[1]],
                    };
                    let off = (re - e[0]).hypot(im - e[1]);
                    // Of the input; grows with the fourth power of the frequency.
                    let bound = 2e-5 + 0.03 * (hz / 15_000.0).powi(4) * low[0].hypot(low[1]);
                    assert!(
                        off < bound,
                        "{kind:?} {corner_hz}, {hz} Hz: off by {off:.1e}"
                    );
                }
            }
        }
    }
}
