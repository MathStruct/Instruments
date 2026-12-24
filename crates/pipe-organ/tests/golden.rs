//! The f32 pipes against the f64 reference in Julia (O-002, O-003), at both calibrated rates.

use instruments_model_format::{Array, TensorFile};
use instruments_pipe_organ::dsp::{Bus, FlueGroup, LANES, ReedGroup};
use instruments_pipe_organ::model::model;

const GOLDEN: &[u8] =
    include_bytes!("../../../models/pipe-organ/small-organ/2026-12-23/golden.safetensors");
/// The valve's opening time in the reference.
const RAMP_S: f32 = 0.010;
/// Allowed error as a share of the peak: f32 rounding, measured stage by stage in Julia, adds up
/// to 1.4e-3 in the bass strings.
const TOLERANCE: f64 = 2e-3;
/// Allowed pitch error in cents. It shifts the wave in time by `CENTS` · t, and the error that
/// makes is the shift times the wave's slope.
const CENTS: f64 = 0.05;
const FLUE_SAMPLES: usize = 1536;
const REED_SAMPLES: usize = 6144;

struct Case {
    rows: Vec<usize>,
    waves: Array<f64>,
}

fn case(kind: &str, rate: u32, samples: usize) -> Case {
    let file = TensorFile::parse("golden.safetensors", GOLDEN).unwrap();
    // The Int64 rows follow from the ranks: keys 36, 60, 65 and 91 of each (4 per manual rank).
    let ranks = &model().unwrap().manifest.ranks;
    let mut rows = Vec::new();
    for rank in ranks {
        if format!("{:?}", rank.kind).to_lowercase() == kind {
            for key in [36, 60, 65, 91] {
                if key - 36 < rank.pipes {
                    rows.push(rank.first_pipe + key - 36);
                }
            }
        }
    }
    let waves = file
        .take(
            &format!("{kind}.{rate}.wave"),
            &[Some(rows.len()), Some(samples)],
        )
        .unwrap();
    Case { rows, waves }
}

fn compare(name: &str, expected: &[f64], actual: &[f32]) {
    let peak = expected.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let slope = expected
        .windows(2)
        .fold(0.0f64, |m, x| m.max((x[1] - x[0]).abs()));
    assert!(peak > 0.0, "{name}: the reference is silent");
    let shift = (CENTS / 1200.0).exp2() - 1.0;
    for (i, (x, y)) in expected.iter().zip(actual).enumerate() {
        let error = (x - f64::from(*y)).abs();
        assert!(
            error < TOLERANCE * peak + slope * shift * i as f64,
            "{name}, sample {i}: {:.1e} of the peak",
            error / peak
        );
    }
}

#[test]
fn flue_pipes_match_the_reference() {
    for (index, rate) in [44_100u32, 48_000].into_iter().enumerate() {
        let case = case("flue", rate, FLUE_SAMPLES);
        for (n, &row) in case.rows.iter().enumerate() {
            let pipe = &model().unwrap().flue(index)[row];
            let mut group = FlueGroup::default();
            let lane = n % LANES;
            group.clear(lane, 1);
            group.set(lane, pipe, 1.0, [1.0, 0.0, 0.0, 0.0]);
            group.valve(lane, true, RAMP_S * rate as f32);
            let mut bus: Box<Bus<FLUE_SAMPLES>> = Box::new([[[0.0; LANES]; FLUE_SAMPLES]; 4]);
            group.render(&[pipe.pressure as f32; LANES], &mut bus);
            let actual: Vec<f32> = bus[0].iter().map(|x| x[lane]).collect();
            let name = format!("flue pipe {row} at {rate} Hz");
            compare(&name, case.waves.row(&[n]), &actual);
        }
    }
}

#[test]
fn reed_pipes_match_the_reference() {
    for (index, rate) in [44_100u32, 48_000].into_iter().enumerate() {
        let case = case("reed", rate, REED_SAMPLES);
        for (n, &row) in case.rows.iter().enumerate() {
            let pipe = &model().unwrap().reed(index)[row];
            let mut group = ReedGroup::new(2.0 * rate as f32);
            let lane = n % LANES;
            group.set(lane, pipe, [1.0, 0.0, 0.0, 0.0]);
            group.settle(lane);
            group.valve(lane, true, 2.0 * RAMP_S * rate as f32);
            let mut bus: Box<Bus<REED_SAMPLES>> = Box::new([[[0.0; LANES]; REED_SAMPLES]; 4]);
            group.render(&[pipe.pressure as f32; LANES], &mut bus);
            let actual: Vec<f32> = bus[0].iter().map(|x| x[lane]).collect();
            let name = format!("reed pipe {row} at {rate} Hz");
            // Whether the tongue lands on its shallot one sample earlier or later can hang on the
            // last bit, so two right answers part after some dozen beats. Compare the samples
            // over the onset, and the level after it.
            let expected = case.waves.row(&[n]);
            let onset = ((1.4 * pipe.bore) as usize).max(1536);
            compare(&name, &expected[..onset], &actual[..onset]);
            let level = |x: &mut dyn Iterator<Item = f64>| x.map(|x| x * x).sum::<f64>().sqrt();
            let a = level(&mut expected[onset..].iter().copied());
            let b = level(&mut actual[onset..].iter().map(|&x| f64::from(x)));
            assert!((b / a - 1.0).abs() < 0.01, "{name}: level {b} for {a}");
        }
    }
}
