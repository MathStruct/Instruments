//! The wind: one chest per keyboard, fed through a trunk that gives way under demand.

use std::f64::consts::TAU;

/// Natural frequency of a chest on its trunk, in Hz, and its damping ratio. Estimates: organ
/// winding answers within a fraction of a second and overshoots a little.
const CHEST_HZ: f64 = 3.5;
const CHEST_DAMPING: f64 = 0.45;
/// Pressure lost at the reference demand with the flexibility at 100 %. Estimate.
const FULL_SAG: f64 = 0.20;

/// One chest: the pressure as a share of its nominal value, second order around the trunk's
/// static loss (a duct's orifice law, quadratic in the flow).
#[derive(Clone, Copy, Debug)]
pub(super) struct Chest {
    pressure: f64,
    velocity: f64,
    /// The demand (m³/s) at which the trunk loses `FULL_SAG`.
    reference: f64,
}

impl Chest {
    pub(super) fn new(reference: f64) -> Self {
        Self {
            pressure: 1.0,
            velocity: 0.0,
            reference,
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new(self.reference);
    }

    /// Advances by `dt` seconds under `demand` (m³/s at nominal pressure). Returns the pressure
    /// as a share of the nominal one. Stable for every `dt` below 0.03 s (semi-implicit).
    pub(super) fn step(&mut self, demand: f64, flexibility: f64, dt: f64) -> f64 {
        let load = demand / self.reference;
        let target = 1.0 / (1.0 + flexibility * FULL_SAG * load * load);
        let w = TAU * CHEST_HZ;
        self.velocity +=
            dt * w * (w * (target - self.pressure) - 2.0 * CHEST_DAMPING * self.velocity);
        self.pressure = (self.pressure + dt * self.velocity).clamp(0.0, 1.5);
        self.pressure
    }

    pub(super) fn is_settled(&self) -> bool {
        (self.pressure - 1.0).abs() < 1e-4 && self.velocity.abs() < 1e-3
    }
}

/// The tremulant: lets wind out in a steady rhythm.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tremulant {
    phase: f64,
    amount: f64,
}

impl Tremulant {
    /// The factor on the chest's pressure. `depth` 1 swings it by ±15 %.
    pub(super) fn step(&mut self, on: bool, hz: f64, depth: f64, dt: f64) -> f64 {
        let target = if on { depth } else { 0.0 };
        self.amount += (target - self.amount) * (dt / 0.15).min(1.0);
        if !on && self.amount < 1e-5 {
            *self = Self::default();
            return 1.0;
        }
        self.phase = (self.phase + hz * dt).fract();
        1.0 - 0.15 * self.amount * (TAU * self.phase).sin()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 16.0 / 48_000.0;

    #[test]
    fn demand_lowers_the_pressure_and_it_recovers() {
        let mut chest = Chest::new(0.1);
        let run = |chest: &mut Chest, demand, flexibility, seconds: f64| {
            let mut lowest = f64::MAX;
            for _ in 0..(seconds / DT) as usize {
                lowest = lowest.min(chest.step(demand, flexibility, DT));
            }
            lowest
        };
        let lowest = run(&mut chest, 0.1, 1.0, 2.0);
        assert!((chest.pressure - 1.0 / 1.2).abs() < 1e-3);
        assert!(lowest < chest.pressure - 0.01, "it overshoots a little");
        run(&mut chest, 0.0, 1.0, 3.0);
        assert!(chest.is_settled());
        run(&mut chest, 0.2, 0.0, 1.0);
        assert!(chest.is_settled(), "rigid wind does not move");
        // Any demand and the largest step keep it bounded.
        for dt in [1e-5, 1e-3, 0.02] {
            for i in 0..10_000 {
                let p = chest.step(if i % 7 < 3 { 10.0 } else { 0.0 }, 1.0, dt);
                assert!((0.0..=1.5).contains(&p));
            }
        }
    }

    #[test]
    fn the_tremulant_swings_and_stops() {
        let mut t = Tremulant::default();
        let (mut low, mut high) = (f64::MAX, 0.0f64);
        for i in 0..6000 {
            let x = t.step(true, 5.5, 1.0, DT);
            if i > 3000 {
                (low, high) = (low.min(x), high.max(x));
            }
        }
        assert!((low - 0.85).abs() < 0.002 && (high - 1.15).abs() < 0.002);
        for _ in 0..6000 {
            t.step(false, 5.5, 1.0, DT);
        }
        assert_eq!(t.step(false, 5.5, 1.0, DT), 1.0);
    }
}
