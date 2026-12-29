//! Rendering below the lowest sample rate an engine is made for: the engine runs at a multiple of
//! the host's rate, and each output sample is the mean of that many of its samples.
//!
//! Hosts try such rates (a validator from 1 kHz), nobody listens to them: the mean lets some
//! aliasing through and needs no state, so the size of a block still does not matter.

const BUFFER: usize = 512;

/// The smallest whole factor that brings `rate` to at least `lowest`.
pub fn factor(rate: f64, lowest: f64) -> usize {
    ((lowest / rate).ceil() as usize).max(1)
}

/// Fills `left` and `right` from `render`, which runs `factor` times as fast.
pub fn render(
    factor: usize,
    left: &mut [f32],
    right: &mut [f32],
    mut render: impl FnMut(&mut [f32], &mut [f32]),
) {
    if factor == 1 {
        return render(left, right);
    }
    assert!((1..=BUFFER).contains(&factor), "factor {factor}");
    let size = BUFFER / factor;
    let (mut l, mut r) = ([0.0f32; BUFFER], [0.0f32; BUFFER]);
    for (left, right) in left.chunks_mut(size).zip(right.chunks_mut(size)) {
        let n = left.len() * factor;
        render(&mut l[..n], &mut r[..n]);
        for (out, fast) in [(left, &l), (right, &r)] {
            for (out, fast) in out.iter_mut().zip(fast.chunks_exact(factor)) {
                *out = fast.iter().sum::<f32>() / factor as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factors_reach_the_lowest_rate() {
        assert_eq!(factor(48_000.0, 22_050.0), 1);
        assert_eq!(factor(22_050.0, 22_050.0), 1);
        assert_eq!(factor(8_000.0, 22_050.0), 3);
        assert_eq!(factor(1_000.0, 22_050.0), 23);
    }

    #[test]
    fn each_sample_is_the_mean_whatever_the_block() {
        let play = |factor: usize, slices: &[usize]| {
            let mut t = 0.0;
            let mut out = Vec::new();
            for &n in slices {
                let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
                render(factor, &mut l, &mut r, |l, r| {
                    for (l, r) in l.iter_mut().zip(r) {
                        (*l, *r) = (t, -t);
                        t += 1.0;
                    }
                });
                assert!(l.iter().zip(&r).all(|(l, r)| *l == -r));
                out.extend(l);
            }
            out
        };
        assert_eq!(play(1, &[4]), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(play(3, &[3]), [1.0, 4.0, 7.0]);
        assert_eq!(play(23, &[300]), play(23, &[1, 22, 23, 254]));
    }
}
