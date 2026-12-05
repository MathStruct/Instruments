//! A minimal engine for the real-time scenarios: one bank per key state, rendered block by
//! block at 48 kHz, on one thread or split across several.
//!
//! What it models: per-key banks of the sizes the quality levels give, the key loop, the
//! output sum, short hammer pulses (force on for 3 blocks, each key re-struck once a second,
//! staggered), sympathetic banks at a reduced rate. What it leaves out: culling and compaction
//! (the *average* case is modelled by banks cut to the level's sustain fraction), dampers,
//! soundboard, coefficient swaps.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::bank::{Bank, Form, Kernel, MAX_BLOCK, Mode, pulp_f64};
use crate::ftz;

pub const FS: f64 = 48_000.0;
pub const BLOCK: usize = 64;
/// Blocks with hammer force after a strike (4 ms at 48 kHz).
const STRIKE_BLOCKS: usize = 3;
/// A key is struck again every this many blocks (1 s).
const STRIKE_PERIOD: usize = 750;

/// Precision of a key's bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    F32,
    F64,
}

#[derive(Clone, Debug)]
enum Store {
    F32(Bank<f32>),
    F64(Bank<f64>),
}

#[derive(Clone, Debug)]
pub struct KeyBank {
    store: Store,
    /// 1 for struck strings; the rate divisor for sympathetic banks (never struck).
    rate_div: usize,
    /// Block offset of the first strike (staggers the keys).
    phase: usize,
}

impl KeyBank {
    /// `f64` banks always use the pole form (they need no delta form).
    pub fn new(
        modes: &[Mode],
        precision: Precision,
        form: Form,
        rate_div: usize,
        phase: usize,
    ) -> Self {
        let fs = FS / rate_div as f64;
        let store = match precision {
            Precision::F32 => Store::F32(Bank::with_form(modes, fs, form)),
            Precision::F64 => Store::F64(Bank::new(modes, fs)),
        };
        KeyBank {
            store,
            rate_div,
            phase,
        }
    }

    /// Partials including padding.
    pub fn len(&self) -> usize {
        match &self.store {
            Store::F32(b) => b.len(),
            Store::F64(b) => b.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Resonator-samples per output sample: padded partials over the rate divisor.
    pub fn cost(&self) -> f64 {
        self.len() as f64 / self.rate_div as f64
    }
}

/// Key states and per-thread scratch buffers.
#[derive(Clone, Debug)]
pub struct Engine {
    pub keys: Vec<KeyBank>,
    pulse32: [f32; BLOCK * STRIKE_BLOCKS],
    pulse64: [f64; BLOCK * STRIKE_BLOCKS],
}

/// Wall time and a checksum of the output (keeps the work observable).
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub wall: Duration,
    pub checksum: f64,
}

impl Run {
    /// Wall time over audio time: below 1 runs in real time; 0.5 is half a core.
    pub fn real_time_factor(&self, blocks: usize) -> f64 {
        self.wall.as_secs_f64() / (blocks * BLOCK) as f64 * FS
    }
}

impl Engine {
    pub fn new(keys: Vec<KeyBank>) -> Self {
        // a raised-cosine hammer pulse of 3 blocks
        let n = BLOCK * STRIKE_BLOCKS;
        let mut pulse32 = [0.0; BLOCK * STRIKE_BLOCKS];
        let mut pulse64 = [0.0; BLOCK * STRIKE_BLOCKS];
        for k in 0..n {
            let x = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / n as f64).cos();
            pulse32[k] = (0.05 * x) as f32;
            pulse64[k] = 0.05 * x;
        }
        Engine {
            keys,
            pulse32,
            pulse64,
        }
    }

    /// Resonator-samples per output sample (padding included).
    pub fn cost(&self) -> f64 {
        self.keys.iter().map(KeyBank::cost).sum()
    }

    /// Real partials (padding excluded), sympathetic ones weighted by their rate.
    pub fn resonators(&self) -> f64 {
        self.keys
            .iter()
            .map(|k| {
                let m = match &k.store {
                    Store::F32(b) => b.modes,
                    Store::F64(b) => b.modes,
                };
                m as f64 / k.rate_div as f64
            })
            .sum()
    }

    /// Renders block `blk` into `out` (zeroed here).
    pub fn block(&mut self, kernel: Kernel, arch: pulp::Arch, blk: usize, out: &mut [f32; BLOCK]) {
        out.fill(0.0);
        let mut out64 = [0.0f64; BLOCK];
        let mut used64 = false;
        for key in &mut self.keys {
            let len = BLOCK / key.rate_div;
            let since = (blk + STRIKE_PERIOD - key.phase % STRIKE_PERIOD) % STRIKE_PERIOD;
            let strike = key.rate_div == 1 && since < STRIKE_BLOCKS;
            let at = since * BLOCK..(since + 1) * BLOCK;
            match &mut key.store {
                Store::F32(b) => {
                    // sympathetic banks write their decimated block into the head of `out`
                    // (cost-equivalent; the interpolation into the output is not modelled)
                    let force = strike.then(|| &self.pulse32[at]);
                    kernel.run_f32(arch, b, force, &mut out[..len]);
                }
                Store::F64(b) => {
                    used64 = true;
                    match strike {
                        true => pulp_f64::<2, false, true>(
                            arch,
                            b,
                            &self.pulse64[at],
                            &mut out64[..len],
                        ),
                        false => pulp_f64::<2, false, false>(arch, b, &[], &mut out64[..len]),
                    }
                }
            }
        }
        if used64 {
            for (o, x) in out.iter_mut().zip(out64) {
                *o += x as f32;
            }
        }
    }

    /// Renders `blocks` blocks on this thread.
    pub fn render(&mut self, arch: pulp::Arch, kernel: Kernel, blocks: usize) -> Run {
        let old = ftz::enable();
        let mut out = [0.0f32; BLOCK];
        let mut checksum = 0.0f64;
        let t = Instant::now();
        for blk in 0..blocks {
            self.block(kernel, arch, blk, &mut out);
            checksum += out.iter().map(|x| x.abs() as f64).sum::<f64>();
        }
        let wall = t.elapsed();
        ftz::restore(old);
        Run { wall, checksum }
    }

    /// Splits the keys into `n` groups of about equal cost (largest first).
    pub fn split(&self, n: usize) -> Vec<Engine> {
        let mut order: Vec<&KeyBank> = self.keys.iter().collect();
        order.sort_by(|a, b| b.cost().total_cmp(&a.cost()));
        let mut groups: Vec<(f64, Vec<KeyBank>)> = (0..n).map(|_| (0.0, Vec::new())).collect();
        for k in order {
            let g = groups
                .iter_mut()
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            g.0 += k.cost();
            g.1.push(k.clone());
        }
        groups
            .into_iter()
            .map(|(_, keys)| Engine::new(keys))
            .collect()
    }

    /// Renders `blocks` blocks with the keys split over `threads` threads that meet at a
    /// spinning barrier after every block (as a host thread pool would; the bridge sum is
    /// reduced after the barrier). Wall time of the slowest thread.
    pub fn render_threads(
        &self,
        arch: pulp::Arch,
        kernel: Kernel,
        blocks: usize,
        threads: usize,
    ) -> Run {
        let mut parts = self.split(threads);
        let barrier = SpinBarrier::new(threads);
        let t = Instant::now();
        let checksum: f64 = std::thread::scope(|s| {
            let handles: Vec<_> = parts
                .iter_mut()
                .map(|e| {
                    let barrier = &barrier;
                    s.spawn(move || {
                        let old = ftz::enable();
                        let mut out = [0.0f32; BLOCK];
                        let mut sum = 0.0f64;
                        for blk in 0..blocks {
                            e.block(kernel, arch, blk, &mut out);
                            sum += out.iter().map(|x| x.abs() as f64).sum::<f64>();
                            barrier.wait();
                        }
                        ftz::restore(old);
                        sum
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).sum()
        });
        Run {
            wall: t.elapsed(),
            checksum,
        }
    }
}

/// A barrier that spins instead of sleeping (a futex wake-up costs tens of µs, a sizeable
/// part of a 1.3 ms block).
struct SpinBarrier {
    n: usize,
    count: AtomicUsize,
    generation: AtomicUsize,
}

impl SpinBarrier {
    fn new(n: usize) -> Self {
        SpinBarrier {
            n,
            count: AtomicUsize::new(0),
            generation: AtomicUsize::new(0),
        }
    }

    fn wait(&self) {
        let g = self.generation.load(Ordering::Acquire);
        if self.count.fetch_add(1, Ordering::AcqRel) + 1 == self.n {
            self.count.store(0, Ordering::Relaxed);
            self.generation.fetch_add(1, Ordering::Release);
        } else {
            while self.generation.load(Ordering::Acquire) == g {
                std::hint::spin_loop();
            }
        }
    }
}

/// Lowest key rendered in `f64` when a scenario asks for it (the lowest octave, A0..G#1).
pub const F64_BELOW_KEY: u8 = 33;

/// Builds the key states of a scenario: struck keys with their modes (cut to `fraction` of
/// their partials, lowest first) and sympathetic banks; `f32` banks in `form` (the form of
/// the kernel that will render them).
pub fn build(
    form: Form,
    struck: &[(u8, Vec<Mode>)],
    sympathetic: &[(u8, Vec<Mode>)],
    symp_rate_div: usize,
    fraction: f64,
    f64_bass: bool,
) -> Engine {
    let prec = |key: u8| match f64_bass && key < F64_BELOW_KEY {
        true => Precision::F64,
        false => Precision::F32,
    };
    let mut keys = Vec::new();
    for (i, (key, modes)) in struck.iter().enumerate() {
        let mut m = modes.clone();
        // lowest partials survive longest: sort by frequency, keep the fraction
        m.sort_by(|a, b| a.freq.total_cmp(&b.freq));
        m.truncate((m.len() as f64 * fraction).round() as usize);
        let phase = i * STRIKE_PERIOD / struck.len().max(1);
        keys.push(KeyBank::new(&m, prec(*key), form, 1, phase));
    }
    for (key, modes) in sympathetic {
        if !modes.is_empty() {
            keys.push(KeyBank::new(modes, prec(*key), form, symp_rate_div, 0));
        }
    }
    Engine::new(keys)
}

const _: () = assert!(BLOCK <= MAX_BLOCK);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piano::{LEVELS, key_modes, played_keys};

    fn small_in(form: Form) -> Engine {
        let struck: Vec<_> = played_keys(8)
            .into_iter()
            .map(|k| (k, key_modes(k, &(&LEVELS[2]).into())))
            .collect();
        build(
            form,
            &struck,
            &[(30, key_modes(30, &(&LEVELS[3]).into()))],
            4,
            1.0,
            false,
        )
    }

    fn small() -> Engine {
        small_in(Form::Pole)
    }

    #[test]
    fn split_keeps_every_key_and_balances_cost() {
        let e = small();
        let parts = e.split(3);
        assert_eq!(
            parts.iter().map(|p| p.keys.len()).sum::<usize>(),
            e.keys.len()
        );
        let total: f64 = parts.iter().map(Engine::cost).sum();
        assert!((total - e.cost()).abs() < 1e-9);
        let max = parts.iter().map(Engine::cost).fold(0.0, f64::max);
        assert!(max < 0.6 * total, "{max} of {total}");
    }

    #[test]
    fn kernels_render_the_same_engine_alike() {
        let mut want = small();
        let mut out = [0.0; BLOCK];
        let arch = pulp::Arch::new();
        let mut ref_sum = Vec::new();
        for blk in 0..20 {
            want.block(Kernel::Plain8, arch, blk, &mut out);
            ref_sum.push(out);
        }
        for k in [
            Kernel::Wide2,
            Kernel::Pulp2,
            Kernel::Dispatch16,
            Kernel::DeltaPulp2,
            Kernel::DeltaPulp4,
            Kernel::DeltaPulp6,
            Kernel::DeltaPulp8,
        ] {
            let mut e = small_in(k.form());
            for (blk, r) in ref_sum.iter().enumerate() {
                e.block(k, arch, blk, &mut out);
                for (a, b) in out.iter().zip(r) {
                    // the delta form rounds differently: compare it relative to the signal
                    let tol = if k.form() == Form::Delta {
                        2e-3 * b.abs().max(1.0)
                    } else {
                        1e-4
                    };
                    assert!((a - b).abs() < tol, "{k:?} block {blk}: {a} vs {b}");
                }
            }
        }
    }

    #[test]
    fn threads_render_the_same_total() {
        let e = small();
        let arch = pulp::Arch::new();
        let one = e.clone().render(arch, Kernel::Pulp2, 50);
        let four = e.render_threads(arch, Kernel::Pulp2, 50, 4);
        assert!(one.checksum > 0.0);
        // sums of |out| per thread differ from |sum|; check the energy is in the same range
        assert!(four.checksum >= one.checksum * 0.5 && four.checksum.is_finite());
    }

    #[test]
    fn f64_bass_renders() {
        let struck = vec![(21u8, key_modes(21, &(&LEVELS[1]).into()))];
        let mut a = build(Form::Pole, &struck, &[], 1, 1.0, true);
        let mut b = build(Form::Pole, &struck, &[], 1, 1.0, false);
        let arch = pulp::Arch::new();
        let (ra, rb) = (
            a.render(arch, Kernel::Pulp2, 20),
            b.render(arch, Kernel::Pulp2, 20),
        );
        assert!((ra.checksum - rb.checksum).abs() < 1e-3 * rb.checksum);
    }
}
