//! The small-signal response of the console's preamplifier AO-28 (Hammond organ 08): three
//! channels that meet at the grid of the second stage, computed from the parts in [`model`].

use crate::model::*;

/// A second-order section from an analogue transfer function by the bilinear transform.
#[derive(Clone)]
pub struct Section {
    b: [f64; 3],
    a: [f64; 2],
    s: [f64; 2],
}

/// A polynomial in `s`: constant, first and second order.
type Poly = [f64; 3];

fn mul(x: [f64; 2], y: [f64; 2]) -> Poly {
    [x[0] * y[0], x[0] * y[1] + x[1] * y[0], x[1] * y[1]]
}

fn scale(x: Poly, k: f64) -> Poly {
    x.map(|c| c * k)
}

fn add(x: Poly, y: Poly) -> Poly {
    core::array::from_fn(|i| x[i] + y[i])
}

/// Magnitude of `n/d` at `hz`.
fn gain((n, d): &(Poly, Poly), hz: f64) -> f64 {
    let w = core::f64::consts::TAU * hz;
    let size = |p: &Poly| (p[0] - p[2] * w * w).hypot(p[1] * w);
    size(n) / size(d)
}

impl Section {
    fn new((n, d): &(Poly, Poly), level: f64, sample_rate: f64) -> Self {
        let k = 2.0 * sample_rate;
        let map = |p: &Poly| {
            let (x, y, z) = (p[0], p[1] * k, p[2] * k * k);
            [x + y + z, 2.0 * (x - z), x - y + z]
        };
        let (n, d) = (map(n), map(d));
        Self {
            b: n.map(|x| level * x / d[0]),
            a: [d[1] / d[0], d[2] / d[0]],
            s: [0.0; 2],
        }
    }

    /// First-order high-pass.
    pub fn high_pass(hz: f64, sample_rate: f64) -> Self {
        let w = core::f64::consts::TAU * hz;
        Self::new(&([0.0, 1.0, 0.0], [w, 1.0, 0.0]), 1.0, sample_rate)
    }

    pub fn reset(&mut self) {
        self.s = [0.0; 2];
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let y = self.b[0] * x + self.s[0];
        self.s[0] = self.b[1] * x - self.a[0] * y + self.s[1];
        self.s[1] = self.b[2] * x - self.a[1] * y;
        y as f32
    }
}

/// First stage: shunt feedback through `r` beside `rs` + `cs`, driven by the matching transformer.
fn first(r: f64, rs: f64, cs: f64) -> (Poly, Poly) {
    // Zf = r (1 + s rs cs) / (1 + s (r + rs) cs)
    let (zero, pole) = ([1.0, rs * cs], [1.0, (r + rs) * cs]);
    let ratio = PRE_SOURCE / r;
    let grid = [1.0 + PRE_SOURCE / PRE_GRID, PRE_SOURCE * PRE_INPUT_C];
    let d = add(
        scale(mul(pole, [1.0, 0.0]), ratio * (1.0 + 1.0 / PRE_LOOP)),
        scale(mul(zero, grid), 1.0 / PRE_LOOP),
    );
    (mul(zero, [1.0, 0.0]), d)
}

/// Second stage: charge from `c` behind `r` into the feedback capacitor.
fn second(r: f64, c: f64) -> (Poly, Poly) {
    // Both numerator and denominator multiplied by s.
    let q = PRE_FEEDBACK_C;
    let a = PRE_SECOND_GAIN;
    let d = [
        1.0 / (a * PRE_SECOND_GRID * c),
        q / c + (1.0 + q / c + r / PRE_SECOND_GRID) / a,
        r * q * (1.0 + 1.0 / a),
    ];
    ([0.0, 1.0, 0.0], d)
}

/// The percussion's coupling network, from the output transformer to the second stage.
fn percussion() -> (Poly, Poly) {
    let [r62, r63] = PERCUSSION_R;
    let [c32, c33, c34, c35] = PERCUSSION_C;
    let n = mul([1.0 / r62, c32], [0.0, c34]);
    let mut d = mul([1.0 / r62, c32 + c33 + c34], [1.0 / r63, c34 + c35]);
    d[2] -= c34 * c34;
    (n, d)
}

/// The preamplifier up to the expression pedal. Each manual channel has unity gain at
/// [`PRE_REFERENCE_HZ`]: the factory selects resistors that balance them.
pub struct Preamp {
    dry: [Section; 2],
    line_stage: Section,
    from_scanner: Section,
    percussion: Section,
}

fn channels() -> [(Poly, Poly); 5] {
    let [r9, r10] = PRE_MIX_R;
    [
        first(PRE_DRY.0, PRE_DRY.1, PRE_DRY.2),
        second(r9 * r10 / (r9 + r10), PRE_MIX_C),
        first(PRE_VIBRATO.0, PRE_VIBRATO.1, PRE_VIBRATO.2),
        // The scanner's plates couple like the capacitor of the dry channel, without its resistor.
        second(0.0, PRE_MIX_C),
        percussion(),
    ]
}

impl Preamp {
    pub fn new(sample_rate: f64) -> Self {
        let c = channels();
        let section = |f: &(Poly, Poly), hz: f64, level: f64| {
            Section::new(f, level / gain(f, hz), sample_rate)
        };
        let unity = |f: &(Poly, Poly)| section(f, PRE_REFERENCE_HZ, 1.0);
        // A drawbar at 8 and the percussion are compared at 500 Hz.
        let drawbar = c[..2]
            .iter()
            .map(|f| gain(f, 500.0) / gain(f, PRE_REFERENCE_HZ))
            .product();
        Self {
            dry: [unity(&c[0]), unity(&c[1])],
            line_stage: unity(&c[2]),
            from_scanner: unity(&c[3]),
            percussion: section(&c[4], 500.0, drawbar),
        }
    }

    pub fn reset(&mut self) {
        self.dry.iter_mut().for_each(Section::reset);
        self.line_stage.reset();
        self.from_scanner.reset();
        self.percussion.reset();
    }

    /// Into the vibrato line.
    #[inline]
    pub fn line_input(&mut self, x: f32) -> f32 {
        self.line_stage.process(x)
    }

    /// The sum of the three channels after the second stage.
    #[inline]
    pub fn mix(&mut self, dry: f32, scanner: f32, percussion: f32) -> f32 {
        let [one, two] = &mut self.dry;
        two.process(one.process(dry))
            + self.from_scanner.process(scanner)
            + self.percussion.process(percussion)
    }
}

/// Gain in decibels of the channel without vibrato, relative to [`PRE_REFERENCE_HZ`].
#[cfg(test)]
pub fn dry_db(hz: f64) -> f64 {
    let at = |hz| channels()[..2].iter().map(|f| gain(f, hz)).product::<f64>();
    20.0 * (at(hz) / at(PRE_REFERENCE_HZ)).log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::TAU;

    #[test]
    fn stage_gains_are_those_on_the_schematic() {
        // "GAIN = 27 @ 130 CPS" and "GAIN = 30 @ 130 CPS": one source resistance explains both.
        let c = channels();
        assert!(
            (gain(&c[0], 130.0) - 27.0).abs() < 1.0,
            "{}",
            gain(&c[0], 130.0)
        );
        assert!(
            (gain(&c[2], 130.0) - 30.0).abs() < 1.0,
            "{}",
            gain(&c[2], 130.0)
        );
    }

    /// Service manual, Table V, in volts, for wheels 1 to 91. Number 23 is illegible in both scans
    /// and read as 15.
    const TABLE_V: [f64; 91] = [
        9.8, 11., 11.5, 12., 13., 14., 15., 15., 16., 15., 16., 13., 14.5, 15., 14., 15., 14., 15.,
        15., 16., 15., 13., 15., 14., 11.5, 12., 10., 11., 10., 10., 11., 8.5, 10., 9., 10., 8.,
        9.5, 10., 9., 10., 8., 9., 9., 2.5, 2.7, 2., 2.5, 2., 2.25, 3., 1.5, 2., 1.8, 1.8, 1.8,
        1.8, 2., 1., 1.8, 1.5, 3., 3., 2., 2.5, 2.2, 3., 1.2, 1.6, 2., 1.6, 2., 1.4, 1.4, 1.2, 1.,
        1.2, 1., 1.2, 0.8, 0.6, 0.7, 0.4, 0.6, 0.5, 0.7, 0.5, 0.3, 0.4, 0.2, 0.5, 0.25,
    ];

    #[test]
    fn wheels_and_preamp_give_the_factory_voltages() {
        // Per range, up to its unknown level: see `wheel_db`.
        for (range, rms) in [(1..=43u8, 1.2), (61..=91, 2.2)] {
            let gaps: Vec<f64> = range
                .map(|w| {
                    let table = 20.0 * TABLE_V[usize::from(w) - 1].log10();
                    table - f64::from(wheel_db(w)) - dry_db(wheel_hz(w))
                })
                .collect();
            let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
            let off = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
            assert!(off.sqrt() < rms, "{}", off.sqrt());
        }
    }

    #[test]
    fn sections_follow_the_circuit_at_every_rate() {
        for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for f in channels() {
                for hz in [40.0, 130.0, 500.0, 2_000.0, 4_000.0] {
                    let mut section = Section::new(&f, 1.0 / gain(&f, hz), sr);
                    let (mut re, mut im) = (0.0, 0.0);
                    let settle = (0.5 * sr) as usize;
                    let count = (sr / 10.0) as usize; // whole periods
                    for n in 0..settle + count {
                        let p = TAU * hz * n as f64 / sr;
                        let y = f64::from(section.process(p.sin() as f32));
                        if n >= settle {
                            re += y * p.sin();
                            im += y * p.cos();
                        }
                    }
                    let level = 2.0 * f64::hypot(re, im) / count as f64;
                    // The bilinear transform compresses the top: 0.35 dB at 4 kHz and 44.1 kHz.
                    assert!((20.0 * level.log10()).abs() < 0.4, "{sr} {hz}: {level}");
                }
            }
        }
    }
}
