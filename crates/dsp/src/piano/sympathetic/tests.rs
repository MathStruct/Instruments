use super::*;
use crate::piano::{contact, resonator::delta_coeff};

/// Direct scalar implementation of the bridge and hammer equations.
fn scalar(bridge: Bridge<'_>) {
    let Bridge {
        bank,
        state,
        runs,
        contacts,
        key_ranges,
        shares,
        scale,
        left,
        right,
    } = bridge;
    let rotate =
        |r: f32, im: f32, cr: f32, ci: f32| (r + (cr * r - ci * im), im + (cr * im + ci * r));
    for t in 0..left.len() {
        let (mut l, mut r, mut b) = (0.0, 0.0, 0.0);
        for i in runs.iter().cloned().flatten() {
            let (re, im) = (state.zr[i], state.zi[i]);
            l += bank.g0r[i] * re + bank.g0n[i] * im;
            r += bank.g1r[i] * re + bank.g1n[i] * im;
            b += state.s_alpha[i] * re;
        }
        left[t] += l;
        right[t] += r;
        b *= scale;
        for i in runs.iter().cloned().flatten() {
            let zr = state.zr[i];
            let re = zr - state.s_alpha[i] * b + state.s_h_alpha2[i] * zr;
            (state.zr[i], state.zi[i]) = rotate(re, state.zi[i], state.sc_r[i], state.sc_i[i]);
        }
        for &key in contacts {
            let q = shares[key][t];
            for i in key_ranges[key].clone() {
                let (vr, vi) = rotate(state.ur[i], state.ui[i], state.sc_r[i], state.sc_i[i]);
                state.zr[i] += q * vr;
                state.zi[i] += q * vi;
                state.ur[i] = vr - q * vr;
                state.ui[i] = vi - q * vi;
            }
        }
    }
}

#[test]
fn dispatched_bridge_matches_the_scalar_oracle_with_contact_and_tails() {
    let mut bank = Bank::zeros(64);
    let mut initial = ModeState::with_sympathetic_prefix(64, 64);
    let h = 1.0 / 48_000.0;
    let runs = [1..24, 27..49, 51..54];
    let key_ranges = [1..24, 27..30, 30..49, 51..54];
    let mut shares = [[0.0; MAX_BLOCK]; 4];
    contact::shares(0, 28.5, &mut shares[0]);
    contact::shares(3, 92.5, &mut shares[2]);
    let mut alpha2_sum = 0.0;
    for i in 0..64 {
        let x = i as f32;
        bank.g0r[i] = (0.5 * x).sin();
        bank.g0n[i] = (0.6 * x).cos();
        bank.g1r[i] = (0.7 * x).sin();
        bank.g1n[i] = (0.8 * x).cos();
        initial.zr[i] = (0.2 * x).cos();
        initial.zi[i] = (0.3 * x).sin();
        initial.ur[i] = (0.4 * x).sin();
        initial.ui[i] = (0.5 * x).cos();
        let (cr, ci) = delta_coeff(4.0 + f64::from(x), 230.0 + 51.0 * f64::from(x), 48_000.0);
        initial.sc_r[i] = cr as f32;
        initial.sc_i[i] = ci as f32;
    }
    for i in runs.iter().cloned().flatten() {
        let alpha = (i as f32 * 0.125).sqrt();
        initial.s_alpha[i] = alpha;
        initial.s_h_alpha2[i] = h * alpha * alpha;
        alpha2_sum += alpha * alpha;
    }

    fn render<'a>(
        bank: &'a Bank,
        state: &'a mut ModeState,
        runs: &'a [Range<usize>],
        key_ranges: &'a [Range<usize>],
        shares: &'a [[f32; MAX_BLOCK]],
        scale: f32,
        outputs: &'a mut [[f32; MAX_BLOCK]; 2],
    ) -> Bridge<'a> {
        let [left, right] = outputs;
        Bridge {
            bank,
            state,
            runs,
            contacts: &[0, 2],
            key_ranges,
            shares,
            scale,
            left,
            right,
        }
    }

    let scale = h / (1.0 + 0.5 * h * alpha2_sum);
    let (mut expected, mut actual) = (initial.clone(), initial.clone());
    let (mut want, mut got) = ([[0.2; MAX_BLOCK]; 2], [[0.2; MAX_BLOCK]; 2]);
    scalar(render(
        &bank,
        &mut expected,
        &runs,
        &key_ranges,
        &shares,
        scale,
        &mut want,
    ));
    pulp::Arch::new().dispatch(render(
        &bank,
        &mut actual,
        &runs,
        &key_ranges,
        &shares,
        scale,
        &mut got,
    ));

    for (a, b) in [
        (&actual.zr[..], &expected.zr[..]),
        (&actual.zi[..], &expected.zi[..]),
        (&actual.ur[..], &expected.ur[..]),
        (&actual.ui[..], &expected.ui[..]),
        (&got[0][..], &want[0][..]),
        (&got[1][..], &want[1][..]),
    ] {
        for (i, (&a, &b)) in a.iter().zip(b).enumerate() {
            assert!((a - b).abs() <= 2e-5, "index {i}: SIMD {a}, scalar {b}");
        }
    }
    for i in [0, 24, 50, 63] {
        assert_eq!(actual.zr[i], initial.zr[i]);
        assert_eq!(actual.ur[i], initial.ur[i]);
    }
}
