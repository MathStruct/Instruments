//! Adaptive quality: less work when the processor cannot keep up (T-029).

/// Raises the level below which an engine drops partials while the processor is overloaded, and
/// lowers it again slowly once there is room.
#[derive(Clone, Copy, Debug, Default)]
pub struct AdaptiveController {
    /// Off: observations are ignored.
    pub enabled: bool,
    /// The caller reports the load of whole blocks itself.
    pub externally_timed: bool,
    ema_load: f32,
    /// To add to the engine's own threshold, dB (0 to 30).
    pub boost_db: f32,
    below_low_s: f32,
    /// Observations taken (for tests: one per host block, review M5).
    pub observations: u64,
}
impl AdaptiveController {
    /// Takes the load (rendering time over playing time) of `seconds` of sound. Real-time safe.
    pub fn observe(&mut self, load: f32, seconds: f32) {
        if !self.enabled || !load.is_finite() || !seconds.is_finite() || seconds <= 0. {
            return;
        }
        self.observations = self.observations.wrapping_add(1);
        let load = load.max(0.);
        self.ema_load = 0.25 * load + 0.75 * self.ema_load;
        if load >= 1. || self.ema_load > 0.70 {
            self.boost_db = (self.boost_db + 3.).min(30.);
            self.below_low_s = 0.;
        } else if self.ema_load < 0.45 {
            self.below_low_s += seconds;
            if self.below_low_s >= 0.25 {
                self.boost_db = (self.boost_db - 6. * seconds).max(0.);
            }
        } else {
            self.below_low_s = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overload_raises_the_threshold_and_room_lowers_it_slowly() {
        let mut control = AdaptiveController::default();
        control.observe(2.0, 0.01);
        assert_eq!(control.boost_db, 0.0, "off until enabled");
        control.enabled = true;
        for _ in 0..100 {
            control.observe(2.0, 0.01);
        }
        assert_eq!(control.boost_db, 30.0);
        control.observe(f32::NAN, 0.01);
        assert_eq!(control.boost_db, 30.0);
        for _ in 0..100 {
            control.observe(0.1, 0.01);
        }
        assert!((20.0..30.0).contains(&control.boost_db));
        for _ in 0..1000 {
            control.observe(0.1, 0.01);
        }
        assert_eq!(control.boost_db, 0.0);
    }
}
