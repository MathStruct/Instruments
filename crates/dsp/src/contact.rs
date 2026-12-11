//! The hammer contact (T-042, format v2 *Excitation*): a note-on adds its amplitude to each
//! mode's *pending* state $u$; during the contact's $L = T_c f_s$ samples the mode takes the
//! share $r_k$ of it after each sample's update, so that a single strike's mode is
//! $a\,p^n\,C(n/L)$ with $C$ the running integral of a Hann pulse. The same functions as the
//! Julia reference's `hann_rise`, `contact_share` and `contact_steps`.

use core::f64::consts::TAU;

/// $C(x) = x - \sin(2\pi x)/(2\pi)$, clamped to 0 below 0 and 1 above 1.
#[inline]
pub fn hann_rise(x: f64) -> f64 {
    if x <= 0.0 {
        0.0
    } else if x >= 1.0 {
        1.0
    } else {
        x - (TAU * x).sin() / TAU
    }
}

/// The share of the pending state a mode takes at contact step `k` (0 = the update after the
/// note-on's own sample) of a contact `len` samples long:
/// $r_k = 1 - C(1 - (k+1)/L) / C(1 - k/L)$; 1 at the last step (`k + 1 ≥ len`), 0 after.
/// `len ≤ 0` is an impulse (1 at step 0).
pub fn share(k: u32, len: f64) -> f64 {
    let k = f64::from(k);
    if len <= 0.0 {
        return if k == 0.0 { 1.0 } else { 0.0 };
    }
    if k >= len {
        0.0
    } else if k + 1.0 >= len {
        1.0
    } else {
        1.0 - hann_rise(1.0 - (k + 1.0) / len) / hann_rise(1.0 - k / len)
    }
}

/// Number of contact steps with a share above 0.
#[inline]
pub fn steps(len: f64) -> u32 {
    if len <= 0.0 {
        1
    } else {
        len.ceil().min(f64::from(u32::MAX)) as u32
    }
}

/// The shares of steps `first..first + out.len()` into `out` (computed in `f64`; one `sin` per
/// sample, the previous step's $C$ carried over).
pub fn shares(first: u32, len: f64, out: &mut [f32]) {
    let n = steps(len);
    let mut prev = None;
    for (j, o) in out.iter_mut().enumerate() {
        let k = first.saturating_add(j as u32);
        *o = if k >= n || len <= 0.0 || f64::from(k) + 1.0 >= len {
            prev = None;
            share(k, len) as f32
        } else {
            let lo = prev.unwrap_or_else(|| hann_rise(1.0 - f64::from(k) / len));
            let hi = hann_rise(1.0 - (f64::from(k) + 1.0) / len);
            prev = Some(hi);
            (1.0 - hi / lo) as f32
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_share_left_follows_the_hann_rise() {
        // what is still pending after step k is C(1 − (k+1)/L): the mode holds C((k+1)/L)
        for len in [1.0, 1.5, 47.3, 48.0, 192.0, 239.99] {
            let mut left = 1.0;
            for k in 0..steps(len) {
                left *= 1.0 - share(k, len);
                let want = hann_rise(1.0 - f64::from(k + 1) / len);
                assert!(
                    (left - want).abs() < 1e-12,
                    "L {len}, k {k}: {left} vs {want}"
                );
            }
            assert_eq!(left, 0.0, "L {len}: nothing pending after the contact");
            assert_eq!(share(steps(len), len), 0.0);
        }
        assert_eq!(steps(48.0), 48);
        assert_eq!(steps(47.3), 48);
        assert_eq!((share(0, 0.0), share(1, 0.0), steps(0.0)), (1.0, 0.0, 1));
    }

    #[test]
    fn block_shares_equal_single_shares() {
        for (first, len) in [(0, 100.0), (37, 100.0), (90, 100.0), (130, 100.0), (0, 0.7)] {
            let mut out = [0.0f32; 64];
            shares(first, len, &mut out);
            for (j, &o) in out.iter().enumerate() {
                assert_eq!(
                    o,
                    share(first + j as u32, len) as f32,
                    "first {first}, j {j}"
                );
            }
        }
    }
}
