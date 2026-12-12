use super::{Convolver, Partitioning};
use assert_no_alloc::assert_no_alloc;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const SMALL: Partitioning = Partitioning {
    head_block: 4,
    max_block: 32,
    per_level: 2,
};

struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.0 >> 32
    }

    fn sample(&mut self) -> f64 {
        self.next() as f64 / (1_u64 << 31) as f64 - 1.0
    }
}

fn kernel(len: usize) -> Vec<[f64; 2]> {
    let mut noise = Noise(17);
    (0..len)
        .map(|_| [noise.sample(), noise.sample() * 0.25])
        .collect()
}

fn signal(len: usize) -> Vec<f32> {
    let mut noise = Noise(23);
    (0..len).map(|_| noise.sample() as f32).collect()
}

struct Reference<'a> {
    kernel: &'a [[f64; 2]],
    nonzero: Vec<(usize, f64)>,
    tolerance: [f64; 2],
}

impl<'a> Reference<'a> {
    fn new(input: &[f32], kernel: &'a [[f64; 2]]) -> Self {
        let peak = input
            .iter()
            .fold(0.0_f64, |peak, &x| peak.max(f64::from(x).abs()));
        let tolerance =
            std::array::from_fn(|c| 1e-12 * peak * kernel.iter().map(|h| h[c].abs()).sum::<f64>());
        Self {
            kernel,
            nonzero: input
                .iter()
                .enumerate()
                .filter(|&(_, x)| *x != 0.0)
                .map(|(i, &x)| (i, f64::from(x)))
                .collect(),
            tolerance,
        }
    }

    fn at(&self, n: usize) -> [f64; 2] {
        let first = n.saturating_add(1).saturating_sub(self.kernel.len());
        self.nonzero[self.nonzero.partition_point(|&(i, _)| i < first)..]
            .iter()
            .take_while(|&&(i, _)| i <= n)
            .fold([0.0; 2], |[l, r], &(i, x)| {
                let [hl, hr] = self.kernel[n - i];
                [l + x * hl, r + x * hr]
            })
    }

    fn check(&self, n: usize, actual: [f64; 2]) {
        for (c, (got, want)) in actual.into_iter().zip(self.at(n)).enumerate() {
            assert!(
                (got - want).abs() <= self.tolerance[c],
                "kernel length {}, sample {n}, channel {c}: {got} vs {want} (tolerance {})",
                self.kernel.len(),
                self.tolerance[c],
            );
        }
    }
}

fn render(
    convolver: &mut Convolver<2>,
    input: &[f32],
    mut block: impl FnMut() -> usize,
    fill: f32,
) -> [Vec<f32>; 2] {
    let (mut left, mut right) = (vec![fill; input.len()], vec![fill; input.len()]);
    let mut start = 0;
    while start < input.len() {
        let end = (start + block()).min(input.len());
        assert_no_alloc(|| {
            convolver.process_add(
                &input[start..end],
                [&mut left[start..end], &mut right[start..end]],
            );
        });
        start = end;
    }
    [left, right]
}

#[test]
fn direct_reference_at_level_boundaries() {
    for config in [SMALL, Partitioning::default()] {
        let mut lengths = vec![0, 1];
        let mut boundary = 2 * config.head_block;
        while boundary <= 2 * config.max_block {
            lengths.extend([boundary - 1, boundary, boundary + 1]);
            boundary *= 2;
        }
        let mut convolver =
            Convolver::prepare(*lengths.last().unwrap(), config.max_block + 9, config).unwrap();
        let burst = signal(19);
        for len in lengths {
            let kernel = kernel(len);
            let mut input = vec![0.0; len + 2 * config.max_block + 29];
            input[..burst.len()].copy_from_slice(&burst);
            input[len + 1] = -0.5;
            let reference = Reference::new(&input, &kernel);
            convolver.reset();
            assert_no_alloc(|| convolver.set_kernel(&kernel).unwrap());
            for (n, &x) in input.iter().enumerate() {
                reference.check(n, convolver.process_sample(x));
            }
        }
    }
}

#[test]
fn long_kernel_impulse_and_selected_dense_windows_match() {
    let config = Partitioning::default();
    let kernel = kernel(120_000);
    let mut convolver = Convolver::prepare(kernel.len(), 9001, config).unwrap();
    convolver.set_kernel(&kernel).unwrap();
    for (n, expected) in kernel.iter().chain(&[[0.0; 2]; 3]).enumerate() {
        let actual = convolver.process_sample(if n == 0 { 1.0 } else { 0.0 });
        for (got, &want) in actual.into_iter().zip(expected) {
            assert!(
                (got - want).abs() <= 1e-12,
                "impulse sample {n}: {got} vs {want}"
            );
        }
    }

    convolver.reset();
    let mut input = signal(kernel.len() + 256);
    // Dense input at both ends and after most of the largest partitions have filled.
    input[2048..114_000].fill(0.0);
    let reference = Reference::new(&input, &kernel);
    let outputs = render(&mut convolver, &input, || 9001, 0.0);
    for n in (0..257).chain(114_000..114_257).chain(119_997..120_256) {
        for (c, want) in reference.at(n).into_iter().enumerate() {
            let got = f64::from(outputs[c][n]);
            let rounded = f64::from(want as f32);
            let rounding_error = f64::abs(want - rounded);
            assert!((got - want).abs() <= reference.tolerance[c] + rounding_error);
        }
    }
}

#[test]
fn host_block_boundaries_are_bit_identical_and_output_is_additive() {
    let config = Partitioning::default();
    let kernel = kernel(16_403);
    let mut input = signal(20_001);
    input[1024..19_000].fill(0.0);
    let mut convolver = Convolver::prepare(kernel.len(), 9001, config).unwrap();
    convolver.set_kernel(&kernel).unwrap();
    let single = render(&mut convolver, &input, || 1, 0.25);
    for block in [7, 9001] {
        assert_no_alloc(|| convolver.reset());
        let fixed = render(&mut convolver, &input, || block, 0.25);
        check_bits(&single, &fixed);
    }
    convolver.reset();
    let mut noise = Noise(41);
    let varying = render(
        &mut convolver,
        &input,
        || (noise.next() % 9001 + 1) as usize,
        0.25,
    );
    check_bits(&single, &varying);
    let reference = Reference::new(&input, &kernel);
    for n in [0, 1, 63, 64, 127, 128, 353, 8192, 17001, 19000, 20000] {
        for (c, want) in reference.at(n).into_iter().enumerate() {
            assert_eq!(single[c][n], (0.25 + want) as f32);
        }
    }
}

fn check_bits(actual: &[Vec<f32>; 2], expected: &[Vec<f32>; 2]) {
    for (a, b) in actual.iter().zip(expected) {
        assert!(a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits()));
    }
}

#[test]
fn replacement_reuses_history_at_every_phase() {
    // An odd partition count forces the first level to extend for alignment
    // and exercises a larger first offset at the other levels.
    let config = Partitioning {
        per_level: 5,
        ..SMALL
    };
    let input = signal(593);
    let long = kernel(311);
    let mut delayed = kernel(311);
    delayed[..246].fill([0.0; 2]);
    for phase in 0..32 {
        let mut convolver = Convolver::prepare(long.len(), 77, config).unwrap();
        // Full history is captured even before the first kernel is installed.
        let first_change = 320 + phase;
        let second_change = 400 + phase;
        let third_change = 467 + phase;
        let mut reference = Reference::new(&input, &[]);
        for (n, &x) in input.iter().enumerate() {
            let next_kernel: &[[f64; 2]] = match n {
                n if n == first_change => &long,
                n if n == second_change => &[],
                n if n == third_change => &delayed,
                _ => {
                    reference.check(n, convolver.process_sample(x));
                    continue;
                }
            };
            assert_no_alloc(|| convolver.set_kernel(next_kernel).unwrap());
            reference = Reference::new(&input, next_kernel);
            reference.check(n, convolver.process_sample(x));
        }
    }
}

#[test]
fn silence_reuses_zero_slots_and_has_an_exact_end() {
    let mut input = signal(1400);
    input[111..700].fill(0.0);
    input[801..1203].fill(0.0);
    let kernel = kernel(247);
    let reference = Reference::new(&input, &kernel);
    let mut convolver = Convolver::prepare(kernel.len(), 77, SMALL).unwrap();
    convolver.set_kernel(&kernel).unwrap();
    let [left, right] = render(&mut convolver, &input, || 23, 0.0);
    for n in (111 + 246..700).chain(801 + 246..1203) {
        assert_eq!([left[n], right[n]], [0.0; 2], "sample {n}");
    }
    convolver.reset();
    for (n, &x) in input.iter().enumerate() {
        reference.check(n, convolver.process_sample(x));
    }
}
