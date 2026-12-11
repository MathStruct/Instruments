//! String-side work for the zero-delay physical bridge. The caller solves the bridge and
//! hammers between passes. Only dedicated workers participate in those per-sample passes.
use instruments_model_format::piano::KEYS;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use super::super::parallel::{Job, MAX_THREADS, RealTimePool, partition};
use super::super::resonator::PAD;
use super::engine::phantom_slope;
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
            .map(|k| {
                let z = || vec![0.; k.modes.len().div_ceil(PAD) * PAD];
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
