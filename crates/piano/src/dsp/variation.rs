//! Small differences between equal strikes (T-130).
//!
//! A strike draws a jitter of the hammer's speed, common to all partials, and one value per
//! partial, which changes the colour. The draws are a pure function of the strike's number
//! since the last reset, so that a bounce repeats sample by sample. At amount 0 nothing is
//! drawn and the engines take exactly the path they take without this module.
//!
//! The sizes come from repeated notes in MAESTRO, after subtracting what the same measurement
//! shows for renders without variation (`training/scripts/t130_strikes.jl`; T-130).

/// Standard deviation of the hammer speed's jitter, in steps of the velocity the model plays
/// (after the player's velocity curve). Recordings show 0.78 dB common to all partials; one step
/// changes the same strikes by about 0.3 dB, and their partials against each other by 0.2 dB.
pub const SPEED_STEPS: f64 = 2.4;
/// Standard deviation of one partial's level in the measured model, in dB: what the recorded
/// 0.50 dB between partials leaves after the hammer speed's part.
pub const PARTIAL_DB: f64 = 0.23;
/// Standard deviation of the strike position in the physical model, as a part of the string.
/// Fitted, not measured: it moves partials 1 to 16 by [`PARTIAL_DB`] on the median key.
pub const POSITION: f64 = 0.0003;
/// Draws beyond this many standard deviations do not occur.
const LIMIT: f64 = 2.5;

/// The variation's amount and the number of strikes since the last reset.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct StrikeVariation {
    amount: f64,
    strikes: u64,
}

impl StrikeVariation {
    pub fn set_amount(&mut self, amount: f64) {
        self.amount = amount;
    }

    pub fn amount(&self) -> f64 {
        self.amount
    }

    /// Starts the sequence of draws again.
    pub fn reset(&mut self) {
        self.strikes = 0;
    }

    /// The draw for the next strike of key `k`.
    pub fn next(&mut self, k: usize) -> StrikeDraw {
        self.strikes = self.strikes.wrapping_add(1);
        StrikeDraw {
            amount: self.amount,
            seed: mix(self.strikes ^ ((k as u64 + 1) << 48)),
        }
    }
}

/// What one strike drew. The default varies nothing.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct StrikeDraw {
    amount: f64,
    seed: u64,
}

impl StrikeDraw {
    /// The strike's MIDI velocity with the hammer speed's jitter. It stays a strike: at least 1,
    /// or the velocity itself if that is softer. Near the ends the jitter gets smaller in both
    /// directions alike, so that the strongest strike does not get softer on average.
    pub fn velocity(&self, velocity: f64) -> f64 {
        if self.amount == 0.0 {
            return velocity;
        }
        let room = (velocity - 1.0).min(127.0 - velocity).max(0.0);
        velocity + (self.amount * SPEED_STEPS).min(room / LIMIT) * self.normal(0)
    }

    /// The level change of partial `p` (from 1) in dB, the same for all its strings.
    pub fn partial_db(&self, p: u16) -> f64 {
        if self.amount == 0.0 {
            return 0.0;
        }
        self.amount * PARTIAL_DB * self.normal(1 + u64::from(p))
    }

    /// The shift of the strike position, as a part of the string's length.
    pub fn position(&self) -> f64 {
        if self.amount == 0.0 {
            return 0.0;
        }
        self.amount * POSITION * self.normal(1)
    }

    /// A normally distributed value for `stream`, limited to ±[`LIMIT`].
    fn normal(&self, stream: u64) -> f64 {
        let a = mix(self.seed ^ stream.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let b = mix(a);
        let unit = |x: u64| ((x >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
        let r = (-2.0 * unit(a).ln()).sqrt();
        (r * (core::f64::consts::TAU * unit(b)).cos()).clamp(-LIMIT, LIMIT)
    }
}

/// SplitMix64's output function.
fn mix(x: u64) -> u64 {
    let x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draws(amount: f64, n: usize) -> Vec<StrikeDraw> {
        let mut v = StrikeVariation::default();
        v.set_amount(amount);
        (0..n).map(|_| v.next(39)).collect()
    }

    #[test]
    fn amount_zero_changes_nothing() {
        for d in draws(0.0, 100) {
            assert_eq!(d.velocity(73.25).to_bits(), 73.25f64.to_bits());
            assert_eq!(d.partial_db(7), 0.0);
            assert_eq!(d.position(), 0.0);
        }
    }

    #[test]
    fn draws_have_the_measured_size_and_no_drift() {
        let spread = |x: &[f64]| {
            let mean = x.iter().sum::<f64>() / x.len() as f64;
            let var = x.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / x.len() as f64;
            (mean, var.sqrt())
        };
        let d = draws(1.0, 20_000);
        for (values, size) in [
            (
                d.iter()
                    .map(|d| d.velocity(64.0) - 64.0)
                    .collect::<Vec<_>>(),
                SPEED_STEPS,
            ),
            (d.iter().map(|d| d.partial_db(1)).collect(), PARTIAL_DB),
            (d.iter().map(|d| d.partial_db(40)).collect(), PARTIAL_DB),
            (d.iter().map(|d| d.position()).collect(), POSITION),
        ] {
            let (mean, sd) = spread(&values);
            assert!(mean.abs() < 0.03 * size, "mean {mean} of {size}");
            // the limit takes a few percent off a normal distribution
            assert!((0.94..1.02).contains(&(sd / size)), "{sd} of {size}");
            assert!(values.iter().all(|v| v.abs() <= size * LIMIT + 1e-9));
        }
        // two partials of a strike are independent
        let c = d
            .iter()
            .map(|d| d.partial_db(1) * d.partial_db(2))
            .sum::<f64>()
            / (d.len() as f64 * PARTIAL_DB * PARTIAL_DB);
        assert!(c.abs() < 0.03, "correlation {c}");
    }

    #[test]
    fn velocity_stays_a_strike() {
        for d in draws(2.0, 5_000) {
            assert!(d.velocity(1.0) >= 1.0);
            assert_eq!(d.velocity(0.4).min(0.4), 0.4);
            assert_eq!(d.velocity(127.0), 127.0);
        }
        // close to the ends the mean stays, too
        for velocity in [3.0, 64.0, 124.0] {
            let d = draws(2.0, 20_000);
            let mean = d.iter().map(|d| d.velocity(velocity)).sum::<f64>() / d.len() as f64;
            assert!((mean - velocity).abs() < 0.12, "{velocity}: {mean}");
            assert!(
                d.iter()
                    .all(|d| (1.0..=127.0).contains(&d.velocity(velocity)))
            );
        }
    }

    #[test]
    fn a_reset_repeats_the_sequence() {
        let mut v = StrikeVariation::default();
        v.set_amount(1.0);
        let first: Vec<_> = (0..20).map(|k| v.next(k).velocity(64.0)).collect();
        v.reset();
        let again: Vec<_> = (0..20).map(|k| v.next(k).velocity(64.0)).collect();
        assert_eq!(first, again);
        assert!(first.windows(2).all(|w| w[0] != w[1]));
    }
}
