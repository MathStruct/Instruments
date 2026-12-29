//! Prints ns per key and sample of every kernel at 48 kHz, 64-sample blocks (E-006).

use pickup_map::bank::{BLOCK, Group, Kind, LANES, process};
use std::hint::black_box;
use std::time::Instant;

const KINDS: [Kind; 7] = [
    Kind::Algebraic,
    Kind::AlgebraicAdaa,
    Kind::SkewedAdaa,
    Kind::Lorentz,
    Kind::LorentzAdaa,
    Kind::Bars,
    Kind::Voice,
];

fn main() {
    let arch = pulp::Arch::new();
    println!("{arch:?}, {BLOCK}-sample blocks, 48 kHz; median of 200 blocks of runs (slowest)\n");
    println!("| Kernel | 10 keys | 30 keys | 73 keys | 73 keys, share of a core |");
    println!("| --- | --- | --- | --- | --- |");
    for kind in KINDS {
        print!("| {kind:?} |");
        let mut last = 0.0;
        for keys in [10usize, 30, 73] {
            let n = keys.div_ceil(LANES);
            let struck: Vec<Group> = (0..n).map(|g| Group::struck(g * LANES, 48_000.0)).collect();
            let x: Vec<[f32; LANES]> = (0..n * BLOCK)
                .map(|i| core::array::from_fn(|l| (0.05 * ((i % BLOCK) * (l + 1)) as f32).sin()))
                .collect();
            let mut out = [0.0f32; BLOCK];
            let inner = 40;
            let mut times: Vec<f64> = (0..200)
                .map(|_| {
                    // Struck anew, so that no decayed mode is timed as a subnormal number.
                    let mut groups = struck.clone();
                    let t = Instant::now();
                    for _ in 0..inner {
                        out.fill(0.0);
                        process(arch, kind, &mut groups, black_box(&x), &mut out);
                        black_box(&out);
                    }
                    t.elapsed().as_nanos() as f64 / (inner * BLOCK * keys) as f64
                })
                .collect();
            times.sort_by(f64::total_cmp);
            last = times[100] * keys as f64 * 48_000.0 / 1e9 * 100.0;
            print!(" {:.2} ({:.2}) |", times[100], times[199]);
        }
        println!(" {last:.2} % |");
    }
}
