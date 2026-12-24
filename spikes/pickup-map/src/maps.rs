//! Bell-shaped maps `P(u)` of the position `u` in units of the bell's width, `P(0) = 1`, and
//! their first-order ADAA: the mean of `P` over the segment from the previous position to this.
//!
//! The textbook form `(F(a) - F(b)) / (a - b)` divides two small differences when the tine is
//! slow, and needs a fallback. Both families here have an equal form without one:
//!
//! - **Algebraic** `P = (1 + u²)^(-3/2)` (the field of a small loop along its axis), with
//!   `s = √(1 + u²)`: `(1 + sₐ s_b - a b) / ((sₐ + s_b) sₐ s_b)`. No branch, and `s_b` is the
//!   previous sample's `sₐ`.
//! - **Lorentz** `P = 1 / (1 + u²)`: the angle between `(1, a)` and `(1, b)` over `a - b`, that
//!   is `atan2(|a - b|, 1 + a b) / |a - b|`.

use core::ops::{Add, Div, Mul, Sub};

pub trait Real:
    Copy
    + PartialOrd
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    fn of(x: f64) -> Self;
    fn sqrt(self) -> Self;
    fn abs(self) -> Self;
}

macro_rules! real {
    ($t:ty) => {
        impl Real for $t {
            #[inline(always)]
            fn of(x: f64) -> Self {
                x as $t
            }
            #[inline(always)]
            fn sqrt(self) -> Self {
                self.sqrt()
            }
            #[inline(always)]
            fn abs(self) -> Self {
                self.abs()
            }
        }
    };
}
real!(f32);
real!(f64);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Family {
    Algebraic,
    Lorentz,
}

impl Family {
    pub fn map<T: Real>(self, u: T) -> T {
        match self {
            Family::Algebraic => algebraic(root(u)),
            Family::Lorentz => lorentz(u),
        }
    }

    pub fn adaa<T: Real>(self, a: T, b: T) -> T {
        match self {
            Family::Algebraic => algebraic_adaa(a, b, root(a), root(b)),
            Family::Lorentz => lorentz_adaa(a, b),
        }
    }
}

/// `√(1 + u²)`
#[inline(always)]
pub fn root<T: Real>(u: T) -> T {
    (T::of(1.0) + u * u).sqrt()
}

#[inline(always)]
pub fn algebraic<T: Real>(s: T) -> T {
    T::of(1.0) / (s * s * s)
}

/// Mean of the algebraic bell between `a` and `b`; `sa` and `sb` are their [`root`]s.
#[inline(always)]
pub fn algebraic_adaa<T: Real>(a: T, b: T, sa: T, sb: T) -> T {
    let ss = sa * sb;
    (T::of(1.0) + ss - a * b) / ((sa + sb) * ss)
}

/// Mean between `a` and `b` of an algebraic bell whose width differs on its two sides: positions
/// are in units of the positive side's width, `k` is that width over the negative side's.
#[inline(always)]
pub fn skewed_adaa<T: Real>(a: T, b: T, k: T) -> T {
    let (zero, one) = (T::of(0.0), T::of(1.0));
    let scale = |u: T| if u < zero { k } else { one };
    let (ka, kb) = (scale(a), scale(b));
    let (ua, ub) = (a * ka, b * kb);
    let (sa, sb) = (root(ua), root(ub));
    let same = algebraic_adaa(ua, ub, sa, sb);
    // Across the top the two areas have opposite signs, so nothing cancels.
    let d = a - b;
    let across = (a / sa - b / sb) / if d == zero { one } else { d };
    if a * b < zero { across } else { same }
}

#[inline(always)]
pub fn lorentz<T: Real>(u: T) -> T {
    T::of(1.0) / (T::of(1.0) + u * u)
}

/// `atan(r) / r` as a function of `r²` for `r` in 0..=1, relative error 1e-7.
#[inline(always)]
fn atan_over<T: Real>(r2: T) -> T {
    const C: [f64; 8] = [
        0.999_999_898,
        -0.333_319_597,
        0.199_692_354,
        -0.140_165_85,
        0.099_060_969,
        -0.059_367_100_8,
        0.024_166_189_6,
        -0.004_668_773_32,
    ];
    let mut p = T::of(C[7]);
    let mut i = 7;
    while i > 0 {
        i -= 1;
        p = p * r2 + T::of(C[i]);
    }
    p
}

#[inline(always)]
pub fn lorentz_adaa<T: Real>(a: T, b: T) -> T {
    let (zero, one) = (T::of(0.0), T::of(1.0));
    let (d, c) = ((a - b).abs(), one + a * b);
    let m = c.abs();
    // Slow: the angle is d/c times a smooth function, so d divides out.
    let r = d / if c > zero { c } else { one };
    let slow = atan_over(r * r) / if c > zero { c } else { one };
    // Fast or across the top: d is at least 1 or so here, a division by it is safe.
    let (lo, hi) = if d < m { (d, m) } else { (m, d) };
    let q = lo / if hi > zero { hi } else { one };
    let first = q * atan_over(q * q);
    let pi = T::of(core::f64::consts::PI);
    let half_pi = T::of(core::f64::consts::FRAC_PI_2);
    let first = if d > m { half_pi - first } else { first };
    let angle = if c > zero { first } else { pi - first };
    let fast = angle / if d > zero { d } else { one };
    if c > zero && d <= c { slow } else { fast }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean(p: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
        const N: usize = 20_000;
        (0..N)
            .map(|i| p(a + (b - a) * (i as f64 + 0.5) / N as f64))
            .sum::<f64>()
            / N as f64
    }

    /// Positions and steps from none to several widths, both directions, across the top or not.
    fn segments() -> impl Iterator<Item = (f64, f64)> {
        let at = [-12.0, -3.0, -1.0, -0.4, 0.0, 1e-4, 0.4, 1.0, 3.0, 12.0];
        let steps = [0.0, 1e-9, 1e-6, 1e-4, 1e-2, 0.3, 1.0, 2.0, 8.0, 24.0];
        at.into_iter().flat_map(move |a| {
            steps
                .into_iter()
                .flat_map(move |d| [(a, a + d), (a, a - d)])
        })
    }

    #[test]
    fn adaa_is_the_mean_of_the_map() {
        for (a, b) in segments() {
            for f in [Family::Algebraic, Family::Lorentz] {
                let want = mean(|u| f.map(u), a, b);
                let got = f.adaa(a, b);
                assert!((got - want).abs() < 2e-7, "{f:?} {a} {b}: {got} {want}");
            }
        }
    }

    #[test]
    fn single_precision_is_enough_everywhere() {
        for (a, b) in segments() {
            for f in [Family::Algebraic, Family::Lorentz] {
                // The segment that f32 sees, so that only the formula is judged.
                let (a, b) = (a as f32, b as f32);
                let want = f.adaa(f64::from(a), f64::from(b));
                let got = f64::from(f.adaa(a, b));
                assert!((got - want).abs() < 4e-7, "{f:?} {a} {b}: {got} {want}");
            }
        }
    }

    #[test]
    fn the_textbook_form_is_not() {
        let big = |u: f32| u / (1.0 + u * u).sqrt();
        let (a, b) = (0.7f32, 0.7f32 + 1e-6);
        let error = ((big(a) - big(b)) / (a - b) - Family::Algebraic.map(0.7f32)).abs();
        assert!(error > 1e-3, "{error}");
    }

    #[test]
    fn skewed_bell_is_the_mean_too_and_falls_back_to_the_plain_one() {
        let k = 1.7;
        let p = |u: f64| Family::Algebraic.map(if u < 0.0 { k * u } else { u });
        for (a, b) in segments() {
            let got = skewed_adaa(a, b, k);
            assert!((got - mean(p, a, b)).abs() < 2e-6, "{a} {b} {got}");
            let single = f64::from(skewed_adaa(a as f32, b as f32, k as f32));
            let want = skewed_adaa(
                f64::from(a as f32),
                f64::from(b as f32),
                f64::from(k as f32),
            );
            assert!((single - want).abs() < 6e-7, "{a} {b} {single} {want}");
            let plain = Family::Algebraic.adaa(a, b);
            assert!((skewed_adaa(a, b, 1.0) - plain).abs() < 1e-9, "{a} {b}");
        }
    }
}
