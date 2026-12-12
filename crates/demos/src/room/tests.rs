use super::*;
use instruments_dsp::room::{LateResponse, OctaveReflections};

#[test]
fn fft_matches_direct_linear_convolution() {
    let mut state = 42u64;
    let mut random = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
    };
    for (input_len, kernel_len) in [(1, 1), (7, 29), (63, 23), (179, 13)] {
        let input: Vec<_> = (0..input_len).map(|_| random()).collect();
        let kernel: Vec<_> = (0..kernel_len).map(|_| [random(), random()]).collect();
        let actual = Convolver::new(&kernel).unwrap().convolve(&input).unwrap();
        for channel in 0..2 {
            let mut expected = vec![0.0; input_len + kernel_len - 1];
            for (i, &x) in input.iter().enumerate() {
                for (j, tap) in kernel.iter().enumerate() {
                    expected[i + j] += x * tap[channel];
                }
            }
            assert_eq!(actual[channel].len(), expected.len());
            let norm = |samples: &[f64]| samples.iter().map(|x| x * x).sum::<f64>().sqrt();
            let error: Vec<_> = actual[channel]
                .iter()
                .zip(&expected)
                .map(|(a, b)| a - b)
                .collect();
            assert!(norm(&error) / norm(&expected) < 1e-9);
        }
    }
}

#[test]
fn zero_wet_gain_delays_each_dry_channel_exactly() {
    let room = DemoRoom::selected().unwrap();
    let left = [0.25, -0.0, 1.0];
    let right = [-1.0, 0.125, -0.25];
    let actual = room.mix(&left, &right, 0.0).unwrap();
    for (channel, dry) in actual.iter().zip([left, right]) {
        assert_eq!(&channel[..24], &[0.0; 24]);
        for (&actual, expected) in channel[24..27].iter().zip(dry) {
            assert_eq!(actual.to_bits(), f64::from(expected).to_bits());
        }
        assert!(channel[27..].iter().all(|&x| x == 0.0));
    }
}

#[test]
fn selected_kernel_preserves_reflections_and_late_energy() {
    let setup = RoomSetup::parse(SELECTED_SETUP).unwrap();
    let r0 = setup.scene.r0.unwrap();
    let late = LateResponse::compute_at_distance(&setup.late, setup.rate, r0).unwrap();
    let reference = OctaveReflections::compute(
        &setup.scene,
        setup.octave_images.as_ref().unwrap(),
        setup.rate,
    )
    .unwrap();
    let wet = setup.late.u_w.exp().ln_1p();
    let combined = setup.octave_wet_kernel(setup.rate).unwrap();
    let mut energy = 0.0;
    for (i, frame) in combined.iter().enumerate() {
        let reflection = reference.samples().get(i).copied().unwrap_or_default();
        let tail = late.samples().get(i).copied().unwrap_or_default();
        for channel in 0..2 {
            assert_eq!(frame[channel], reflection[channel] + tail[channel]);
            energy += (frame[channel] - reflection[channel]).powi(2) / 2.0;
        }
    }
    assert!(energy > 0.0);
    assert!((energy - (wet * r0).powi(2)).abs() < 1e-9);
}
