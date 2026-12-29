//! A short half-band low-pass for going to twice the sample rate and back, one instance per
//! direction. Delay at the lower rate: eight samples going up, seven coming down.

/// Non-zero side taps of a half-band low-pass (Blackman-windowed sinc), one side.
const SIDE: usize = 8;

fn taps() -> [f32; SIDE] {
    let mut h: [f64; SIDE] = core::array::from_fn(|k| {
        let n = (2 * k + 1) as f64;
        let x = core::f64::consts::PI * n / 2.0;
        let u = core::f64::consts::PI * n / (2 * SIDE) as f64;
        x.sin() / x * 0.5 * (0.42 + 0.5 * u.cos() + 0.08 * (2.0 * u).cos())
    });
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|x| *x *= 0.25 / sum);
    h.map(|x| x as f32)
}

/// A half-band filter's delay line, used at the lower rate.
#[derive(Debug, Clone)]
pub struct HalfBand {
    h: [f32; SIDE],
    past: [f32; 2 * SIDE],
    delay: [f32; SIDE],
}

impl Default for HalfBand {
    fn default() -> Self {
        Self::new()
    }
}

impl HalfBand {
    /// What [`Self::down`] delays the signal by, in samples of the lower rate.
    pub const DOWN_DELAY: u32 = SIDE as u32 - 1;

    pub fn new() -> Self {
        Self {
            h: taps(),
            past: [0.0; 2 * SIDE],
            delay: [0.0; SIDE],
        }
    }

    pub fn clear(&mut self) {
        self.past.fill(0.0);
        self.delay.fill(0.0);
    }

    fn side(&mut self, x: f32) -> f32 {
        self.past.copy_within(1.., 0);
        self.past[2 * SIDE - 1] = x;
        (0..SIDE)
            .map(|k| self.h[k] * (self.past[SIDE + k] + self.past[SIDE - 1 - k]))
            .sum()
    }

    /// One sample in, two out at twice the rate.
    #[inline]
    pub fn up(&mut self, x: f32) -> [f32; 2] {
        let between = 2.0 * self.side(x);
        [self.past[SIDE - 1], between]
    }

    /// Two samples in, one out at half the rate.
    #[inline]
    pub fn down(&mut self, x: [f32; 2]) -> f32 {
        self.delay.copy_within(1.., 0);
        self.delay[SIDE - 1] = x[0];
        0.5 * self.delay[0] + self.side(x[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::TAU;

    /// Largest value of a sine at `hz` cycles per sample of the higher rate, after `down`.
    fn passed(hz: f64) -> f32 {
        let mut h = HalfBand::new();
        let x = |n: usize| (TAU * hz * n as f64).sin() as f32;
        (0..4000)
            .map(|n| h.down([x(2 * n), x(2 * n + 1)]))
            .skip(100)
            .fold(0.0, |m, y| m.max(y.abs()))
    }

    #[test]
    fn passes_the_lower_quarter_and_stops_the_upper() {
        assert!((passed(0.0513) - 1.0).abs() < 0.01, "{}", passed(0.0513));
        // 14.4 kHz of 48: half a decibel down.
        assert!((0.94..1.0).contains(&passed(0.1507)), "{}", passed(0.1507));
        assert!(passed(0.3507) < 0.003, "{}", passed(0.3507));
        assert!(passed(0.4507) < 0.001, "{}", passed(0.4507));
    }

    #[test]
    fn delays_are_eight_samples_up_and_seven_down() {
        let peak = |y: Vec<f32>| (0..y.len()).max_by(|&a, &b| y[a].total_cmp(&y[b])).unwrap();
        let x = |n: usize| if n == 0 { 1.0 } else { 0.0 };
        let (mut up, mut down) = (HalfBand::new(), HalfBand::new());
        assert_eq!(peak((0..20).flat_map(|n| up.up(x(n))).collect()), 2 * 8);
        let y = (0..20).map(|n| down.down([x(n), 0.0])).collect();
        assert_eq!(peak(y), HalfBand::DOWN_DELAY as usize);
    }

    #[test]
    fn up_keeps_the_level() {
        let mut h = HalfBand::new();
        let y = (0..100).fold([0.0; 2], |_, _| h.up(1.0));
        assert!(
            (y[0] - 1.0).abs() < 1e-6 && (y[1] - 1.0).abs() < 1e-3,
            "{y:?}"
        );
    }
}
