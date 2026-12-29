//! The rotary speaker (Hammond organ 09–10): crossover, two rotors with their own motors, and two
//! microphones per rotor, each hearing the source directly and by three reflections.

use crate::model::*;
use crate::{Smooth, db, one_pole};
use core::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Stop,
    Slow,
    Fast,
}

/// Second-order state-variable filter (trapezoidal).
#[derive(Clone, Default)]
struct Svf {
    g: f32,
    k: f32,
    a: f32,
    s: [f32; 2],
}

impl Svf {
    fn new(hz: f64, q: f64, sample_rate: f64) -> Self {
        let g = (core::f64::consts::PI * hz.min(0.45 * sample_rate) / sample_rate).tan();
        let k = 1.0 / q;
        Self {
            g: g as f32,
            k: k as f32,
            a: (1.0 / (1.0 + g * (g + k))) as f32,
            s: [0.0; 2],
        }
    }

    /// Low-, band- and high-pass.
    #[inline]
    fn process(&mut self, x: f32) -> [f32; 3] {
        let high = (x - (self.g + self.k) * self.s[0] - self.s[1]) * self.a;
        let band = self.g * high + self.s[0];
        let low = self.g * band + self.s[1];
        self.s = [self.g * high + band, self.g * band + low];
        [low, band, high]
    }
}

/// Walls behind and beside the rotor's axis, in metres, and what they reflect (estimates).
const WALL_BACK: f32 = 0.27;
const WALL_SIDE: f32 = 0.34;
const REFLECTED: f32 = 0.35;
/// A side wall reflects only to a microphone in front of it. Within this distance before the wall
/// its reflection fades out, so that a moving microphone does not click (estimate).
const WALL_FADE: f32 = 0.05;
/// A source is never louder than at this distance in metres: it is an opening, not a point
/// (estimate; only an enlarged radius brings one so near).
const NEAREST: f32 = 0.1;
/// The source as each path sees it: mirror of x, shift of x, mirror of y, shift of y, gain.
const PATHS: [[f32; 5]; 4] = [
    [1.0, 0.0, 1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0, -2.0 * WALL_BACK, REFLECTED],
    [-1.0, -2.0 * WALL_SIDE, 1.0, 0.0, REFLECTED],
    [-1.0, 2.0 * WALL_SIDE, 1.0, 0.0, REFLECTED],
];

struct RotorState {
    model: Rotor,
    sample_rate: f64,
    /// Turns, `0.0..1.0`.
    angle: f64,
    hz: f64,
    target: f64,
    up: f64,
    down: f64,
    split: f32,
    split_coef: f32,
    /// The two bands, interleaved.
    line: Vec<[f32; 2]>,
    write: usize,
    paths: &'static [[f32; 5]],
    /// Factors on the directivity and on what the walls reflect.
    beaming: f32,
    walls: f32,
}

impl RotorState {
    fn new(model: Rotor, sample_rate: f64) -> Self {
        // Longest path: a far microphone and a reflection, below 3 m.
        let len = ((3.0 / f64::from(SOUND_SPEED) * sample_rate) as usize + 8).next_power_of_two();
        Self {
            model,
            sample_rate,
            angle: 0.0,
            hz: model.slow_hz,
            target: model.slow_hz,
            up: f64::from(one_pole(model.accelerate_s, sample_rate)),
            down: f64::from(one_pole(model.decelerate_s, sample_rate)),
            split: 0.0,
            split_coef: one_pole(1.0 / (TAU * model.beam_hz), sample_rate),
            line: vec![[0.0; 2]; len],
            write: 0,
            paths: &PATHS,
            beaming: 1.0,
            walls: 1.0,
        }
    }

    fn set_speed(&mut self, speed: Speed) {
        self.target = match speed {
            Speed::Stop => 0.0,
            Speed::Slow => self.model.slow_hz,
            Speed::Fast => self.model.fast_hz,
        };
    }

    /// `factor` on the time to change speed; 1 is `original`'s.
    fn set_inertia(&mut self, original: &Rotor, factor: f64) {
        self.up = f64::from(one_pole(original.accelerate_s * factor, self.sample_rate));
        self.down = f64::from(one_pole(original.decelerate_s * factor, self.sample_rate));
    }

    fn reset(&mut self) {
        self.line.fill([0.0; 2]);
        self.split = 0.0;
        self.angle = 0.0;
        self.hz = self.target;
    }

    /// Cubic Lagrange interpolation, `delay` samples (at least 1) behind the newest.
    #[inline]
    fn read(&self, delay: f32) -> [f32; 2] {
        let whole = delay as usize;
        let f = delay - whole as f32;
        let mask = self.line.len() - 1;
        let at = |k: usize| self.line[self.write.wrapping_sub(whole + k) & mask];
        // Points at −1, 0, 1, 2 samples of further delay; `write` is the newest + 1.
        let (a, b, c, d) = (at(0), at(1), at(2), at(3));
        let wa = -f * (f - 1.0) * (f - 2.0) / 6.0;
        let wb = (f + 1.0) * (f - 1.0) * (f - 2.0) / 2.0;
        let wc = -(f + 1.0) * f * (f - 2.0) / 2.0;
        let wd = (f + 1.0) * f * (f - 1.0) / 6.0;
        core::array::from_fn(|i| wa * a[i] + wb * b[i] + wc * c[i] + wd * d[i])
    }

    /// One sample, heard at the two microphone positions `(x, y)` in metres from the axis.
    #[inline]
    fn process(&mut self, x: f32, mics: &[[f32; 2]; 2], near: f32) -> [f32; 2] {
        self.split += (x - self.split) * self.split_coef;
        let mask = self.line.len() - 1;
        self.line[self.write] = [self.split, x - self.split];
        self.write = (self.write + 1) & mask;

        let gap = self.target - self.hz;
        self.hz += gap * if gap > 0.0 { self.up } else { self.down };
        self.angle += self.hz / self.sample_rate;
        self.angle -= self.angle.floor();
        let (sin, cos) = ((self.angle * TAU) as f32).sin_cos();

        let per_metre = self.sample_rate as f32 / SOUND_SPEED;
        let r = self.model.radius;
        let [back_low, back_high] = self
            .model
            .back
            .map(|b| b + (1.0 - b) * (1.0 - self.beaming));
        mics.map(|mic| {
            let mut sum = 0.0;
            for (k, &[mx, sx, my, sy, gain]) in self.paths.iter().enumerate() {
                let gain = if k > 0 { self.walls * gain } else { gain };
                let before_wall = WALL_SIDE - mic[0] * sx.signum();
                let gain = if sx != 0.0 {
                    gain * (before_wall / WALL_FADE).clamp(0.0, 1.0)
                } else {
                    gain
                };
                if gain == 0.0 {
                    continue;
                }
                // The mirrored source turns the other way round.
                let (dx, dy) = (mx * cos, my * sin);
                let (px, py) = (mic[0] - (r * dx + sx), mic[1] - (r * dy + sy));
                let distance = (px * px + py * py).sqrt();
                let facing = 0.5 + 0.5 * (px * dx + py * dy) / distance.max(1e-6);
                let [low, high] = self.read(1.0 + ((distance - near) * per_metre).max(0.0));
                // The powers follow the measured horn: 3 dB down at 90° below 1 kHz, at 30° above.
                let wide = facing * facing;
                let four = wide * wide;
                let beam = four * four * four;
                let heard = low * (back_low + (1.0 - back_low) * wide)
                    + high * (back_high + (1.0 - back_high) * beam);
                sum += gain * heard / distance.max(NEAREST);
            }
            sum
        })
    }
}

pub struct RotarySpeaker {
    crossover: Svf,
    horn_top: Svf,
    horn_ring: Svf,
    drum_box: Svf,
    horn: RotorState,
    drum: RotorState,
    distance: Smooth,
    spread: f32,
    /// Across and in front of the axis, of the right microphone; the left one mirrors it.
    mic: [Smooth; 2],
    on: Smooth,
    balance: [Smooth; 2],
}

impl RotarySpeaker {
    pub fn new(sample_rate: f64) -> Self {
        let mut s = Self {
            crossover: Svf::new(CROSSOVER_HZ, 0.5, sample_rate),
            // Voicing of horn and woofer (estimates).
            horn_top: Svf::new(6_000.0, 0.8, sample_rate),
            horn_ring: Svf::new(2_200.0, 1.5, sample_rate),
            drum_box: Svf::new(110.0, 1.2, sample_rate),
            horn: RotorState::new(HORN, sample_rate),
            drum: RotorState::new(DRUM, sample_rate),
            distance: Smooth::new(0.45, 0.05, sample_rate),
            spread: 0.7,
            mic: [Smooth::new(0.45, 0.05, sample_rate); 2],
            on: Smooth::new(1.0, 0.01, sample_rate),
            balance: [Smooth::new(1.0, 0.01, sample_rate); 2],
        };
        s.place();
        s.reset();
        s
    }

    fn place(&mut self) {
        // In front of the cabinet (+y), to the left and right by up to 90°.
        let angle = self.spread * core::f32::consts::FRAC_PI_2;
        self.mic[0].target = self.distance.target * angle.sin();
        self.mic[1].target = self.distance.target * angle.cos();
    }

    /// Distance of the microphones from the axis in metres, `0.3..=1.5`.
    pub fn set_distance(&mut self, metres: f32) {
        self.distance.target = metres.clamp(0.3, 1.5);
        self.place();
    }

    /// `0.0` mono to `1.0` on opposite sides.
    pub fn set_spread(&mut self, spread: f32) {
        self.spread = spread.clamp(0.0, 1.0);
        self.place();
    }

    /// `-1.0` drum only to `1.0` horn only.
    pub fn set_balance(&mut self, balance: f32) {
        let b = balance.clamp(-1.0, 1.0);
        self.balance[0].target = (1.0 + b).min(1.0);
        self.balance[1].target = (1.0 - b).min(1.0);
    }

    pub fn set_on(&mut self, on: bool) {
        self.on.target = f32::from(u8::from(on));
    }

    pub fn set_speed(&mut self, speed: Speed) {
        self.horn.set_speed(speed);
        self.drum.set_speed(speed);
    }

    /// Factor on how strongly the rotors beam.
    pub fn set_directivity(&mut self, factor: f32) {
        self.horn.beaming = factor;
        self.drum.beaming = factor;
    }

    /// Factor on the rotors' radii.
    pub fn set_radius(&mut self, factor: f32) {
        self.horn.model.radius = factor * HORN.radius;
        self.drum.model.radius = factor * DRUM.radius;
    }

    /// Factor on the time to change speed.
    pub fn set_inertia(&mut self, factor: f32) {
        self.horn.set_inertia(&HORN, factor.into());
        self.drum.set_inertia(&DRUM, factor.into());
    }

    /// Factor on the walls' reflections.
    pub fn set_walls(&mut self, factor: f32) {
        self.horn.walls = factor;
        self.drum.walls = factor;
    }

    /// Current speeds of horn and drum in hertz.
    pub fn speeds(&self) -> [f64; 2] {
        [self.horn.hz, self.drum.hz]
    }

    pub fn reset(&mut self) {
        for f in [
            &mut self.crossover,
            &mut self.horn_top,
            &mut self.horn_ring,
            &mut self.drum_box,
        ] {
            f.s = [0.0; 2];
        }
        self.horn.reset();
        self.drum.reset();
        self.on.snap();
        self.distance.snap();
        self.mic.iter_mut().for_each(Smooth::snap);
        self.balance.iter_mut().for_each(Smooth::snap);
    }

    /// The closest a source comes to a microphone (m); the travel time of that way is left out.
    #[inline]
    fn nearest(&self, rotor: &Rotor) -> f32 {
        (self.mic[0].now.hypot(self.mic[1].now) - rotor.radius).max(0.0)
    }

    /// `line` is the console's output, `amplified` the speaker amplifier's.
    #[inline]
    pub fn process(&mut self, line: f32, amplified: f32) -> [f32; 2] {
        let [low, _, high] = self.crossover.process(amplified);
        // With Q = 0.5 the inverted high-pass and the low-pass add up to an all-pass.
        let ring = self.horn_ring.process(-high)[1];
        let treble = self.horn_top.process(-high + 0.35 * ring)[0];
        let bass = low + 0.5 * self.drum_box.process(low)[1];
        let distance = self.distance.next();
        let (x, y) = (self.mic[0].next(), self.mic[1].next());
        let mics = [[-x, y], [x, y]];
        let near_horn = self.nearest(&self.horn.model);
        let near_drum = self.nearest(&self.drum.model);
        let horn = self.horn.process(treble, &mics, near_horn);
        let drum = self.drum.process(bass, &mics, near_drum);
        let (on, h, d) = (
            self.on.next(),
            self.balance[0].next(),
            self.balance[1].next(),
        );
        // About as loud as the organ without the speaker (matched on a chord, not physical).
        let level = distance * db(2.0);
        core::array::from_fn(|i| {
            let wet = level * (h * horn[i] + d * drum[i]);
            line + on * (wet - line)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{gap, golden};

    #[test]
    fn rotors_reach_the_measured_speeds_in_the_measured_times() {
        let sr = 48_000.0;
        let mut l = RotarySpeaker::new(sr);
        l.set_speed(Speed::Fast);
        let mut reached = [0.0; 2];
        for n in 0..(8.0 * sr) as usize {
            l.process(0.0, 0.0);
            for (t, (hz, m)) in reached.iter_mut().zip(l.speeds().iter().zip([HORN, DRUM])) {
                if *t == 0.0 && *hz > m.slow_hz + 0.95 * (m.fast_hz - m.slow_hz) {
                    *t = n as f64 / sr;
                }
            }
        }
        assert!((reached[0] - 0.9).abs() < 0.05, "{reached:?}");
        assert!((reached[1] - 5.5).abs() < 0.1, "{reached:?}");
        l.set_speed(Speed::Stop);
        for _ in 0..(30.0 * sr) as usize {
            l.process(0.0, 0.0);
        }
        assert!(l.speeds().iter().all(|hz| *hz < 1e-3));
    }

    /// Wherever the microphones stand, turning them or the rotors never makes a spike: the loudest
    /// moment stays near that of the default place.
    #[test]
    fn no_place_of_the_microphones_makes_a_spike() {
        let sr = 48_000.0;
        let peak = |radius: f32, distance: f32, spread: f32| {
            let mut r = RotarySpeaker::new(sr);
            r.set_distance(distance);
            r.set_spread(spread);
            r.set_radius(radius);
            r.set_speed(Speed::Fast);
            r.reset();
            (0..14_400)
                .map(|n| {
                    let x = (TAU * 1_000.0 * n as f64 / sr).sin() as f32;
                    let [a, b] = r.process(x, x);
                    assert!(a.is_finite() && b.is_finite());
                    a.abs().max(b.abs())
                })
                .fold(0.0, f32::max)
        };
        let usual = peak(1.0, 0.45, 0.7);
        for (radius, bound) in [(1.0, 2.0), (2.0, 4.0)] {
            for (distance, spread) in (0..=24).flat_map(|d| (0..=4).map(move |s| (d, s))) {
                let (d, s) = (0.3 + 0.05 * distance as f32, 0.25 * spread as f32);
                let loud = peak(radius, d, s) / usual;
                assert!(loud < bound, "radius × {radius}, {d} m, spread {s}: {loud}");
            }
        }
    }

    /// A source of a side wall's mirror image can pass through a microphone.
    #[test]
    fn a_microphone_in_a_mirrored_orbit_stays_finite() {
        let mut r = RotorState::new(DRUM, 48_000.0);
        r.hz = 0.0;
        r.target = 0.0;
        for &[_, sx, _, sy, _] in r.paths {
            for turn in 0..64 {
                r.angle = f64::from(turn) / 64.0;
                let (sin, cos) = ((r.angle * TAU) as f32).sin_cos();
                for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                    let at = r.model.radius;
                    let mic = [sx + x * at * cos, sy + y * at * sin];
                    let out = r.process(1.0, &[mic, mic], 0.0);
                    assert!(out.iter().all(|x| x.is_finite()), "{mic:?}");
                }
            }
        }
    }

    /// Turning the microphones moves them on a chord, nearer to the rotors than before and after.
    #[test]
    fn the_travel_time_follows_the_microphones_all_the_way() {
        let mut r = RotarySpeaker::new(48_000.0);
        r.set_distance(0.3);
        r.set_spread(0.0);
        r.set_radius(1.2);
        r.reset();
        r.set_balance(-1.0);
        r.reset();
        r.set_spread(1.0);
        let mut drum = RotorState::new(DRUM, 48_000.0);
        drum.model.radius = 1.2 * DRUM.radius;
        let mut crossover = Svf::new(CROSSOVER_HZ, 0.5, 48_000.0);
        let mut boxed = Svf::new(110.0, 1.2, 48_000.0);
        let mut loudest = 0f32;
        for i in 0..48_000 {
            let x = (i as f32 * 0.03).sin();
            let out = r.process(0.0, x);
            let [low, ..] = crossover.process(x);
            let bass = low + 0.5 * boxed.process(low)[1];
            let [x, y] = r.mic.map(|m| m.now);
            let near = x.hypot(y) - drum.model.radius;
            let wanted = drum.process(bass, &[[-x, y], [x, y]], near.max(0.0));
            for (out, wanted) in out.iter().zip(wanted) {
                let wanted = r.distance.now * db(2.0) * wanted;
                assert!((out - wanted).abs() < 1e-4, "{i}: {out}, not {wanted}");
                loudest = loudest.max(wanted.abs());
            }
        }
        assert!(loudest > 0.1, "{loudest}");
    }

    /// All paths of both rotors at full speed, against Julia, which solves for the moment at which
    /// each sound was sent out. The engine takes the rotor's present place instead, so the error
    /// grows with the pitch.
    #[test]
    fn rotors_match_the_reference() {
        let sr = 48_000.0;
        let (hz, _) = golden("rotor.hz", 1);
        let (times, _) = golden("rotor.times", 1);
        let (mics, _) = golden("rotor.mics", 2);
        let (waves, _) = golden("rotor.wave", 2);
        let mut waves = waves.chunks(times.len());
        let mics: Vec<_> = mics.chunks(2).map(|m| [m[0] as f32, m[1] as f32]).collect();
        let places = mics
            .iter()
            .flat_map(|mic| hz.iter().map(move |hz| (*mic, *hz)));
        for model in [HORN, DRUM] {
            for (mic, hz) in places.clone() {
                let mut rotor = RotorState::new(model, sr);
                rotor.set_speed(Speed::Fast);
                rotor.reset();
                let near = mic[0].hypot(mic[1]) - model.radius;
                let out: Vec<f64> = (0..=times[times.len() - 1] as usize)
                    .map(|n| {
                        let x = (TAU * hz * n as f64 / sr).sin() as f32;
                        rotor.process(x, &[mic, mic], near)[0].into()
                    })
                    .collect();
                let got: Vec<f64> = times.iter().map(|&n| out[n as usize]).collect();
                let gap = gap(&got, waves.next().unwrap());
                assert!(gap < 0.05, "{} m, {mic:?}, {hz} Hz: {gap}", model.radius);
            }
        }
    }

    /// The pitch of the direct path, from the output's zero crossings, against the closed form
    /// ±2πΩr/c.
    #[test]
    fn doppler_matches_the_closed_form() {
        let sr = 48_000.0;
        let mut rotor = RotorState::new(HORN, sr);
        rotor.paths = &PATHS[..1];
        rotor.set_speed(Speed::Fast);
        rotor.reset();
        let mic = [2.0, 0.0];
        let hz = 1_000.0;
        let (mut before, mut crossing) = (0.0f64, None);
        let (mut most, mut least) = (0.0f64, f64::MAX);
        for n in 0..sr as usize {
            let x = (TAU * hz * n as f64 / sr).sin() as f32;
            let y = f64::from(rotor.process(x, &[mic, mic], 1.85)[0]);
            if n > 4_800 && before < 0.0 && y >= 0.0 {
                let at = n as f64 - y / (y - before);
                if let Some(last) = crossing {
                    let f = sr / (at - last);
                    most = most.max(f);
                    least = least.min(f);
                }
                crossing = Some(at);
            }
            before = y;
        }
        let peak = TAU * HORN.fast_hz * f64::from(HORN.radius / SOUND_SPEED);
        for (got, want) in [(most, 1.0 + peak), (least, 1.0 - peak)] {
            assert!(
                (got / hz - want).abs() < 0.12 * peak,
                "{got} Hz, want ×{want}"
            );
        }
    }

    #[test]
    fn interpolation_is_exact_for_a_cubic() {
        let mut r = RotorState::new(HORN, 48_000.0);
        let p = |t: f32| 0.5 + 0.1 * t - 0.02 * t * t + 0.003 * t * t * t;
        for (n, x) in r.line[..32].iter_mut().enumerate() {
            *x = [p(n as f32 - 20.0); 2];
        }
        r.write = 32;
        for delay in [1.0f32, 1.3, 2.5, 4.99] {
            // `delay` 1 is the newest but one: 30 − 20 = 10 at delay 1.
            let want = p(11.0 - delay);
            assert!((r.read(delay)[0] - want).abs() < 1e-4, "{delay}");
        }
    }
}
