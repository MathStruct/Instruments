//! The reference values from Julia (H-004): `training/src/organ/TonewheelOrgan.jl`, written by
//! `training/scripts/h004_tonewheel.jl`.

use instruments_model_format::TensorFile;

/// The numbers of a tensor, row by row, and the length of a row.
pub fn golden(name: &str, axes: usize) -> (Vec<f64>, usize) {
    let bytes = include_bytes!("../tests/golden.safetensors");
    let file = TensorFile::parse("golden.safetensors", bytes).unwrap();
    let array = file.take::<f64>(name, &vec![None; axes]).unwrap();
    (array.data().to_vec(), array.shape()[axes - 1])
}

/// Largest error as a part of the largest value.
pub fn gap(got: &[f64], want: &[f64]) -> f64 {
    assert_eq!(got.len(), want.len());
    let peak = want.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    assert!(peak > 0.0);
    let gap = got.iter().zip(want).map(|(a, b)| (a - b).abs());
    gap.fold(0.0, f64::max) / peak
}
