//! Passive sixteen-line feedback delay network and sparse early reflections.
use std::array::from_fn;

use super::RoomError;

const N: usize = 16;
const MASKS: [usize; 2] = [0x596a, 0x3ca6];

#[derive(Clone, Debug)]
pub struct SsmEarlyTap {
    pub delay_l: f64,
    pub delay_r: f64,
    pub gain_l: f64,
    pub gain_r: f64,
    pub dc: f64,
    pub hf: f64,
    pub fc_hz: f64,
}

impl SsmEarlyTap {
    fn valid(&self) -> bool {
        (0. ..=1.).contains(&self.delay_l)
            && (0. ..=1.).contains(&self.delay_r)
            && self.gain_l.is_finite()
            && self.gain_r.is_finite()
            && self.dc.is_finite()
            && self.dc > 0.
            && self.hf > 0.
            && self.hf <= 1.
            && self.fc_hz.is_finite()
            && self.fc_hz > 0.
    }
}

#[derive(Clone, Debug)]
pub struct SsmRoomSetup {
    pub fdn_params: [f64; 15],
    pub early_taps: [SsmEarlyTap; 24],
}

impl SsmRoomSetup {
    pub fn parse(text: &str) -> Result<Self, RoomError> {
        fn numbers<const M: usize>(
            mut row: std::str::SplitWhitespace<'_>,
        ) -> Result<[f64; M], RoomError> {
            let mut values = [0.; M];
            for value in &mut values {
                *value = row
                    .next()
                    .and_then(|token| token.parse::<f64>().ok())
                    .filter(|value| value.is_finite())
                    .ok_or(RoomError::InvalidSetup("expected finite SSM number"))?;
            }
            if row.next().is_some() {
                return Err(RoomError::InvalidSetup("extra SSM field"));
            }
            Ok(values)
        }

        let mut params = None;
        let mut taps = Vec::with_capacity(24);
        for line in text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let mut row = line.split_whitespace();
            match row.next() {
                Some("params") if params.is_none() => params = Some(numbers(row)?),
                Some("tap") if taps.len() < 24 => {
                    let [delay_l, delay_r, gain_l, gain_r, dc, hf, fc_hz] = numbers(row)?;
                    let tap = SsmEarlyTap {
                        delay_l,
                        delay_r,
                        gain_l,
                        gain_r,
                        dc,
                        hf,
                        fc_hz,
                    };
                    if !tap.valid() {
                        return Err(RoomError::InvalidSetup("invalid early reflection"));
                    }
                    taps.push(tap);
                }
                _ => return Err(RoomError::InvalidSetup("unexpected SSM record")),
            }
        }
        Ok(Self {
            fdn_params: params.ok_or(RoomError::InvalidSetup("missing SSM parameters"))?,
            early_taps: taps
                .try_into()
                .map_err(|_| RoomError::InvalidSetup("expected 24 SSM taps"))?,
        })
    }
}

#[derive(Clone, Debug)]
struct Delay {
    data: Box<[f32]>,
    pos: usize,
}
impl Delay {
    fn new(len: usize) -> Self {
        Self {
            data: vec![0.; len].into_boxed_slice(),
            pos: 0,
        }
    }
    fn read(&self) -> f32 {
        self.data[self.pos]
    }
    fn push(&mut self, x: f32) {
        self.data[self.pos] = x;
        self.pos += 1;
        if self.pos == self.data.len() {
            self.pos = 0;
        }
    }
    fn heap(&self) -> usize {
        size_of_val(&*self.data)
    }
}

fn lengths(rate: f64) -> [usize; N] {
    fn gcd(mut a: usize, mut b: usize) -> usize {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    }
    let span = 0.040;
    let mut m = [0; N];
    for i in 0..N {
        let t = 0.016
            + span * i as f64 / (N - 1) as f64
            + 0.00094 * (std::f64::consts::PI * (i as f64 * 0.763)).sin();
        let mut k = (rate * t).round_ties_even() as usize;
        while m[..i].iter().any(|&v| gcd(v, k) > 1) {
            k += 1;
        }
        m[i] = k;
    }
    m
}
fn softplus(x: f64) -> f64 {
    x.max(0.) + (-x.abs()).exp().ln_1p()
}
fn shelf(f: f64, fs: f64, g: f64, low: bool) -> [f64; 3] {
    if f >= 0.45 * fs {
        return [1., 0., 0.];
    }
    let t = (std::f64::consts::PI * (f / fs)).tan();
    let (a, b) = if low { (g * t, 1.) } else { (t, g) };
    [(a + b) / (1. + t), (a - b) / (1. + t), (t - 1.) / (1. + t)]
}
fn section(k: usize, fs: f64, g: f64) -> [f64; 5] {
    let f = [88., 125., 250., 500., 2000., 4000., 5657.][k];
    if k == 0 || k == 6 {
        let [b, c, e] = shelf(f, fs, g, k == 0);
        return [b, c, 0., e, 0.];
    }
    if f >= 0.45 * fs {
        return [1., 0., 0., 0., 0.];
    }
    let (s, c) = (std::f64::consts::PI * (2. * f / fs)).sin_cos();
    let a = g.sqrt();
    let h = s / 2.;
    let d = 1. + h / a;
    [
        (1. + h * a) / d,
        -2. * c / d,
        (1. - h * a) / d,
        -2. * c / d,
        (1. - h / a) / d,
    ]
}

#[derive(Clone, Debug)]
struct FdnRoom {
    pre: Delay,
    ap: [Delay; 3],
    lines: [Delay; N],
    eq: [[f64; 5]; 7],
    memory: [[f64; 2]; 7],
    gain: f64,
    attenuation: [f32; N],
    filters: [[[f32; N]; 3]; 6],
    state: [[f32; N]; 6],
}
impl FdnRoom {
    /// Mono tonal EQ. Runs in `f64`: its low-frequency poles sit close to z = 1 at high rates,
    /// where `f32` rounding noise would rise to about -73 dB (192 kHz).
    fn equalize(&mut self, input: f32) -> f64 {
        let mut x = f64::from(input) * self.gain;
        for (&[b, c, d, e, f], mem) in self.eq.iter().zip(&mut self.memory) {
            let y = b * x + mem[0];
            *mem = [c * x - e * y + mem[1], d * x - f * y];
            x = y;
        }
        x
    }

    fn tick(&mut self, input: f32) -> [f32; 2] {
        let delayed = self.pre.read();
        self.pre.push(input);
        let mut x = self.equalize(delayed) as f32;
        for ap in &mut self.ap {
            let y = ap.read() - 0.65 * x;
            ap.push(x + 0.65 * y);
            x = y;
        }
        let mut w: [f32; N] = from_fn(|i| self.lines[i].read());
        let out = MASKS.map(|mask| {
            w.iter().enumerate().fold(0., |acc, (i, &y)| {
                acc + if mask >> i & 1 == 1 { y } else { -y }
            })
        });
        for (y, &a) in w.iter_mut().zip(&self.attenuation) {
            *y *= a;
        }
        // Section-major layout allows independent SIMD lanes across delay lines.
        for ([b, c, e], mem) in self.filters.iter().zip(&mut self.state) {
            for i in 0..N {
                let y = b[i] * w[i] + mem[i];
                mem[i] = c[i] * w[i] - e[i] * y;
                w[i] = y;
            }
        }
        let mut h = 1;
        while h < N {
            for pair in w.chunks_exact_mut(2 * h) {
                let (lo, hi) = pair.split_at_mut(h);
                for (a, b) in lo.iter_mut().zip(hi) {
                    (*a, *b) = (*a + *b, *a - *b);
                }
            }
            h *= 2;
        }
        let scale = 0.25;
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.push(scale * (w[i] + if i % 2 == 0 { x } else { -x }));
        }
        out
    }
}

#[derive(Clone, Debug)]
struct EarlyChannel {
    lag: [usize; 24],
    frac: [f32; 24],
    gain: [f32; 24],
    b: [f32; 24],
    c: [f32; 24],
    e: [f32; 24],
    state: [f32; 24],
}
#[derive(Clone, Debug)]
struct Early24 {
    ring: Box<[f32]>,
    pos: usize,
    channels: [EarlyChannel; 2],
}
impl Early24 {
    fn new(taps: &[SsmEarlyTap; 24], fs: f64, offset: usize) -> Result<(Self, usize), RoomError> {
        let mut maxlen = 0;
        let channels = from_fn(|ch| {
            let mut lag = [0usize; 24];
            let mut frac = [0.; 24];
            let mut gain = [0.; 24];
            let mut b = [0.; 24];
            let mut c = [0.; 24];
            let mut e = [0.; 24];
            for i in 0..24 {
                let tap = &taps[i];
                let delay = [tap.delay_l, tap.delay_r][ch] * fs;
                lag[i] = delay as usize + offset;
                maxlen = maxlen.max(lag[i] + 2);
                frac[i] = delay.fract() as f32;
                gain[i] = ([tap.gain_l, tap.gain_r][ch] * tap.dc) as f32;
                let coeff = shelf(tap.fc_hz, fs, tap.hf, false).map(|value| value as f32);
                b[i] = coeff[0];
                c[i] = coeff[1];
                e[i] = coeff[2];
            }
            EarlyChannel {
                lag,
                frac,
                gain,
                b,
                c,
                e,
                state: [0.; 24],
            }
        });
        let capacity = maxlen
            .checked_next_power_of_two()
            .ok_or(RoomError::InvalidParameter)?;
        if channels.iter().any(|ch| {
            ch.gain.iter().any(|gain| !gain.is_finite()) || ch.e.iter().any(|pole| pole.abs() >= 1.)
        }) {
            return Err(RoomError::InvalidParameter);
        }
        Ok((
            Self {
                ring: vec![0.; capacity].into_boxed_slice(),
                pos: 0,
                channels,
            },
            maxlen,
        ))
    }

    fn tick(&mut self, input: f32) -> [f32; 2] {
        let mask = self.ring.len() - 1;
        let pos = self.pos;
        let ring = &mut *self.ring;
        ring[pos] = input;

        let mut out = [0.; 2];
        for (ch, sum) in self.channels.iter_mut().zip(&mut out) {
            let mut x = [0.; 24];
            for (i, sample) in x.iter_mut().enumerate() {
                let index = pos.wrapping_sub(ch.lag[i]);
                let a = ring[index & mask];
                let b = ring[index.wrapping_sub(1) & mask];
                *sample = ch.gain[i] * ((1. - ch.frac[i]) * a + ch.frac[i] * b);
            }
            let mut acc = 0.;
            for (i, sample) in x.into_iter().enumerate() {
                let y = ch.b[i] * sample + ch.state[i];
                ch.state[i] = ch.c[i] * sample - ch.e[i] * y;
                acc += y;
            }
            *sum = acc;
        }
        self.pos = (pos + 1) & mask;
        out
    }
}

/// Stereo wet room with fractional early reflections and a passive late tail.
#[derive(Clone, Debug)]
pub struct SsmRoom {
    early: Early24,
    late: FdnRoom,
    tail_samples: usize,
}

impl SsmRoom {
    pub fn new(setup: &SsmRoomSetup, sample_rate: f64) -> Result<Self, RoomError> {
        Self::new_with_gauge(setup, sample_rate, false)
    }

    /// Include the microphone model's 24-sample offset for offline comparisons.
    pub fn new_with_gauge(
        setup: &SsmRoomSetup,
        sample_rate: f64,
        offline_gauge: bool,
    ) -> Result<Self, RoomError> {
        let fs = sample_rate;
        let p = setup.fdn_params;
        if !(8_000. ..=768_000.).contains(&fs)
            || p.iter().any(|value| !value.is_finite())
            || setup.early_taps.iter().any(|tap| !tap.valid())
        {
            return Err(RoomError::InvalidParameter);
        }
        let offset = 24 * usize::from(offline_gauge);
        let m = lengths(fs);
        let lag = |seconds: f64| (seconds * fs).round_ties_even() as usize;
        let pre = lag(0.012);
        let ap = [0.00131, 0.00287, 0.00523].map(lag);
        if pre == 0 || ap.contains(&0) || m.contains(&0) {
            return Err(RoomError::InvalidParameter);
        }

        let attenuation =
            m.map(|len| (-(3. * 10f64.ln() / 20. + softplus(p[0])) * (len as f64 / fs)).exp());
        let mut filters = [[[0.; N]; 3]; 6];
        let mut alpha_min = f64::INFINITY;
        let shelves = [100., 125., 300., 800., 2200., 5600.];
        for (i, len) in m.into_iter().enumerate() {
            let tau = len as f64 / fs;
            let coefficients = from_fn::<_, 6, _>(|k| {
                shelf(shelves[k], fs, (-softplus(p[k + 1]) * tau).exp(), k == 0)
            });
            for (section, coefficients) in filters.iter_mut().zip(coefficients) {
                for (lane, q) in section.iter_mut().zip(coefficients) {
                    lane[i] = q as f32;
                }
            }

            let loop_gain = |cos: f64| {
                coefficients
                    .iter()
                    .fold(attenuation[i], |gain, &[b, c, e]| {
                        gain * ((b * b + c * c + 2. * b * c * cos).max(0.)
                            / (1. + e * e + 2. * e * cos))
                            .sqrt()
                    })
            };
            let mut max_gain = loop_gain(1.).max(loop_gain(-1.));
            for step in 0..256 {
                let hz = 10. * (fs / 20.).powf(f64::from(step) / 255.);
                max_gain = max_gain.max(loop_gain((std::f64::consts::TAU * hz / fs).cos()));
            }
            if max_gain >= 1. {
                return Err(RoomError::InvalidParameter);
            }
            alpha_min = alpha_min.min(-max_gain.ln() / tau);
        }

        let eq = from_fn(|k| section(k, fs, p[k + 7].exp()));
        let gain = softplus(p[14]);
        // The denominator must satisfy the second-order stability inequalities.
        if !gain.is_finite()
            || eq.iter().any(|&[b, c, d, e, f]| {
                ![b, c, d, e, f].iter().all(|q| q.is_finite()) || f.abs() >= 1. || 1. + f <= e.abs()
            })
        {
            return Err(RoomError::InvalidParameter);
        }
        let (early, early_minimum) = Early24::new(&setup.early_taps, fs, offset)?;
        let t60_max = 3. * 10f64.ln() / alpha_min;
        let max_delay_s = m.into_iter().max().unwrap() as f64 / fs;
        let tail = ((0.012 + max_delay_s + 1.5 * t60_max) * fs).ceil() as usize;
        Ok(Self {
            early,
            late: FdnRoom {
                pre: Delay::new(pre + offset),
                ap: ap.map(Delay::new),
                lines: m.map(Delay::new),
                eq,
                memory: [[0.; 2]; 7],
                gain,
                attenuation: attenuation.map(|value| value as f32),
                filters,
                state: [[0.; N]; 6],
            },
            tail_samples: (tail + offset).max(early_minimum).max(1),
        })
    }

    pub fn tail_samples(&self) -> usize {
        self.tail_samples
    }

    pub fn reset(&mut self) {
        for delay in std::iter::once(&mut self.late.pre)
            .chain(&mut self.late.ap)
            .chain(&mut self.late.lines)
        {
            delay.data.fill(0.);
            delay.pos = 0;
        }
        self.late.memory.fill([0.; 2]);
        self.late.state.fill([0.; N]);
        self.early.ring.fill(0.);
        self.early.pos = 0;
        for channel in &mut self.early.channels {
            channel.state.fill(0.);
        }
    }

    fn tick(&mut self, input: f32) -> [f32; 2] {
        let [a, b] = self.early.tick(input);
        let [c, d] = self.late.tick(input);
        [a + c, b + d]
    }

    /// Add wet samples to the output. Audio threads should run inside
    /// [`DenormalGuard::new()`](crate::DenormalGuard::new).
    pub fn process_add(&mut self, input: &[f32], [left, right]: [&mut [f32]; 2]) {
        assert_eq!(input.len(), left.len());
        assert_eq!(input.len(), right.len());
        for ((&sample, l), r) in input.iter().zip(left).zip(right) {
            let [a, b] = self.tick(sample);
            *l += a;
            *r += b;
        }
    }

    /// Inline storage plus owned sample buffers, excluding allocator overhead.
    pub fn state_bytes(&self) -> usize {
        size_of_val(self)
            + size_of_val(&*self.early.ring)
            + self.late.pre.heap()
            + self
                .late
                .ap
                .iter()
                .chain(&self.late.lines)
                .map(Delay::heap)
                .sum::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        DenormalGuard,
        room::{RoomSetup, RoomTail, SELECTED_SETUP, SELECTED_SSM_SETUP},
    };

    fn setup() -> SsmRoomSetup {
        SsmRoomSetup::parse(SELECTED_SSM_SETUP).unwrap()
    }

    #[test]
    fn rejects_malformed_records() {
        let good = SELECTED_SSM_SETUP;
        let params = good
            .lines()
            .find(|line| line.starts_with("params "))
            .unwrap();
        let tap = good.lines().find(|line| line.starts_with("tap ")).unwrap();
        let mut bad = vec![
            String::new(),
            good.replace(params, ""),
            good.replace(tap, ""),
            format!("{good}{params}\n"),
            format!("{good}{tap}\n"),
            format!("{good}unknown 0\n"),
            good.replace(params, &format!("{params} 0")),
            good.replace(tap, &format!("{tap} 0")),
            good.replace(params, "params 0"),
            good.replace(tap, "tap 0"),
        ];
        for record in [
            "tap NaN 0 1 1 1 1 1",
            "tap 0 Inf 1 1 1 1 1",
            "tap -0.1 0 1 1 1 1 1",
            "tap 0 1.1 1 1 1 1 1",
            "tap 0 0 1 1 0 1 1",
            "tap 0 0 1 1 1 0 1",
            "tap 0 0 1 1 1 1.1 1",
            "tap 0 0 1 1 1 1 0",
        ] {
            bad.push(good.replace(tap, record));
        }
        for input in bad {
            assert!(matches!(
                SsmRoomSetup::parse(&input),
                Err(RoomError::InvalidSetup(_))
            ));
        }
    }

    #[test]
    fn julia_checkpoints_and_energy() {
        let checkpoints = [
            (219, [9.407741450866034e-8, 0.4381899824479598]),
            (191, [0.3173415625550392, 0.0]),
            (687, [5.0444575143241955e-6, 0.2623698359946978]),
            (192, [0.2213853784300407, 0.0]),
            (673, [0.20782176239834288, 4.847447320778909e-93]),
            (893, [1.8209690580483907e-15, 0.17470059747016872]),
            (1367, [7.611404439785322e-33, 6.762325463708761e-41]),
            (1466, [-8.85887676655009e-5, -8.858102517914752e-5]),
            (2311, [0.004053501067230365, 0.0002893559089983863]),
            (4126, [-0.0042934584875255095, -0.00560960379882926]),
            (5101, [0.002355924412975619, -0.0043299026927482945]),
            (7899, [-0.0001928730206455624, 0.001857916943104634]),
            (11999, [-0.0002836126331716975, -0.0005446386926756449]),
            (24999, [0.0006711867961478721, 0.0002070207636782182]),
            (47999, [-3.657841439904379e-6, 3.5667315247560257e-7]),
            (109999, [-1.6408797178639185e-8, -6.543607142233968e-7]),
        ];
        let mut room = SsmRoom::new_with_gauge(&setup(), 48_000., true).unwrap();
        let ir: Vec<_> = (0..115_200).map(|i| room.tick(f32::from(i == 0))).collect();
        for (index, target) in checkpoints {
            let tol = if index >= 40_000 { 1e-7 } else { 1e-6 };
            for (actual, target) in ir[index].into_iter().zip(target) {
                let err = (f64::from(actual) - target).abs();
                assert!(
                    err < tol,
                    "sample {index}: {actual} vs {target} (err {err})"
                );
                if index >= 40_000 && target.abs() > 5e-7 {
                    assert!(
                        err / target.abs() < 1e-2,
                        "late sample {index}: {actual} vs {target}"
                    );
                }
            }
        }
        let energy: f64 = ir.iter().flatten().map(|&x| f64::from(x).powi(2)).sum();
        assert!((energy / 1.7005108974899323 - 1.).abs() < 1e-5);
        let tail = &ir[96_000..112_800];
        let tail_rms = (tail
            .iter()
            .flatten()
            .map(|&x| f64::from(x).powi(2))
            .sum::<f64>()
            / (2 * tail.len()) as f64)
            .sqrt();
        assert!(
            (tail_rms / 8.04e-7 - 1.).abs() < 0.02,
            "late tail RMS {tail_rms:.3e}"
        );
    }

    #[test]
    fn eq_keeps_f64_precision_at_high_sample_rates() {
        let setup = setup();
        for fs in [192_000., 768_000.] {
            let mut room = SsmRoom::new(&setup, fs).unwrap();
            let mut ref_mem = [[0.0_f64; 2]; 7];
            let ref_eq: [[f64; 5]; 7] = from_fn(|k| section(k, fs, setup.fdn_params[k + 7].exp()));
            let ref_gain = softplus(setup.fdn_params[14]);
            let mut sig_sq = 0.0_f64;
            let mut err_sq = 0.0_f64;
            for n in 0..4096 {
                let t = n as f64 / fs;
                let input = (0.4 * (std::f64::consts::TAU * 100. * t).sin()
                    + 0.3 * (std::f64::consts::TAU * 200. * t).sin()
                    + 0.2 * (std::f64::consts::TAU * 300. * t).sin())
                    as f32;
                let x_actual = room.late.equalize(input);
                let mut x_ref = f64::from(input) * ref_gain;
                for (&[b, c, d, e, f], mem) in ref_eq.iter().zip(&mut ref_mem) {
                    let y = b * x_ref + mem[0];
                    *mem = [c * x_ref - e * y + mem[1], d * x_ref - f * y];
                    x_ref = y;
                }
                sig_sq += x_ref * x_ref;
                err_sq += (x_actual - x_ref).powi(2);
            }
            assert!(sig_sq > 0.);
            assert!(
                err_sq <= sig_sq * 1e-24,
                "EQ error at {fs} Hz: err_sq={err_sq:.3e}, sig_sq={sig_sq:.3e}"
            );
        }
    }

    #[test]
    fn exact_gauge_shift() {
        let mut offline = SsmRoom::new_with_gauge(&setup(), 48_000., true).unwrap();
        let mut online = SsmRoom::new(&setup(), 48_000.).unwrap();
        assert_eq!(offline.tail_samples(), online.tail_samples() + 24);
        for i in 0..24 {
            assert_eq!(offline.tick(f32::from(i == 0)), [0.; 2]);
        }
        for i in 0..16_000 {
            assert_eq!(offline.tick(0.), online.tick(f32::from(i == 0)));
        }
        assert_eq!(lengths(48_000.).iter().sum::<usize>(), 27_675);
    }

    #[test]
    fn stable_at_host_rates() {
        let _guard = DenormalGuard::new();
        let setup = setup();
        for fs in [
            8_000., 22_050., 44_100., 48_000., 96_000., 192_000., 384_000., 768_000.,
        ] {
            let mut room = SsmRoom::new(&setup, fs).unwrap();
            for channel in &room.early.channels {
                assert!(channel.e.iter().all(|pole| pole.abs() < 1.));
            }
            for i in 0..N {
                let mut bound = room.late.attenuation[i];
                for [b, c, e] in &room.late.filters {
                    assert!(e[i].abs() < 1.);
                    let dc = (b[i] + c[i]) / (1. + e[i]);
                    let hf = (b[i] - c[i]) / (1. - e[i]);
                    bound *= dc.abs().max(hf.abs());
                }
                assert!(bound < 1.);
            }
            for i in 0..(3.1 * fs) as usize {
                for sample in room.tick(f32::from(i == 0)) {
                    assert!(sample.is_finite());
                    if i >= (3.0 * fs) as usize {
                        assert!(sample.abs() < 1e-5);
                    }
                }
            }
        }
        for fs in [0., -48_000., f64::NAN, f64::INFINITY, 4_000., 1_000_000.] {
            assert!(matches!(
                SsmRoom::new(&setup, fs),
                Err(RoomError::InvalidParameter)
            ));
        }
    }

    #[test]
    fn nyquist_guards_and_masks() {
        for low in [true, false] {
            for hz in [3_600., 3_900., 22_000.] {
                assert_eq!(shelf(hz, 8_000., 0.5, low), [1., 0., 0.]);
            }
        }
        for k in [5, 6] {
            assert_eq!(section(k, 8_000., 2.), [1., 0., 0., 0., 0.]);
        }
        let [l, r] = MASKS;
        let dot = |a: usize, b: usize| 16 - 2 * (a ^ b).count_ones() as i32;
        assert_eq!(dot(l, r), 0);
        assert_eq!(dot(l, 0x5555) * dot(r, 0x5555), 0);
    }

    #[test]
    fn additive_block_processing_and_reset() {
        let initial = SsmRoom::new(&setup(), 48_000.).unwrap();
        let mut scalar = initial.clone();
        let mut input = vec![0.; 16_000];
        input[0] = 1.;
        let expected: Vec<_> = input.iter().map(|&x| scalar.tick(x)).collect();
        for block in [1, 7, 13, 64, 128] {
            let mut room = initial.clone();
            for _ in 0..2 {
                let mut l = vec![0.125; input.len()];
                let mut r = vec![-0.25; input.len()];
                for ((input, l), r) in input
                    .chunks(block)
                    .zip(l.chunks_mut(block))
                    .zip(r.chunks_mut(block))
                {
                    room.process_add(input, [l, r]);
                }
                for ((l, r), &[a, b]) in l.into_iter().zip(r).zip(&expected) {
                    assert_eq!([l, r], [0.125 + a, -0.25 + b]);
                }
                room.reset();
            }
        }
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    fn decay_with_ftz() {
        let _guard = DenormalGuard::new();
        let mut room = SsmRoom::new(&setup(), 48_000.).unwrap();
        let mut last = [0.; 2];
        for i in 0..26 * 48_000 {
            last = room.tick(f32::from(i == 0));
            assert!(last.iter().all(|x| x.is_finite() && !x.is_subnormal()));
        }
        assert_eq!(last, [0.; 2]);
    }

    #[test]
    fn ssm_is_not_a_convolution_kernel() {
        assert_eq!("ssm".parse(), Ok(RoomTail::Ssm));
        assert_eq!(RoomTail::Ssm.as_str(), "ssm");
        assert_eq!(RoomTail::Ssm.cut_db(), None);
        let setup = RoomSetup::parse(SELECTED_SETUP).unwrap();
        assert!(matches!(
            setup.octave_wet_kernel_with_tail(48_000., RoomTail::Ssm),
            Err(RoomError::InvalidParameter)
        ));
    }
}
