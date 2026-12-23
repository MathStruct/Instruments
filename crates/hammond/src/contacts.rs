//! One key contact (Hammond organ 05): a conductance that switches between 0 and 1 at sub-sample
//! instants, with bounce, as band-limited steps.
//!
//! The click is nothing added: it is the running wheel multiplied by this conductance.

use crate::Rng;

const MAX_SWITCHES: usize = 12;
/// Length of the sharpest edge in seconds. It stands for the wipe of the contact and keeps the
/// product with a wheel below the Nyquist frequency.
const SHARP_S: f64 = 16.0 / 48_000.0;
/// Length of the edge with the click turned off.
const SOFT_S: f64 = 0.006;
const TABLE: usize = 2048;

/// The band-limited step: an integrated windowed sinc, from exactly 0 to exactly 1.
pub struct Edge {
    table: Vec<f32>,
    sample_rate: f64,
}

impl Edge {
    pub fn new(sample_rate: f64) -> Self {
        // 15 kHz cutoff on the sharpest edge: 5 periods across its length.
        let cycles = 15_000.0 * SHARP_S;
        let mut sum = 0.0;
        let mut table = vec![0.0f64; TABLE + 1];
        for (k, out) in table.iter_mut().enumerate().skip(1) {
            let u = (k as f64 - 0.5) / TABLE as f64; // 0..1
            let x = core::f64::consts::TAU * cycles * (u - 0.5);
            let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
            let turn = core::f64::consts::TAU * u;
            sum += sinc * (0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos());
            *out = sum;
        }
        Self {
            table: table.iter().map(|x| (x / sum) as f32).collect(),
            sample_rate,
        }
    }

    /// `x` in `0.0..=1.0` along the edge.
    #[inline]
    fn at(&self, x: f32) -> f32 {
        let p = x.clamp(0.0, 1.0) * TABLE as f32;
        let i = (p as usize).min(TABLE - 1);
        let (a, b) = (self.table[i], self.table[i + 1]);
        a + (b - a) * (p - i as f32)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Switch {
    /// Last whole sample before the instant, and the rest.
    at: u64,
    fraction: f32,
    /// +1 closes, −1 opens.
    sign: f32,
    /// One over the edge's length in samples.
    rate: f32,
}

/// How one movement of a contact is played.
#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    /// Seconds from the event to the first touch.
    pub delay: f32,
    /// `0.0` soft to `1.0` as sharp as the contact is.
    pub click: f32,
    pub bounces: u8,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Contact {
    settled: f32,
    switches: [Switch; MAX_SWITCHES],
    len: usize,
}

impl Contact {
    /// Closed or open and not moving.
    #[inline]
    pub fn settled(&self) -> Option<bool> {
        (self.len == 0).then_some(self.settled > 0.5)
    }

    /// Moves the contact, starting at sample `now`. Movements still ahead are dropped.
    pub fn throw(&mut self, now: u64, close: bool, stroke: Stroke, edge: &Edge, rng: &mut Rng) {
        while self.len > 0 && self.switches[self.len - 1].at >= now {
            self.len -= 1;
        }
        let moving: f32 = self.switches[..self.len].iter().map(|s| s.sign).sum();
        let mut state = self.settled + moving > 0.5;
        if state == close {
            return;
        }
        let click = f64::from(stroke.click.clamp(0.0, 1.0));
        let length = SOFT_S * (SHARP_S / SOFT_S).powf(click);
        // A contact in motion keeps its sharpness: edges of different lengths would not cancel,
        // and the conductance could turn negative.
        let rate = match self.len {
            0 => (1.0 / (length * edge.sample_rate)) as f32,
            len => self.switches[len - 1].rate,
        };
        let mut t = f64::from(stroke.delay.max(0.0)) * edge.sample_rate;
        for k in 0..=2 * u32::from(stroke.bounces.min(3)) {
            state = !state;
            self.push(Switch {
                at: now + t as u64,
                fraction: t.fract() as f32,
                sign: if state { 1.0 } else { -1.0 },
                rate,
            });
            // Bounces of 0.1 to 0.5 ms, shorter each time (estimate).
            let gap = f64::from(0.1 + 0.4 * rng.unit()) * 1e-3 / f64::from(k + 1).sqrt();
            t += gap * edge.sample_rate;
        }
        debug_assert_eq!(state, close);
    }

    fn push(&mut self, switch: Switch) {
        if self.len == MAX_SWITCHES {
            // Only by striking many times within one edge: finish the oldest at once.
            self.settled += self.switches[0].sign;
            self.switches.copy_within(1.., 0);
            self.len -= 1;
        }
        self.switches[self.len] = switch;
        self.len += 1;
    }

    /// The conductance for the samples from `now`.
    pub fn render(&mut self, now: u64, edge: &Edge, out: &mut [f32]) {
        out.fill(self.settled);
        for s in &self.switches[..self.len] {
            for (k, o) in out.iter_mut().enumerate() {
                let n = now + k as u64;
                if n > s.at {
                    let x = ((n - s.at) as f32 - s.fraction) * s.rate;
                    *o += s.sign * edge.at(x);
                }
            }
        }
        let end = now + out.len() as u64;
        let mut done = 0;
        while done < self.len {
            let s = self.switches[done];
            if end <= s.at || ((end - s.at) as f32 - s.fraction) * s.rate < 1.0 {
                break;
            }
            self.settled += s.sign;
            done += 1;
        }
        if done > 0 {
            self.switches.copy_within(done..self.len, 0);
            self.len -= done;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hammering_always_settles_where_it_was_told() {
        let edge = Edge::new(48_000.0);
        let mut rng = Rng(3);
        let mut c = Contact::default();
        let mut now = 0;
        let mut buf = [0.0; 7];
        for round in 0..3000 {
            let close = rng.bits() & 1 == 1;
            let stroke = Stroke {
                delay: 0.004 * rng.unit(),
                click: rng.unit(),
                bounces: (rng.bits() % 4) as u8,
            };
            c.throw(now, close, stroke, &edge, &mut rng);
            let chunks = if round % 10 == 0 {
                200
            } else {
                rng.bits() % 12
            };
            for _ in 0..chunks {
                c.render(now, &edge, &mut buf);
                now += 7;
                // Band-limited: 9 % overshoot per edge, up to 27 % (4/π) for a train of bounces.
                assert!(buf.iter().all(|x| (-0.27..=1.27).contains(x)), "{buf:?}");
            }
            if round % 10 == 0 {
                assert_eq!(c.settled(), Some(close));
                assert_eq!(c.settled, f32::from(u8::from(close)));
            }
        }
    }

    #[test]
    fn the_instant_is_not_rounded_to_a_sample() {
        // The area under 1 − g is the time of the step, to well below one sample.
        let edge = Edge::new(48_000.0);
        let area = |delay: f32| {
            let mut c = Contact::default();
            let stroke = Stroke {
                delay: delay / 48_000.0,
                click: 1.0,
                bounces: 0,
            };
            c.throw(0, true, stroke, &edge, &mut Rng(0));
            let mut buf = [0.0; 64];
            c.render(0, &edge, &mut buf);
            buf.iter().map(|g| 1.0 - g).sum::<f32>()
        };
        let base = area(10.0);
        for f in [0.1, 0.25, 0.5, 0.9] {
            assert!((area(10.0 + f) - base - f).abs() < 1e-2, "{f}");
        }
    }
}
