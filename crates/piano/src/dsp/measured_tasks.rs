//! Independent measured-mode work units. Key-local state is staged into reusable spans;
//! the bridge takes ownership of the bank vectors for the duration of a batch.
use crate::model_file::KEYS;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use super::coeffs::CoeffSet;
use super::parallel::{Executor, Job, MAX_THREADS, chunk_min_work, partition_with_caller_load};
use super::resonator::{self, Decay, MAX_BLOCK, ModeState, PAD, Span};
use super::sympathetic::Bridge;

const BRIDGE: usize = 2 * KEYS;
const UNITS: usize = BRIDGE + 1;

#[derive(Debug)]
struct KeySpan {
    state: ModeState,
    span: Span,
    attack: bool,
    shares: [f32; MAX_BLOCK],
}

#[derive(Debug)]
struct Prefix {
    state: ModeState,
    runs: Vec<Range<usize>>,
    contacts: Vec<usize>,
    shares: Vec<[f32; MAX_BLOCK]>,
    scale: f32,
}

#[derive(Debug)]
struct Units {
    keys: Vec<Mutex<KeySpan>>,
    bridge: Mutex<Prefix>,
}

#[derive(Debug)]
#[repr(align(64))]
struct Batch {
    list: Vec<usize>,
    coeff: Option<Arc<CoeffSet>>,
    n: usize,
    left: [f32; MAX_BLOCK],
    right: [f32; MAX_BLOCK],
}

#[derive(Debug)]
struct Task {
    units: Arc<Units>,
    arch: pulp::Arch,
    batch: Mutex<Batch>,
}
impl Job for Task {
    fn run(&self) {
        let mut batch = self.batch.try_lock().unwrap();
        let Batch {
            list,
            coeff,
            n,
            left,
            right,
        } = &mut *batch;
        let coeff = coeff.as_ref().unwrap();
        let (left, right) = (&mut left[..*n], &mut right[..*n]);
        left.fill(0.);
        right.fill(0.);
        for &unit in list.iter() {
            if unit == BRIDGE {
                let mut bridge = self.units.bridge.try_lock().unwrap();
                let Prefix {
                    state,
                    runs,
                    contacts,
                    shares,
                    scale,
                } = &mut *bridge;
                self.arch.dispatch(Bridge {
                    bank: &coeff.bank,
                    state,
                    runs,
                    contacts,
                    shares,
                    scale: *scale,
                    key_ranges: &coeff.symp_ranges,
                    left,
                    right,
                });
            } else {
                let mut key = self.units.keys[unit].try_lock().unwrap();
                let KeySpan {
                    state,
                    span,
                    attack,
                    shares,
                } = &mut *key;
                if *attack {
                    resonator::process_attack(
                        self.arch,
                        &coeff.bank,
                        state,
                        *span,
                        &shares[..*n],
                        left,
                        right,
                    );
                } else {
                    resonator::process(
                        self.arch,
                        &coeff.bank,
                        state,
                        std::slice::from_ref(span),
                        left,
                        right,
                    );
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Unit {
    pub span: Span,
    pub attack: bool,
}

#[derive(Debug)]
pub(super) struct MeasuredTasks {
    resident: [Option<Span>; KEYS],
    any_resident: bool,
    tasks: Vec<Arc<Task>>,
    units: Arc<Units>,
}
impl MeasuredTasks {
    pub fn new(sizes: impl Iterator<Item = usize>) -> Self {
        let units = Arc::new(Units {
            keys: sizes
                .flat_map(|size| [size; 2])
                .map(|size| {
                    Mutex::new(KeySpan {
                        state: ModeState::zeros(size.div_ceil(PAD) * PAD),
                        span: Span::default(),
                        attack: false,
                        shares: [0.; MAX_BLOCK],
                    })
                })
                .collect(),
            bridge: Mutex::new(Prefix {
                state: ModeState::default(),
                runs: Vec::with_capacity(KEYS),
                contacts: Vec::with_capacity(KEYS),
                shares: vec![[0.; MAX_BLOCK]; KEYS],
                scale: 0.,
            }),
        });
        Self {
            resident: [None; KEYS],
            any_resident: false,
            tasks: (0..MAX_THREADS)
                .map(|_| {
                    Arc::new(Task {
                        units: units.clone(),
                        arch: pulp::Arch::new(),
                        batch: Mutex::new(Batch {
                            list: Vec::with_capacity(UNITS),
                            coeff: None,
                            n: 0,
                            left: [0.; MAX_BLOCK],
                            right: [0.; MAX_BLOCK],
                        }),
                    })
                })
                .collect(),
            units,
        }
    }

    /// The event and direct kernels use flat bank indices. Materialize local rest spans
    /// only at an ownership transition. During continuous parallel playback the workers
    /// retain the ringing state and the activity check reads it in place.
    pub fn copy_rest_to(&self, flat: &mut ModeState) {
        if !self.any_resident {
            return;
        }
        for (k, span) in self.resident.iter().enumerate() {
            if let Some(span) = span {
                let key = self.units.keys[2 * k + 1].try_lock().unwrap();
                let r = span.range();
                let n = r.len();
                flat.zr[r.clone()].copy_from_slice(&key.state.zr[..n]);
                flat.zi[r.clone()].copy_from_slice(&key.state.zi[..n]);
                flat.ur[r.clone()].copy_from_slice(&key.state.ur[..n]);
                flat.ui[r].copy_from_slice(&key.state.ui[..n]);
            }
        }
    }

    pub fn collect_rest(&mut self, flat: &mut ModeState) {
        if self.any_resident {
            self.copy_rest_to(flat);
            self.resident.fill(None);
            self.any_resident = false;
        }
    }

    /// Access either representation with a span relative to its own state arrays.
    pub fn with_rest<R>(
        &self,
        k: usize,
        flat: &mut ModeState,
        span: Span,
        f: impl FnOnce(&mut ModeState, Span) -> R,
    ) -> R {
        if self.resident[k].is_some() {
            let mut key = self.units.keys[2 * k + 1].try_lock().unwrap();
            f(&mut key.state, Span { start: 0, ..span })
        } else {
            f(flat, span)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render<F: FnOnce()>(
        &mut self,
        executor: &mut Executor,
        min_work: usize,
        set: &Arc<CoeffSet>,
        state: &mut ModeState,
        spans: &[Unit; 2 * KEYS],
        runs: &[Range<usize>],
        contacts: &[usize],
        shares: &[[f32; MAX_BLOCK]],
        scale: f32,
        left: &mut [f32],
        right: &mut [f32],
        caller_load: usize,
        own: &mut Option<F>,
    ) -> bool {
        let weights = std::array::from_fn(|i| {
            if i == BRIDGE {
                2 * runs.iter().map(Range::len).sum::<usize>()
            } else {
                spans[i].span.len * (1 + usize::from(spans[i].attack))
            }
        });
        let effective_caller_load = if own.is_some() && matches!(executor, Executor::Dedicated(_)) {
            caller_load
        } else {
            0
        };
        let mut bins = [0; UNITS];
        let count = partition_with_caller_load(
            &weights,
            effective_caller_load,
            chunk_min_work(min_work, left.len()),
            executor.capacity(),
            &mut bins,
        );
        if count <= 1 {
            return false;
        }
        for task in &self.tasks[..count] {
            let b = &mut *task.batch.try_lock().unwrap();
            b.list.clear();
            b.n = left.len();
            b.coeff = Some(set.clone());
        }
        for (i, u) in spans.iter().enumerate().filter(|(_, u)| u.span.len > 0) {
            self.tasks[bins[i]].batch.try_lock().unwrap().list.push(i);
            let mut k = self.units.keys[i].try_lock().unwrap();
            k.span = Span { start: 0, ..u.span };
            k.attack = u.attack;
            k.state.bank_offset = u.span.start;
            let r = u.span.range();
            let n = r.len();
            let rest = i % 2 == 1;
            if !rest || self.resident[i / 2].is_none() {
                let span = if rest { set.rest_spans[i / 2] } else { u.span };
                let full = span.range();
                let len = full.len();
                k.state.zr[..len].copy_from_slice(&state.zr[full.clone()]);
                k.state.zi[..len].copy_from_slice(&state.zi[full.clone()]);
                k.state.ur[..len].copy_from_slice(&state.ur[full.clone()]);
                k.state.ui[..len].copy_from_slice(&state.ui[full]);
                if rest {
                    self.resident[i / 2] = Some(span);
                    self.any_resident = true;
                }
            }
            if u.span.decay == Decay::Blended {
                k.state.br[..n].copy_from_slice(&state.br[r.clone()]);
                k.state.bi[..n].copy_from_slice(&state.bi[r.clone()]);
            }
            if u.attack {
                k.shares = shares[i / 2];
            }
        }
        if !runs.is_empty() {
            self.tasks[bins[BRIDGE]]
                .batch
                .try_lock()
                .unwrap()
                .list
                .push(BRIDGE);
            let mut b = self.units.bridge.try_lock().unwrap();
            std::mem::swap(state, &mut b.state);
            b.runs.clear();
            b.runs.extend_from_slice(runs);
            b.contacts.clear();
            b.contacts.extend_from_slice(contacts);
            for &k in contacts {
                b.shares[k] = shares[k];
            }
            b.scale = scale;
        }
        executor.execute_with(&self.tasks[..count], || {
            if let Some(f) = own.take() {
                f();
            }
        });
        if !runs.is_empty() {
            std::mem::swap(state, &mut self.units.bridge.try_lock().unwrap().state);
        }
        for (i, u) in spans
            .iter()
            .enumerate()
            .filter(|(i, u)| i % 2 == 0 && u.span.len > 0)
        {
            let k = self.units.keys[i].try_lock().unwrap();
            let r = u.span.range();
            let n = r.len();
            state.zr[r.clone()].copy_from_slice(&k.state.zr[..n]);
            state.zi[r.clone()].copy_from_slice(&k.state.zi[..n]);
            if u.attack {
                state.ur[r.clone()].copy_from_slice(&k.state.ur[..n]);
                state.ui[r].copy_from_slice(&k.state.ui[..n]);
            }
        }
        for task in &self.tasks[..count] {
            let mut b = task.batch.try_lock().unwrap();
            for i in 0..left.len() {
                left[i] += b.left[i];
                right[i] += b.right[i];
            }
            b.coeff = None;
        }
        true
    }
}
