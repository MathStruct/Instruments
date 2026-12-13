//! String-side work for the zero-delay physical bridge. The caller solves the bridge and
//! hammers between passes. Only dedicated workers participate in those per-sample passes.
use crate::model_file::KEYS;
use std::ops::Range;
use std::sync::{Arc, Mutex, TryLockError};

use super::super::parallel::{Job, MAX_THREADS, RealTimePool, partition};
use super::super::resonator::MAX_BLOCK;
use super::engine::phantom_slope;
use super::kernel::RunDecay;
use super::{PhysicalCoeffSet, PhysicalModelData, kernel};

#[derive(Debug, Default)]
pub(super) struct Strings {
    pub u: Vec<f32>,
    pub p: Vec<f32>,
    pub delta: Vec<f32>,
    g: Vec<f32>,
    gdisp: Vec<f32>,
    c_g: Vec<f32>,
    a: Vec<f32>,
    b: Vec<f32>,
    c_gamma: Vec<f32>,
    span: Range<usize>,
    contact: Option<f32>,
    pub probe: (f64, f64),
    /// Whether the caller steps this key's phantoms, from [`Self::slope`].
    phantom: bool,
    /// The phantoms' drive after the last advance. Computed here, where `u` is cached.
    pub slope: (f64, f64),
}

#[derive(Debug)]
#[repr(align(64))]
struct Batch {
    list: Vec<(usize, Strings)>,
    coeff: Option<Arc<PhysicalCoeffSet>>,
    bridge: Option<f32>,
    next: bool,
    ffree: f64,
}

#[derive(Debug)]
struct Task {
    batch: Mutex<Batch>,
    arch: pulp::Arch,
}
impl Job for Task {
    fn run(&self) {
        self.arch.dispatch(Pass(self));
    }
}
struct Pass<'a>(&'a Task);
impl pulp::WithSimd for Pass<'_> {
    type Output = ();
    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, simd: S) {
        let task = self.0;
        let mut b = task.batch.try_lock().unwrap();
        let Batch {
            list,
            coeff,
            bridge,
            next,
            ffree,
        } = &mut *b;
        let coeff = coeff.as_ref().unwrap();
        let mut acc = simd.splat_f32s(0.);
        for (k, key) in list {
            let Strings {
                u,
                p,
                delta,
                g,
                gdisp,
                c_g,
                a,
                b: decay,
                c_gamma,
                span,
                contact,
                probe,
                phantom,
                slope,
            } = key;
            let n = span.len();
            let u_full = u;
            let (u, p, delta) = (&mut u_full[..n], &mut p[..n], &mut delta[..n]);
            if let Some(v) = *bridge {
                let theta = &coeff.two_theta[span.clone()];
                if let Some(f) = *contact {
                    kernel::advance_strings_contact_simd(
                        simd,
                        theta,
                        &c_gamma[..n],
                        &c_g[..n],
                        delta,
                        u,
                        p,
                        f,
                        v,
                    );
                } else {
                    kernel::advance_strings_free_simd(simd, theta, &c_gamma[..n], delta, u, p, v);
                }
                if *phantom {
                    *slope = phantom_slope(&coeff.phantom, *k, u_full, span.start);
                }
            }
            let u = &u_full[..n];
            if *next {
                kernel::free_force_simd(
                    simd,
                    &a[..n],
                    &decay[..n],
                    &coeff.gamma[span.clone()],
                    u,
                    p,
                    delta,
                    &mut acc,
                );
                if contact.is_some() {
                    *probe = kernel::contact_probe_simd(simd, &g[..n], &gdisp[..n], u, p, delta);
                }
            }
        }
        *ffree = f64::from(simd.reduce_sum_f32s(acc));
    }
}

#[derive(Debug)]
pub(super) struct StringTasks {
    keys: Vec<Strings>,
    positions: [usize; KEYS],
    tasks: Vec<Arc<Task>>,
    bins: [usize; KEYS],
    count: usize,
}
impl StringTasks {
    pub fn new(model: &PhysicalModelData) -> Self {
        let keys = model
            .keys
            .iter()
            .enumerate()
            .map(|(idx, _)| {
                let z = || vec![0.; model.key_capacity(idx)];
                Strings {
                    u: z(),
                    p: z(),
                    delta: z(),
                    g: z(),
                    gdisp: z(),
                    c_g: z(),
                    a: z(),
                    b: z(),
                    c_gamma: z(),
                    span: 0..0,
                    contact: None,
                    probe: (0., 0.),
                    phantom: false,
                    slope: (0., 0.),
                }
            })
            .collect();
        Self {
            tasks: (0..MAX_THREADS)
                .map(|_| {
                    Arc::new(Task {
                        arch: pulp::Arch::new(),
                        batch: Mutex::new(Batch {
                            list: Vec::with_capacity(KEYS),
                            coeff: None,
                            bridge: None,
                            next: true,
                            ffree: 0.,
                        }),
                    })
                })
                .collect(),
            keys,
            positions: [0; KEYS],
            bins: [0; KEYS],
            count: 0,
        }
    }

    pub fn plan(
        &mut self,
        weights: &[usize; KEYS],
        min_work: usize,
        pool: &RealTimePool,
        coeff: &Arc<PhysicalCoeffSet>,
    ) -> bool {
        if weights.iter().sum::<usize>() < min_work {
            return false;
        }
        self.count = partition(
            weights,
            (min_work / pool.threads()).max(1),
            pool.threads(),
            &mut self.bins,
        );
        if self.count < 2 {
            return false;
        }
        for task in &self.tasks[..self.count] {
            let mut b = task.batch.try_lock().unwrap();
            b.list.clear();
            b.coeff = Some(coeff.clone());
        }
        pool.bind(&self.tasks[..self.count]);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stage(
        &mut self,
        k: usize,
        span: Range<usize>,
        u: &[f32],
        p: &[f32],
        a: &[f32],
        b: &[f32],
        c_gamma: &[f32],
        g: &[f32],
        gdisp: &[f32],
        c_g: &[f32],
        contact: bool,
        phantom: bool,
        full: usize,
    ) {
        let n = span.len();
        let mut batch = self.tasks[self.bins[k]].batch.try_lock().unwrap();
        self.positions[k] = batch.list.len();
        batch.list.push((k, std::mem::take(&mut self.keys[k])));
        let key = &mut batch.list.last_mut().unwrap().1;
        // The phantom slope can still read a culled tail. Include it in the local view.
        key.u[..full].copy_from_slice(&u[span.start..span.start + full]);
        key.p[..n].copy_from_slice(&p[span.clone()]);
        key.a[..n].copy_from_slice(&a[span.clone()]);
        key.b[..n].copy_from_slice(&b[span.clone()]);
        key.c_gamma[..n].copy_from_slice(&c_gamma[span.clone()]);
        if contact {
            key.g[..n].copy_from_slice(&g[span.clone()]);
            key.gdisp[..n].copy_from_slice(&gdisp[span.clone()]);
            key.c_g[..n].copy_from_slice(&c_g[span.clone()]);
        }
        key.span = span;
        key.contact = contact.then_some(0.);
        key.phantom = phantom;
    }

    #[inline(always)]
    pub fn with_key<R>(&self, k: usize, read: impl FnOnce(&Strings) -> R) -> R {
        let b = self.tasks[self.bins[k]].batch.try_lock().unwrap();
        read(&b.list[self.positions[k]].1)
    }
    pub fn set_force(&self, k: usize, f: Option<f32>) {
        self.tasks[self.bins[k]].batch.try_lock().unwrap().list[self.positions[k]]
            .1
            .contact = f;
    }

    pub fn pass(&self, pool: &RealTimePool, bridge: Option<f32>, next: bool) -> f64 {
        for t in &self.tasks[..self.count] {
            let mut b = t.batch.try_lock().unwrap();
            b.bridge = bridge;
            b.next = next;
        }
        pool.run_bound(&self.tasks[..self.count]);
        self.tasks[..self.count]
            .iter()
            .map(|t| t.batch.try_lock().unwrap().ffree)
            .sum()
    }

    pub fn finish(&mut self, pool: &RealTimePool) {
        pool.unbind(self.count);
        for t in &self.tasks[..self.count] {
            let mut batch = t.batch.try_lock().unwrap();
            batch.coeff = None;
            for (k, key) in batch.list.drain(..) {
                self.keys[k] = key;
            }
        }
    }
}

/// One key's block-outer range, staged for a worker (T-092): the state it advances and, when
/// the key's damping is blended, the blended `a`/`b` (the free and damped ones come from the
/// shared coefficient set).
#[derive(Debug, Default)]
struct Piece {
    k: usize,
    start: usize,
    len: usize,
    decay: RunDecay,
    u: Vec<f32>,
    p: Vec<f32>,
    a: Vec<f32>,
    b: Vec<f32>,
}

#[derive(Debug)]
#[repr(align(64))]
struct UncoupledBatch {
    list: Vec<Piece>,
    coeff: Option<Arc<PhysicalCoeffSet>>,
    /// The samples of the chunk and this batch's transverse force over them.
    n: usize,
    f: [f32; MAX_BLOCK],
}

#[derive(Debug)]
struct UncoupledTask {
    batch: Mutex<UncoupledBatch>,
    arch: pulp::Arch,
}
impl Job for UncoupledTask {
    fn run(&self) {
        self.arch.dispatch(UncoupledPass(self));
    }
}
struct UncoupledPass<'a>(&'a UncoupledTask);
impl pulp::WithSimd for UncoupledPass<'_> {
    type Output = ();
    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, simd: S) {
        let mut batch = self.0.batch.try_lock().unwrap();
        let UncoupledBatch { list, coeff, n, f } = &mut *batch;
        let coeff = coeff.as_ref().unwrap();
        let f = &mut f[..*n];
        f.fill(0.0);
        for piece in list {
            let Piece {
                start,
                len,
                decay,
                u,
                p,
                a,
                b,
                ..
            } = piece;
            let (s, e) = (*start, *start + *len);
            let (a, b) = match decay {
                RunDecay::Free => (&coeff.a_free[s..e], &coeff.b_free[s..e]),
                RunDecay::Damped => (&coeff.a_damped[s..e], &coeff.b_damped[s..e]),
                RunDecay::Blended => (&a[..*len], &b[..*len]),
            };
            kernel::uncoupled_block_simd(
                simd,
                a,
                b,
                &coeff.two_theta[s..e],
                &coeff.gamma[s..e],
                &mut u[..*len],
                &mut p[..*len],
                f,
            );
        }
    }
}

/// The uncoupled strings' independent block ranges on the pool's workers: one pass and one
/// join per chunk, no per-sample barrier (T-092). Empty unless the model is uncoupled.
#[derive(Debug)]
pub(super) struct UncoupledTasks {
    pieces: Vec<Piece>,
    positions: [usize; KEYS],
    bins: [usize; KEYS],
    tasks: Vec<Arc<UncoupledTask>>,
    count: usize,
}

impl UncoupledTasks {
    pub fn new(model: &PhysicalModelData) -> Self {
        let uncoupled = model.strings == crate::model_file::PhysicalStrings::Uncoupled;
        let pieces = (0..KEYS)
            .map(|k| {
                let z = || {
                    if uncoupled {
                        vec![0.; model.key_capacity(k)]
                    } else {
                        Vec::new()
                    }
                };
                Piece {
                    u: z(),
                    p: z(),
                    a: z(),
                    b: z(),
                    ..Piece::default()
                }
            })
            .collect();
        let tasks = if uncoupled {
            (0..MAX_THREADS)
                .map(|_| {
                    Arc::new(UncoupledTask {
                        arch: pulp::Arch::new(),
                        batch: Mutex::new(UncoupledBatch {
                            list: Vec::with_capacity(KEYS),
                            coeff: None,
                            n: 0,
                            f: [0.0; MAX_BLOCK],
                        }),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            pieces,
            positions: [0; KEYS],
            bins: [0; KEYS],
            tasks,
            count: 0,
        }
    }

    /// Splits `weights` (the block range's modes per key) over the pool; `false` if the work
    /// is too small to share.
    pub fn plan(
        &mut self,
        weights: &[usize; KEYS],
        min_work: usize,
        pool: &RealTimePool,
        coeff: &Arc<PhysicalCoeffSet>,
    ) -> bool {
        if self.tasks.is_empty() || weights.iter().sum::<usize>() < min_work {
            return false;
        }
        self.count = partition(
            weights,
            (min_work / pool.threads()).max(1),
            pool.threads(),
            &mut self.bins,
        );
        if self.count < 2 {
            return false;
        }
        for task in &self.tasks[..self.count] {
            let mut b = task.batch.try_lock().unwrap();
            b.list.clear();
            b.coeff = Some(coeff.clone());
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stage(
        &mut self,
        k: usize,
        start: usize,
        len: usize,
        decay: RunDecay,
        u: &[f32],
        p: &[f32],
        a_blend: &[f32],
        b_blend: &[f32],
    ) {
        let mut batch = self.tasks[self.bins[k]].batch.try_lock().unwrap();
        self.positions[k] = batch.list.len();
        batch.list.push(std::mem::take(&mut self.pieces[k]));
        let piece = batch.list.last_mut().unwrap();
        let r = start..start + len;
        piece.k = k;
        piece.start = start;
        piece.len = len;
        piece.decay = decay;
        piece.u[..len].copy_from_slice(&u[r.clone()]);
        piece.p[..len].copy_from_slice(&p[r.clone()]);
        if decay == RunDecay::Blended {
            piece.a[..len].copy_from_slice(&a_blend[r.clone()]);
            piece.b[..len].copy_from_slice(&b_blend[r]);
        }
    }

    /// Runs the staged ranges on the pool, `own` on the calling thread meanwhile, with one
    /// join, for a chunk of `n` samples.
    pub fn run<R>(&self, pool: &RealTimePool, n: usize, own: impl FnOnce() -> R) -> R {
        for task in &self.tasks[..self.count] {
            task.batch.try_lock().unwrap().n = n;
        }
        pool.bind(&self.tasks[..self.count]);
        pool.run_bound_with(&self.tasks[..self.count], own)
    }

    /// Adds every worker's transverse force to `f`.
    pub fn add_forces(&self, f: &mut [f32]) {
        for task in &self.tasks[..self.count] {
            let b = task.batch.try_lock().unwrap();
            for (o, v) in f.iter_mut().zip(&b.f[..b.n]) {
                *o += v;
            }
        }
    }

    /// Reads back key `k`'s advanced state.
    pub fn read_back(&self, k: usize, u: &mut [f32], p: &mut [f32]) {
        let b = self.tasks[self.bins[k]].batch.try_lock().unwrap();
        let piece = &b.list[self.positions[k]];
        let r = piece.start..piece.start + piece.len;
        u[r.clone()].copy_from_slice(&piece.u[..piece.len]);
        p[r].copy_from_slice(&piece.p[..piece.len]);
    }

    pub fn finish(&mut self, pool: &RealTimePool) {
        pool.unbind(self.count);
        for task in &self.tasks[..self.count] {
            let mut batch = match task.batch.try_lock() {
                Ok(guard) => guard,
                Err(TryLockError::Poisoned(err)) => {
                    task.batch.clear_poison();
                    err.into_inner()
                }
                Err(TryLockError::WouldBlock) => continue,
            };
            batch.coeff = None;
            for piece in batch.list.drain(..) {
                let k = piece.k;
                self.pieces[k] = piece;
            }
        }
        self.count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::Settings;
    use std::path::Path;

    #[test]
    fn uncoupled_tasks_finish_recovers_from_poisoned_batch_without_aborting() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5-physical/2026-12-10");
        let mut model =
            PhysicalModelData::new(&crate::model_file::PianoModelV8::load(&dir).unwrap()).unwrap();
        model.strings = crate::model_file::PhysicalStrings::Uncoupled;
        model.soundboard.n_coupled = 0;
        let coeff = Arc::new(PhysicalCoeffSet::build(
            &model,
            48_000.0,
            &Settings::default(),
            None,
            None,
            None,
        ));
        let pool = RealTimePool::new(2).unwrap();
        let mut tasks = UncoupledTasks::new(&model);

        let mut weights = [0usize; KEYS];
        weights[0] = 64;
        weights[1] = 64;
        assert!(tasks.plan(&weights, 1, &pool, &coeff));
        let u = [0.0f32; 4];
        let p = [0.0f32; 4];
        tasks.stage(0, 0, 2, RunDecay::Free, &u, &p, &[], &[]);
        tasks.stage(1, 2, 2, RunDecay::Free, &u, &p, &[], &[]);

        // Simulate a worker panicking while holding task 0's batch mutex.
        let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = tasks.tasks[0].batch.lock().unwrap();
            panic!("simulated worker panic");
        }));
        assert!(poisoned.is_err());
        assert!(tasks.tasks[0].batch.is_poisoned());

        // finish() must recover cleanly during unwind instead of double-panicking.
        tasks.finish(&pool);
        assert!(!tasks.tasks[0].batch.is_poisoned());
        assert!(tasks.tasks[0].batch.try_lock().unwrap().coeff.is_none());
        assert_eq!(tasks.count, 0);
    }
}
