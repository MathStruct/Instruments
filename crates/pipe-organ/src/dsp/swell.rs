//! The swell box: shutters that make the Swell softer and duller as they close.

use super::lanes::CHUNK;

/// What gets through closed shutters, in dB: low and high frequencies, split at `SPLIT_HZ`.
/// Estimates of the right order for wooden shutters; not measured on a box.
const CLOSED_LOW_DB: f32 = -9.0;
const CLOSED_HIGH_DB: f32 = -26.0;
const SPLIT_HZ: f32 = 700.0;
const TRAVEL_S: f32 = 0.06;

#[derive(Clone, Copy, Debug)]
pub(super) struct SwellBox {
    open: f32,
    gains: [f32; 2],
    low: [f32; 2],
    split: f32,
    travel: f32,
}

fn gains(open: f32) -> [f32; 2] {
    // The first crack lets out most: the attenuation in dB falls with the square of the rest.
    let shut = (1.0 - open) * (1.0 - open);
    [CLOSED_LOW_DB, CLOSED_HIGH_DB].map(|db| 10f32.powf(db * shut / 20.0))
}

impl SwellBox {
    pub(super) fn new(rate: f32, open: f32) -> Self {
        Self {
            open,
            gains: gains(open),
            low: [0.0; 2],
            split: 1.0 - (-std::f32::consts::TAU * SPLIT_HZ / rate).exp(),
            travel: 1.0 - (-(CHUNK as f32) / (rate * TRAVEL_S)).exp(),
        }
    }

    pub(super) fn reset(&mut self) {
        self.low = [0.0; 2];
    }

    pub(super) fn process(&mut self, open: f32, sound: &mut [[f32; CHUNK]; 2]) {
        self.open += self.travel * (open - self.open);
        if (self.open - open).abs() < 1e-4 {
            self.open = open;
        }
        let next = gains(self.open);
        let step = [0, 1].map(|i| (next[i] - self.gains[i]) / CHUNK as f32);
        for (x, low) in sound.iter_mut().zip(&mut self.low) {
            let mut g = self.gains;
            for x in x {
                g[0] += step[0];
                g[1] += step[1];
                *low += self.split * (*x - *low);
                *x = g[0] * *low + g[1] * (*x - *low);
            }
            if low.abs() < 1e-20 {
                *low = 0.0;
            }
        }
        self.gains = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_is_transparent_and_closing_dulls() {
        let level = |open: f32, hz: f32| {
            let mut swell = SwellBox::new(48_000.0, open);
            let mut energy = 0.0;
            for block in 0..600 {
                let tone = |i| (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin();
                let mut x: [[f32; CHUNK]; 2] =
                    [std::array::from_fn(|i| tone(block * CHUNK + i)); 2];
                swell.process(open, &mut x);
                if block > 300 {
                    energy += x[1].iter().map(|x| x * x).sum::<f32>();
                }
            }
            10.0 * (energy / (299.0 * CHUNK as f32 / 2.0)).log10()
        };
        for hz in [100.0, 1000.0, 8000.0] {
            assert!(level(1.0, hz).abs() < 0.1, "{hz}");
        }
        assert!((level(0.0, 60.0) + 9.0).abs() < 1.0);
        // Closed, the treble is what leaks through both bands: |g_high + (g_low − g_high) H|.
        let split = 1.0 - (-std::f32::consts::TAU * SPLIT_HZ / 48_000.0).exp();
        let [low, high] = gains(0.0);
        let w = std::f32::consts::TAU * 8000.0 / 48_000.0;
        let (re, im) = (1.0 - (1.0 - split) * w.cos(), (1.0 - split) * w.sin());
        let h = (
            split * re / (re * re + im * im),
            -split * im / (re * re + im * im),
        );
        let expected = (high + (low - high) * h.0).hypot((low - high) * h.1);
        assert!((level(0.0, 8000.0) - 20.0 * expected.log10()).abs() < 0.1);
        assert!(expected < 0.08);
        assert!(level(0.5, 8000.0) > level(0.25, 8000.0));
    }
}
