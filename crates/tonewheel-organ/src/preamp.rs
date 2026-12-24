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

    /// The tone control at its darkest.
    pub fn dark(sample_rate: f64) -> Self {
        Self::new(&tone(), 1.0, sample_rate)
    }

    /// Takes over the coefficients of `other` and keeps the signal.
    fn retune(&mut self, other: Self) {
        self.b = other.b;
        self.a = other.a;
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

/// First stage: shunt feedback through `r` beside `rs` + `cs`, driven from
/// `source` ohms, the matching transformer.
fn first((r, rs, cs): (f64, f64, f64), source: f64) -> (Poly, Poly) {
    // Zf = r (1 + s rs cs) / (1 + s (r + rs) cs)
    let (zero, pole) = ([1.0, rs * cs], [1.0, (r + rs) * cs]);
    let ratio = source / r;
    let grid = [1.0 + source / PRE_GRID, source * PRE_INPUT_C];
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

/// The tone control at its darkest. Every other position lies on a line between this and no change.
fn tone() -> (Poly, Poly) {
    (
        [1.0, TONE_R * TONE_C, 0.0],
        [1.0, (TONE_POT + TONE_R) * TONE_C, 0.0],
    )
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
    sample_rate: f64,
}

fn channels(source: f64) -> [(Poly, Poly); 5] {
    let [r9, r10] = PRE_MIX_R;
    [
        first(PRE_DRY, source),
        second(r9 * r10 / (r9 + r10), PRE_MIX_C),
        first(PRE_VIBRATO, source),
        // The scanner's plates couple like the capacitor of the dry channel, without its resistor.
        second(0.0, PRE_MIX_C),
        percussion(),
    ]
}

impl Preamp {
    pub fn new(sample_rate: f64) -> Self {
        Self::fed_from(PRE_SOURCE, sample_rate)
    }

    fn fed_from(source: f64, sample_rate: f64) -> Self {
        let c = channels(source);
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
            sample_rate,
        }
    }

    /// Resistance in ohms from which the first stage is fed.
    pub fn set_source(&mut self, ohm: f64) {
        let new = Self::fed_from(ohm, self.sample_rate);
        let [one, two] = new.dry;
        self.dry[0].retune(one);
        self.dry[1].retune(two);
        self.line_stage.retune(new.line_stage);
        self.from_scanner.retune(new.from_scanner);
        self.percussion.retune(new.percussion);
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
    let at = |hz| {
        channels(PRE_SOURCE)[..2]
            .iter()
            .map(|f| gain(f, hz))
            .product::<f64>()
    };
    20.0 * (at(hz) / at(PRE_REFERENCE_HZ)).log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::golden;
    use core::f64::consts::TAU;

    /// Every channel's gain and phase at 48 kHz, against nodal analysis of the parts in Julia.
    #[test]
    fn channels_match_the_reference() {
        let sr = 48_000.0;
        let (hz, count) = golden("preamp.hz", 1);
        let (gains, _) = golden("preamp.gain", 3);
        let channels: [fn(&mut Preamp, f32) -> f32; 4] = [
            |p, x| p.mix(x, 0.0, 0.0),
            Preamp::line_input,
            |p, x| p.mix(0.0, x, 0.0),
            |p, x| p.mix(0.0, 0.0, x),
        ];
        for channel in 0..5 {
            let (mut preamp, mut dark) = (Preamp::new(sr), Section::dark(sr));
            let out: Vec<f64> = (0..48_000)
                .map(|n| {
                    let x = f32::from(u8::from(n == 0));
                    f64::from(match channels.get(channel) {
                        Some(channel) => channel(&mut preamp, x),
                        None => dark.process(x),
                    })
                })
                .collect();
            for (k, hz) in hz.iter().enumerate() {
                let want = &gains[2 * (channel * count + k)..][..2];
                let mut got = [0.0; 2];
                for (n, x) in out.iter().enumerate() {
                    let (s, c) = (TAU * hz * n as f64 / sr).sin_cos();
                    got[0] += x * c;
                    got[1] -= x * s;
                }
                let gap = (got[0] - want[0]).hypot(got[1] - want[1]) / want[0].hypot(want[1]);
                // The bilinear transform bends the frequencies more, the higher they are.
                let bound = 1e-4 + 1.4e-3 * (hz / 1e3).powi(2);
                assert!(gap < bound, "channel {channel}, {hz} Hz: {gap}");
            }
        }
    }

    #[test]
    fn stage_gains_are_those_on_the_schematic() {
        // "GAIN = 27 @ 130 CPS" and "GAIN = 30 @ 130 CPS": one source resistance explains both.
        let c = channels(PRE_SOURCE);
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

    /// Service manual, Table V, in volts, for wheels 1 to 43 (above, the busbar loads the
    /// generator's filters). Number 23 is illegible in both scans and read as 15.
    const TABLE_V: [f64; 43] = [
        9.8, 11., 11.5, 12., 13., 14., 15., 15., 16., 15., 16., 13., 14.5, 15., 14., 15., 14., 15.,
        15., 16., 15., 13., 15., 14., 11.5, 12., 10., 11., 10., 10., 11., 8.5, 10., 9., 10., 8.,
        9.5, 10., 9., 10., 8., 9., 9.,
    ];

    #[test]
    fn low_wheels_and_preamp_give_the_factory_voltages() {
        // Up to the unknown level of the whole table.
        let gaps: Vec<f64> = (1..=43u8)
            .map(|w| {
                let table = 20.0 * TABLE_V[usize::from(w) - 1].log10();
                table - f64::from(wheel_db(w)) - dry_db(wheel_hz(w))
            })
            .collect();
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        let off = rms(gaps.iter().map(|g| g - mean));
        assert!(off < 1.3, "{off}");
    }

    #[test]
    fn wheels_wires_and_preamp_give_the_levels_through_the_keys() {
        // Output through keys and drawbars, tone control full, in decibels against wheels 25–36
        // (tables collected by K. Zissis, published by C. Meyer): the factory's curve and a C-3 of
        // 1973, both corrected from the tone control's middle position, a C-3 of 1959 and an
        // RT-3 of 1960 with its old capacitors. First and last wheel of each group.
        const TABLE: [(u8, u8, [f64; 4]); 11] = [
            (13, 16, [-4.8, -4.7, -4.8, -3.4]),
            (17, 24, [-1.4, -2.0, -2.0, -1.7]),
            (37, 43, [-3.9, -0.8, -0.2, -0.9]),
            (44, 48, [-5.0, -0.7, -2.4, -2.3]),
            (49, 54, [-5.4, -1.9, -6.2, -8.9]),
            (55, 60, [-5.8, -1.3, -5.9, -10.8]),
            (61, 66, [-6.6, -1.9, -4.8, -12.5]),
            (67, 72, [-7.7, -2.5, -6.6, -12.2]),
            (73, 78, [-9.4, -3.0, -9.1, -15.8]),
            (79, 84, [-11.4, -4.2, -12.8, -17.5]),
            (85, 91, [-14.4, -7.7, -14.6, -17.8]),
        ];
        let through_key = |w: u8| {
            let (key, drawbar) = match w {
                0..=36 => (w - 1, 0),
                37..=48 => (w - 20, 1),
                _ => (w - 49, 8),
            };
            assert_eq!(wheel_for(key.into(), drawbar), w);
            let wire = f64::from(contact_conductance(key.into(), drawbar));
            f64::from(wheel_db(w)) + 20.0 * wire.log10() + dry_db(wheel_hz(w))
        };
        let mean =
            |from: u8, to: u8| (from..=to).map(through_key).sum::<f64>() / f64::from(to - from + 1);
        let zero = mean(25, 36);
        let mut factory = Vec::new();
        for (from, to, organs) in TABLE {
            let level = mean(from, to) - zero;
            let low = organs.into_iter().fold(f64::MAX, f64::min);
            let high = organs.into_iter().fold(f64::MIN, f64::max);
            assert!(
                (low - 0.5..high + 0.5).contains(&level),
                "wheels {from}–{to}: {level}, organs {low} to {high}"
            );
            factory.push(level - organs[0]);
        }
        let off = rms(factory.into_iter());
        assert!(off < 2.5, "{off}");
    }

    #[test]
    fn sections_follow_the_circuit_at_every_rate() {
        for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for f in channels(PRE_SOURCE).into_iter().chain([tone()]) {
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

    /// Gain in decibels relative to the one at `reference` hertz, from `source` ohms and with the
    /// tone control at `position`.
    fn response(hz: f64, reference: f64, source: f64, position: f64) -> f64 {
        let at = |hz: f64| {
            let (n, d) = tone();
            let open = position * TONE_POT * TONE_C;
            let c = channels(source);
            gain(&c[0], hz) * gain(&c[1], hz) * gain(&(add(n, [0.0, open, 0.0]), d), hz)
        };
        20.0 * (at(hz) / at(reference)).log10()
    }

    fn rms(gaps: impl Iterator<Item = f64>) -> f64 {
        let (n, sum) = gaps.fold((0.0, 0.0), |(n, sum), g| (n + 1.0, sum + g * g));
        f64::sqrt(sum / n)
    }

    #[test]
    fn the_tone_control_does_what_it_does_in_two_organs() {
        // Half position against full, through the drawbars: medians per half octave of a C-3 of
        // 1959 and an RT-3 of 1960 (tables collected by K. Zissis, published by C. Meyer).
        const HZ: [f64; 9] = [110., 220., 311., 440., 622., 880., 1245., 1760., 2489.];
        const C3: [f64; 9] = [-0.4, -0.5, -1.3, -1.9, -2.3, -2.8, -3.4, -3.7, -3.9];
        const RT3: [f64; 9] = [0.1, -0.4, -0.8, -1.5, -2.0, -3.5, -3.8, -4.5, -4.5];
        let (n, d) = tone();
        for organ in [C3, RT3] {
            let off = rms(HZ.into_iter().zip(organ).map(|(hz, want)| {
                let half = add(n, [0.0, 0.5 * TONE_POT * TONE_C, 0.0]);
                20.0 * gain(&(half, d), hz).log10() - want
            }));
            assert!(off < 0.6, "{off}");
        }
    }

    #[test]
    fn the_source_explains_the_two_kinds_of_measurement() {
        // A sweep of a C-3's preamplifier (Moro et al., figure 3): as from a low resistance with
        // the tone control in the middle, which the paper does not say.
        const SWEEP: [(f64, f64); 8] = [
            (250., -0.75),
            (500., -1.9),
            (1_000., -2.95),
            (2_000., -3.6),
            (3_000., -4.35),
            (4_000., -5.2),
            (6_000., -7.2),
            (8_000., -9.2),
        ];
        let off = |source: f64, position: f64| {
            rms(SWEEP
                .into_iter()
                .map(|(hz, want)| response(hz, 130.0, source, position) - want))
        };
        assert!(off(600.0, 0.5) < 1.0, "{}", off(600.0, 0.5));
        for position in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert!(off(PRE_SOURCE, position) > 5.0);
        }
        // From a busbar, tone control full: three C-3s with sound capacitors fall by
        // 7.1 to 7.8 dB.
        let fall = response(4_978.0, 880.0, PRE_SOURCE, 1.0);
        assert!((-9.0..-6.5).contains(&fall), "{fall}");
        assert!(response(4_978.0, 880.0, 600.0, 1.0) > -2.0);
    }
}
