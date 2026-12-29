//! One key contact (Hammond organ 05): a conductance that switches between 0 and 1 at sub-sample
//! instants, with bounce, as band-limited steps.
//!
//! The click is nothing added: it is the running wheel multiplied by this conductance.

use crate::Rng;

const MAX_SWITCHES: usize = 48;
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
}

/// How one movement of a contact is played.
#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    /// Seconds from the event to the first touch.
    pub delay: f32,
    /// `0.0` soft to `1.0` as sharp as the contact is.
    pub click: f32,
    /// Seconds from the first touch until the contact stays closed or open.
    pub bounce: f32,
    /// Seconds from the event to the moment when the key's rebound opens the contact again.
    pub late: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct Contact {
    settled: f32,
    /// One over the length of an edge in samples.
    rate: f32,
    len: usize,
    switches: [Switch; MAX_SWITCHES],
}

impl Default for Contact {
    fn default() -> Self {
        Self {
            settled: 0.0,
            rate: 0.0,
            len: 0,
            switches: [Switch::default(); MAX_SWITCHES],
        }
    }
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
        if self.len == 0 {
            self.rate = (1.0 / (length * edge.sample_rate)) as f32;
        }
        let mut flip = |s: &mut Self, seconds: f32| {
            state = !state;
            let t = f64::from(seconds) * edge.sample_rate;
            s.push(Switch {
                at: now + t as u64,
                fraction: t.fract() as f32,
                sign: if state { 1.0 } else { -1.0 },
            });
        };
        // The pattern of figures 4 and 5 in Moro et al. (see `model`): two dense bursts with a
        // pause between them. In a burst the contact changes about every 60 µs, and it stays longer
        // each time before it leaves again. Without click the edges hide all this.
        let first = stroke.delay.max(0.0);
        let bounce = stroke.bounce * stroke.click.clamp(0.0, 1.0);
        let mut t = first;
        flip(self, t);
        while bounce > 0.0 && self.len + 8 < MAX_SWITCHES {
            let part = (t - first) / bounce;
            let settled = 40e-6 * (1.0 + 4.0 * part * part) * (0.6 + 0.8 * rng.unit());
            let pause = if (0.28..0.5).contains(&part) {
                (0.5 - part) * bounce
            } else {
                75e-6 * (0.6 + 0.8 * rng.unit())
            };
            if t + settled + pause > first + bounce {
                break;
            }
            flip(self, t + settled);
            t += settled + pause;
            flip(self, t);
        }
        if let Some(late) = stroke.late.filter(|&late| late > t && bounce > 0.0) {
            // One to three longer gaps.
            let mut t = late;
            for _ in 0..1 + rng.bits() % 3 {
                flip(self, t);
                t += 1e-4 + 3e-4 * rng.unit();
                flip(self, t);
                t += 1e-4 + 5e-4 * rng.unit();
            }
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
        let end = now + out.len() as u64;
        // Samples after which an edge is certainly over.
        let length = if self.len > 0 {
            (1.0 / self.rate) as u64 + 3
        } else {
            0
        };
        for s in &self.switches[..self.len] {
            if s.at >= end {
                break; // in order of time
            }
            let from = (s.at + 1).saturating_sub(now) as usize;
            let done = (s.at + length).saturating_sub(now).min(out.len() as u64) as usize;
            let (moving, rest) = out.split_at_mut(done.max(from));
            for (k, o) in moving.iter_mut().enumerate().skip(from) {
                let x = ((now + k as u64 - s.at) as f32 - s.fraction) * self.rate;
                *o += s.sign * edge.at(x);
            }
            rest.iter_mut().for_each(|o| *o += s.sign);
        }
        let mut done = 0;
        while done < self.len {
            let s = self.switches[done];
            if end <= s.at || ((end - s.at) as f32 - s.fraction) * self.rate < 1.0 {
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
                bounce: 0.004 * rng.unit(),
                late: (rng.bits() & 1 == 1).then(|| 0.012 * rng.unit()),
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

    /// The densities of figure 4 and 5: about a dozen closures in 3 ms, closed at the end.
    #[test]
    fn a_contact_bounces_as_measured() {
        let edge = Edge::new(48_000.0);
        let mut rng = Rng(9);
        let (mut closures, mut last) = (0.0, 0.0f64);
        for _ in 0..200 {
            let mut c = Contact::default();
            let stroke = Stroke {
                delay: 0.0,
                click: 1.0,
                bounce: 0.003,
                late: None,
            };
            c.throw(0, true, stroke, &edge, &mut rng);
            let s = &c.switches[..c.len];
            assert!(s.windows(2).all(|w| w[0].at <= w[1].at));
            closures += s.iter().filter(|s| s.sign > 0.0).count() as f64 / 200.0;
            last += s[s.len() - 1].at as f64 / 48.0 / 200.0;
        }
        assert!((10.0..18.0).contains(&closures), "{closures}");
        assert!((2.4..3.0).contains(&last), "{last} ms");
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
                bounce: 0.0,
                late: None,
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
