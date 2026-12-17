//! T-079 D1 listening-study kernels. Setup owns all allocation.
use std::array::from_fn;
use std::ops::{Add, Mul, Neg, Sub};

const DATA: &str = include_str!("../data/t079-params.txt");
pub const FRAMES: usize = 115200;

fn records(tag: &str) -> impl Iterator<Item = std::str::SplitWhitespace<'static>> + '_ {
    DATA.lines().filter_map(move |line| {
        let mut row = line.split_whitespace();
        (row.next() == Some(tag)).then_some(row)
    })
}

fn parameters(name: &str) -> [f64; 15] {
    let mut row = records("params")
        .find_map(|mut row| (row.next() == Some(name)).then_some(row))
        .unwrap();
    from_fn(|_| row.next().unwrap().parse().unwrap())
}

pub trait Scalar:
    Copy
    + Default
    + Into<f64>
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Neg<Output = Self>
{
    fn cast(x: f64) -> Self;
}
impl Scalar for f32 {
    fn cast(x: f64) -> Self {
        x as f32
    }
}
impl Scalar for f64 {
    fn cast(x: f64) -> Self {
        x
    }
}

struct Delay<D> {
    data: Box<[D]>,
    pos: usize,
}
impl<D: Scalar> Delay<D> {
    fn new(len: usize) -> Self {
        Self {
            data: vec![D::default(); len].into_boxed_slice(),
            pos: 0,
        }
    }
    fn read<T: Scalar>(&self) -> T {
        T::cast(self.data[self.pos].into())
    }
    fn push<T: Scalar>(&mut self, x: T) {
        self.data[self.pos] = D::cast(x.into());
        self.pos += 1;
        if self.pos == self.data.len() {
            self.pos = 0;
        }
    }
    fn heap(&self) -> usize {
        size_of_val(&*self.data)
    }
}

fn lengths<const N: usize>(rate: f64, long: bool) -> [usize; N] {
    fn gcd(mut a: usize, mut b: usize) -> usize {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    }
    let span = if long { 0.087 } else { 0.040 };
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

fn masks(n: usize) -> [usize; 2] {
    match n {
        16 => [0x596a, 0x3ca6],
        8 => [0xf, 0x33],
        _ => panic!("unsupported FDN order"),
    }
}

/// D stores delayed samples, T is arithmetic and filter state precision.
pub struct FdnRoom<D, T, const N: usize> {
    pre: Delay<D>,
    ap: [Delay<D>; 3],
    lines: [Delay<D>; N],
    eq: [[T; 5]; 7],
    memory: [[T; 2]; 7],
    gain: T,
    attenuation: [T; N],
    filters: [[[T; N]; 3]; 6],
    state: [[T; N]; 6],
}
pub type FdnRoomF32<const N: usize> = FdnRoom<f32, f32, N>;
pub type FdnRoomMixed<const N: usize> = FdnRoom<f32, f64, N>;
pub type FdnRoomF64<const N: usize> = FdnRoom<f64, f64, N>;

impl<D: Scalar, T: Scalar, const N: usize> FdnRoom<D, T, N> {
    pub fn new(fs: f64, long: bool, offline_gauge: bool) -> Self {
        assert!(fs >= 44100. && (!long || N == 16));
        let p = parameters(match (N, long) {
            (16, true) => "f16long_early24",
            (16, false) => "f16_early24",
            (8, false) => "f8_early24",
            _ => panic!("unsupported FDN order"),
        });
        let m = lengths::<N>(fs, long);
        let lag = |t: f64| (t * fs).round_ties_even() as usize;
        let mut filters = [[[T::default(); N]; 3]; 6];
        for (k, f) in [100., 125., 300., 800., 2200., 5600.]
            .into_iter()
            .enumerate()
        {
            for (i, &len) in m.iter().enumerate() {
                let g = (-softplus(p[k + 1]) * (len as f64 / fs)).exp();
                for (j, q) in shelf(f, fs, g, k == 0).into_iter().enumerate() {
                    filters[k][j][i] = T::cast(q);
                }
            }
        }
        Self {
            pre: Delay::new(lag(0.012) + 24 * usize::from(offline_gauge)),
            ap: [0.00131, 0.00287, 0.00523].map(|t| Delay::new(lag(t))),
            lines: m.map(Delay::new),
            gain: T::cast(softplus(p[14])),
            attenuation: m.map(|len| {
                T::cast((-(3. * 10f64.ln() / 20. + softplus(p[0])) * (len as f64 / fs)).exp())
            }),
            eq: from_fn(|k| section(k, fs, p[k + 7].exp()).map(T::cast)),
            memory: [[T::default(); 2]; 7],
            filters,
            state: [[T::default(); N]; 6],
        }
    }
    fn tick(&mut self, input: T) -> [T; 2] {
        let mut x = self.pre.read::<T>() * self.gain;
        self.pre.push(input);
        for (&[b, c, d, e, f], mem) in self.eq.iter().zip(&mut self.memory) {
            let y = b * x + mem[0];
            *mem = [c * x - e * y + mem[1], d * x - f * y];
            x = y;
        }
        for ap in &mut self.ap {
            let y = ap.read::<T>() - T::cast(0.65) * x;
            ap.push(x + T::cast(0.65) * y);
            x = y;
        }
        let mut w: [T; N] = from_fn(|i| self.lines[i].read());
        let out = masks(N).map(|mask| {
            w.iter().enumerate().fold(T::default(), |acc, (i, &y)| {
                acc + if mask >> i & 1 == 1 { y } else { -y }
            })
        });
        for (y, &a) in w.iter_mut().zip(&self.attenuation) {
            *y = *y * a;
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
        let scale = T::cast(1. / (N as f64).sqrt());
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.push(scale * (w[i] + if i % 2 == 0 { x } else { -x }));
        }
        out
    }
}

/// Includes inline storage (including coefficients and padding) and owned sample arrays.
/// Excludes allocator overhead.
pub trait Process {
    fn state_bytes(&self) -> usize;
    fn sample(&mut self, input: f64) -> [f64; 2];
    fn process_block(&mut self, input: &[f32], left: &mut [f32], right: &mut [f32]) {
        assert_eq!(input.len(), left.len());
        assert_eq!(input.len(), right.len());
        for ((&x, l), r) in input.iter().zip(left).zip(right) {
            let [a, b] = self.sample(x.into());
            *l = a as f32;
            *r = b as f32;
        }
    }
}
impl<D: Scalar, T: Scalar, const N: usize> Process for FdnRoom<D, T, N> {
    fn state_bytes(&self) -> usize {
        size_of_val(self)
            + self.pre.heap()
            + self
                .ap
                .iter()
                .chain(&self.lines)
                .map(Delay::heap)
                .sum::<usize>()
    }
    fn sample(&mut self, x: f64) -> [f64; 2] {
        self.tick(T::cast(x)).map(Into::into)
    }
}

struct EarlyChannel<T> {
    lag: [usize; 24],
    frac: [T; 24],
    gain: [T; 24],
    b: [T; 24],
    c: [T; 24],
    e: [T; 24],
    state: [T; 24],
}
pub struct Early24<T> {
    ring: Box<[T]>,
    pos: usize,
    channels: [EarlyChannel<T>; 2],
}
pub type Early24F32 = Early24<f32>;
pub type Early24F64 = Early24<f64>;
impl<T: Scalar> Early24<T> {
    pub fn new(fs: f64, offline_gauge: bool) -> Self {
        let mut rows = records("tap");
        let params: [[f64; 7]; 24] = from_fn(|_| {
            let mut row = rows.next().unwrap();
            from_fn(|_| row.next().unwrap().parse().unwrap())
        });
        let mut maxlen = 0;
        let channels = from_fn(|ch| {
            let mut lag = [0usize; 24];
            let mut frac = [T::default(); 24];
            let mut gain = [T::default(); 24];
            let mut b = [T::default(); 24];
            let mut c = [T::default(); 24];
            let mut e = [T::default(); 24];
            for i in 0..24 {
                let p = params[i];
                let delay = p[ch] * fs + if offline_gauge { 24. } else { 0. };
                lag[i] = delay as usize;
                maxlen = maxlen.max(lag[i] + 2);
                frac[i] = T::cast(delay.fract());
                gain[i] = T::cast(p[ch + 2] * p[4]);
                let coeff = shelf(p[6], fs, p[5], false).map(T::cast);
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
                state: [T::default(); 24],
            }
        });
        Self {
            ring: vec![T::default(); maxlen.next_power_of_two()].into_boxed_slice(),
            pos: 0,
            channels,
        }
    }
}
impl<T: Scalar> Process for Early24<T> {
    fn state_bytes(&self) -> usize {
        size_of_val(self) + size_of_val(&*self.ring)
    }
    fn sample(&mut self, input: f64) -> [f64; 2] {
        let mask = self.ring.len() - 1;
        let pos = self.pos;
        let ring = &mut *self.ring;
        ring[pos] = T::cast(input);
        let one = T::cast(1.);
        let mut out = [T::default(); 2];
        for (ch, sum) in self.channels.iter_mut().zip(&mut out) {
            let mut x = [T::default(); 24];
            for i in 0..24 {
                let index = pos.wrapping_sub(ch.lag[i]);
                let a = ring[index & mask];
                let b = ring[index.wrapping_sub(1) & mask];
                x[i] = ch.gain[i] * ((one - ch.frac[i]) * a + ch.frac[i] * b);
            }
            let mut acc = T::default();
            for i in 0..24 {
                let y = ch.b[i] * x[i] + ch.state[i];
                ch.state[i] = ch.c[i] * x[i] - ch.e[i] * y;
                acc = acc + y;
            }
            *sum = acc;
        }
        self.pos = (pos + 1) & mask;
        out.map(Into::into)
    }
}

pub struct SsmRoom<D, T, const N: usize> {
    early: Early24<D>,
    late: FdnRoom<D, T, N>,
}
pub type SsmRoomF32<const N: usize> = SsmRoom<f32, f32, N>;
pub type SsmRoomMixed<const N: usize> = SsmRoom<f32, f64, N>;
pub type SsmRoomF64<const N: usize> = SsmRoom<f64, f64, N>;
impl<D: Scalar, T: Scalar, const N: usize> SsmRoom<D, T, N> {
    pub fn new(fs: f64, long: bool, offline_gauge: bool) -> Self {
        Self {
            early: Early24::new(fs, offline_gauge),
            late: FdnRoom::new(fs, long, offline_gauge),
        }
    }
}
impl<D: Scalar, T: Scalar, const N: usize> Process for SsmRoom<D, T, N> {
    fn state_bytes(&self) -> usize {
        size_of_val(self) + self.early.state_bytes() - size_of_val(&self.early)
            + self.late.state_bytes()
            - size_of_val(&self.late)
    }
    fn sample(&mut self, input: f64) -> [f64; 2] {
        let a = self.early.sample(input);
        let b = self.late.tick(T::cast(input));
        from_fn(|i| (T::cast(a[i]) + b[i]).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FS: f64 = 48000.;

    fn golden(name: &str, mut room: impl Process) {
        let ir: Vec<_> = (0..FRAMES)
            .map(|i| room.sample(f64::from(i == 0)))
            .collect();
        let mut count = 0;
        for mut row in records("sample") {
            if row.next() != Some(name) {
                continue;
            }
            let i: usize = row.next().unwrap().parse().unwrap();
            for actual in ir[i] {
                let target: f64 = row.next().unwrap().parse().unwrap();
                assert!(
                    (actual - target).abs() < 1e-11,
                    "{name} {i} {actual} vs {target}"
                );
            }
            count += 1;
        }
        assert_eq!(count, 16);
        let target: f64 = records("energy")
            .find_map(|mut row| {
                (row.next() == Some(name)).then(|| row.next().unwrap().parse().unwrap())
            })
            .unwrap();
        let energy = ir.iter().flatten().map(|x| x * x).sum::<f64>();
        assert!(
            (energy - target).abs() < 1e-11,
            "{name} {energy} vs {target}"
        );
    }
    #[test]
    fn julia_checkpoints() {
        golden("early24", Early24F64::new(FS, true));
        golden("f16_early24", SsmRoomF64::<16>::new(FS, false, true));
        golden("f16long_early24", SsmRoomF64::<16>::new(FS, true, true));
        golden("f8_early24", SsmRoomF64::<8>::new(FS, false, true));
    }
    #[test]
    fn d5_precision() {
        let mut reference = SsmRoomF64::<16>::new(FS, false, true);
        let mut single = SsmRoomF32::<16>::new(FS, false, true);
        let mut mixed = SsmRoomMixed::<16>::new(FS, false, true);
        let mut energy = [0.; 2];
        for i in 0..FRAMES {
            let x = f64::from(i == 0);
            let target = reference.sample(x);
            for (sum, y) in energy.iter_mut().zip([single.sample(x), mixed.sample(x)]) {
                for (a, b) in y.into_iter().zip(target) {
                    assert!((a - b).abs() < 1e-5);
                    *sum += (a - b).powi(2);
                }
            }
        }
        for sum in energy {
            assert!((sum / (2 * FRAMES) as f64).sqrt() < 1e-7);
        }
    }
    fn passive<const N: usize>(fs: f64, long: bool) {
        let mut room = FdnRoomF32::<N>::new(fs, long, false);
        for i in 0..N {
            let mut bound = room.attenuation[i];
            for [b, c, e] in &room.filters {
                assert!(e[i].abs() < 1.);
                // First-order squared magnitude is linear fractional in cos(w).
                let dc = (b[i] + c[i]) / (1. + e[i]);
                let hf = (b[i] - c[i]) / (1. - e[i]);
                bound *= dc.abs().max(hf.abs());
            }
            assert!(bound < 1.);
        }
        for i in 0..(fs * 2.5) as usize {
            for y in room.sample(f64::from(i == 0)) {
                assert!(y.is_finite());
                if i >= (fs * 2.4) as usize {
                    assert!(y.abs() < 1e-5);
                }
            }
        }
    }
    #[test]
    fn passive_at_all_rates() {
        for fs in [44100., FS, 96000., 192000.] {
            for ch in &Early24F32::new(fs, false).channels {
                for &e in &ch.e {
                    assert!(e.abs() < 1.);
                }
            }
            passive::<16>(fs, false);
            passive::<16>(fs, true);
            passive::<8>(fs, false);
        }
    }
    #[test]
    fn julia_line_lengths_and_onset() {
        for (fs, short, long, compact) in [
            (44100., 25411, 42015, 12711),
            (48000., 27675, 45721, 13837),
            (96000., 55295, 91401, 27639),
            (192000., 110589, 182769, 55279),
        ] {
            let a = lengths::<16>(fs, false);
            let b = lengths::<16>(fs, true);
            let c = lengths::<8>(fs, false);
            assert_eq!(a[0], b[0]);
            assert_eq!(a[0], c[0]);
            for (lines, expected) in [(&a[..], short), (&b[..], long), (&c[..], compact)] {
                assert_eq!(lines.iter().sum::<usize>(), expected);
            }
        }
    }

    #[test]
    fn block_boundaries_preserve_the_offline_impulse() {
        let mut room = SsmRoomMixed::<16>::new(FS, true, true);
        let mut scalar = SsmRoomMixed::<16>::new(FS, true, true);
        let mut input = [0.; 128];
        input[0] = 1.;
        let mut l = [0.; 128];
        let mut r = [0.; 128];
        for _ in 0..96 {
            room.process_block(&input, &mut l, &mut r);
            for i in 0..128 {
                assert_eq!(
                    [l[i], r[i]],
                    scalar.sample(input[i].into()).map(|y| y as f32)
                );
            }
            input[0] = 0.;
        }
    }

    #[test]
    fn orthogonal_masks() {
        for n in [8, 16] {
            let [l, r] = masks(n);
            let dot = |a: usize, b: usize| n as i32 - 2 * (a ^ b).count_ones() as i32;
            let input = 0x5555 & ((1 << n) - 1);
            assert_eq!(dot(l, r), 0);
            assert_eq!(dot(l, input) * dot(r, input), 0);
        }
    }
    fn shift(mut offline: impl Process, mut zero: impl Process) {
        for i in 0..24 {
            assert_eq!(offline.sample(f64::from(i == 0)), [0.; 2]);
        }
        for i in 0..16000 {
            let a = offline.sample(0.);
            let b = zero.sample(f64::from(i == 0));
            for (x, y) in a.into_iter().zip(b) {
                assert!((x - y).abs() < 1e-12);
            }
        }
    }
    #[test]
    fn latency() {
        shift(Early24F64::new(FS, true), Early24F64::new(FS, false));
        shift(
            FdnRoomF64::<16>::new(FS, false, true),
            FdnRoomF64::<16>::new(FS, false, false),
        );
    }
    #[test]
    fn nyquist_guards_bypass_above_limit() {
        for fs in [16000., 44100., FS] {
            for f in [0.45 * fs, 0.49 * fs, 22000.] {
                assert_eq!(shelf(f, fs, 0.5, false), [1., 0., 0.]);
                assert_eq!(shelf(f, fs, 0.5, true), [1., 0., 0.]);
            }
        }
        // Peaking sections (k = 1..=5, up to 4000 Hz) and high-shelf (k = 6, 5657 Hz) bypass below Nyquist guard.
        assert_eq!(section(5, 8000., 2.0), [1., 0., 0., 0., 0.]);
        assert_eq!(section(6, 12000., 2.0), [1., 0., 0., 0., 0.]);
    }
    #[test]
    fn decay_with_ftz() {
        let mut room = SsmRoomF32::<16>::new(FS, false, false);
        let old = crate::ftz::enable();
        let mut previous = f64::INFINITY;
        for second in 0..26 {
            let mut energy = 0.;
            for i in 0..48000 {
                for y in room.sample(f64::from(i == 0 && second == 0)) {
                    assert!(
                        !(y as f32).is_subnormal(),
                        "subnormal output at second {second}"
                    );
                    energy += y * y;
                }
            }
            assert!(energy.is_finite() && energy <= previous);
            previous = energy;
        }
        crate::ftz::restore(old);
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        {
            assert_eq!(
                previous, 0.0,
                "expected FTZ to flush decaying tail to exact zero"
            );
            for ch in &room.early.channels {
                for &s in &ch.state {
                    assert!(!s.is_subnormal());
                }
            }
            for s in room.late.state.iter().flatten() {
                assert!(!s.is_subnormal());
            }
        }
        assert!(previous < 1e-65);
    }
}
