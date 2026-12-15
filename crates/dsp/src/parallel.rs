//! Allocation-free task publication and the standalone worker pool.
use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::resonator::MAX_BLOCK;
use crate::ftz::DenormalGuard;

/// Maximum tasks in a batch, including the calling thread in a dedicated pool.
pub const MAX_THREADS: usize = 8;
/// Default amount of work required per task over a full chunk.
pub const DEFAULT_MIN_WORK_PER_TASK: usize = 384;

/// One task that can be run on an audio or worker thread.
pub trait Job: Debug + Send + Sync {
    /// Runs the task without blocking, allocating or performing I/O.
    fn run(&self);
}

#[derive(Default, Debug)]
#[repr(align(64))]
struct Slot {
    job: Mutex<Option<Arc<dyn Job>>>,
    ticket: AtomicUsize,
    claimed: AtomicBool,
    done: AtomicBool,
}

struct Completion<'a>(&'a AtomicBool);
impl Drop for Completion<'_> {
    fn drop(&mut self) {
        self.0.store(true, Release);
    }
}

impl Slot {
    fn run(&self, generation: usize) {
        // A callback preempted before claiming cannot take a later batch's slot.
        if self
            .ticket
            .compare_exchange(generation, 0, AcqRel, Acquire)
            .is_err()
        {
            return;
        }
        self.claimed.store(true, Release);
        let _done = Completion(&self.done);
        self.job
            .try_lock()
            .expect("claimed task")
            .as_ref()
            .unwrap()
            .run();
    }
}

/// Publishes batches to a pool managed by the caller.
#[derive(Debug)]
pub struct ExternalPoolHandle {
    slots: Box<[Slot]>,
    active_tasks: AtomicUsize,
    publishing: AtomicBool,
    generation: AtomicUsize,
}

impl ExternalPoolHandle {
    /// Allocates the slots for up to `max_tasks` tasks, clamped to the supported range.
    pub fn new(max_tasks: usize) -> Arc<Self> {
        Arc::new(Self {
            slots: (0..max_tasks.clamp(1, MAX_THREADS))
                .map(|_| Slot::default())
                .collect(),
            active_tasks: 0.into(),
            publishing: false.into(),
            generation: 1.into(),
        })
    }

    /// The number of available task slots.
    #[inline]
    pub fn max_tasks(&self) -> usize {
        self.slots.len()
    }

    /// Runs the indexed task if it is still pending.
    pub fn exec(&self, task_index: usize) {
        let _ftz = DenormalGuard::new();
        let generation = self.generation.load(Acquire);
        if task_index < self.active_tasks.load(Acquire) {
            self.slots[task_index].run(generation);
        }
    }

    fn execute<J: Job + 'static>(&self, jobs: &[Arc<J>], dispatch: &mut dyn FnMut(usize) -> bool) {
        // A handle can also be supplied by two independent API clients. Only its publisher
        // can write its slots. The other caller retains ownership of its own work.
        if self.publishing.swap(true, Acquire) {
            for job in jobs {
                job.run();
            }
            return;
        }
        let generation = self.generation.load(Relaxed).wrapping_add(1).max(1);
        self.generation.store(generation, Release);
        let slots = &self.slots[..jobs.len()];
        for (slot, job) in slots.iter().zip(jobs) {
            *slot.job.try_lock().unwrap() = Some(job.clone());
            slot.done.store(false, Relaxed);
            slot.claimed.store(false, Relaxed);
            slot.ticket.store(generation, Release);
        }
        self.active_tasks.store(jobs.len(), Release);
        dispatch(jobs.len());
        self.active_tasks.store(0, Release);
        for slot in slots {
            if !slot.claimed.load(Acquire) {
                slot.run(generation);
            }
            wait_until(|| slot.done.load(Acquire));
            slot.job.try_lock().unwrap().take();
        }
        self.publishing.store(false, Release);
    }
}

fn wait_until(mut ready: impl FnMut() -> bool) {
    for _ in 0..512 {
        if ready() {
            return;
        }
        std::hint::spin_loop();
    }
    while !ready() {
        thread::yield_now();
    }
}

/// How long an idle worker spins before it parks: long enough for the gaps between one
/// block's passes, much shorter than an audio period. Under `SCHED_FIFO` (T-026) a worker
/// spinning through the gap between callbacks would hold its core against everything else,
/// or be stopped by the kernel's real-time limit while the audio thread waits for it.
const IDLE_SPIN: Duration = Duration::from_micros(200);

const IDLE: u8 = 0;
const PARKED: u8 = 1;
const RUN: u8 = 2;
const STOP: u8 = 3;

#[derive(Debug, Default)]
#[repr(align(64))]
struct WorkerSlot {
    state: AtomicU8,
    /// The last run panicked; the audio thread reports it.
    failed: AtomicBool,
    job: Mutex<Option<Arc<dyn Job>>>,
}

#[derive(Debug)]
struct Worker {
    slot: Arc<WorkerSlot>,
    thread: JoinHandle<()>,
}
impl Worker {
    fn signal(&self, state: u8) {
        if self.slot.state.swap(state, AcqRel) == PARKED {
            self.thread.thread().unpark();
        }
    }
}

/// A dedicated worker pool whose calling thread runs the first task.
#[derive(Debug)]
pub struct RealTimePool {
    workers: Vec<Worker>,
}
impl RealTimePool {
    /// Starts the workers off the audio thread, counting the caller in `threads`.
    pub fn new(threads: usize) -> std::io::Result<Self> {
        let threads = threads.clamp(1, MAX_THREADS);
        let mut pool = Self {
            workers: Vec::with_capacity(threads - 1),
        };
        for index in 1..threads {
            let slot = Arc::new(WorkerSlot::default());
            let worker = slot.clone();
            let thread = thread::Builder::new()
                .name(format!("dsp-worker-{index}"))
                .spawn(move || {
                    let _guard = DenormalGuard::new();
                    let signal = &worker.state;
                    let mut last = Instant::now();
                    loop {
                        match signal.load(Acquire) {
                            RUN => {
                                // A dead worker would leave the audio thread waiting forever.
                                let job = worker.job.try_lock().unwrap();
                                let run = AssertUnwindSafe(|| job.as_ref().unwrap().run());
                                if catch_unwind(run).is_err() {
                                    worker.failed.store(true, Relaxed);
                                }
                                drop(job);
                                last = Instant::now();
                                signal.store(IDLE, Release);
                            }
                            STOP => break,
                            PARKED => thread::park(),
                            _ if last.elapsed() >= IDLE_SPIN => {
                                let _ = signal.compare_exchange(IDLE, PARKED, AcqRel, Relaxed);
                            }
                            _ => {
                                for _ in 0..64 {
                                    if signal.load(Relaxed) != IDLE {
                                        break;
                                    }
                                    std::hint::spin_loop();
                                }
                            }
                        }
                    }
                })?;
            pool.workers.push(Worker { slot, thread });
            wait_until(|| pool.workers.last().unwrap().slot.state.load(Acquire) == PARKED);
        }
        Ok(pool)
    }
    /// The number of workers plus the caller.
    #[inline]
    pub fn threads(&self) -> usize {
        self.workers.len() + 1
    }

    /// Assigns jobs to workers for subsequent passes.
    pub fn bind<J: Job + 'static>(&self, jobs: &[Arc<J>]) {
        for (worker, job) in self.workers.iter().zip(&jobs[1..]) {
            *worker.slot.job.try_lock().unwrap() = Some(job.clone());
        }
    }

    /// Runs one pass. A panicking task panics here, but only once every worker is idle again.
    pub fn run_bound<J: Job>(&self, jobs: &[Arc<J>]) {
        let workers = &self.workers[..jobs.len() - 1];
        for w in workers {
            w.signal(RUN);
        }
        let own = catch_unwind(AssertUnwindSafe(|| jobs[0].run()));
        let mut failed = false;
        for w in workers {
            wait_until(|| w.slot.state.load(Acquire) != RUN);
            failed |= w.slot.failed.swap(false, Relaxed);
        }
        if let Err(payload) = own {
            resume_unwind(payload);
        }
        assert!(!failed, "a DSP worker panicked");
    }

    /// Runs one pass like [`Self::run_bound`], and while the workers run, the caller first does
    /// `own` (work that cannot be a [`Job`]) and then `jobs[0]`. One join per pass.
    pub fn run_bound_with<J: Job, R>(&self, jobs: &[Arc<J>], own: impl FnOnce() -> R) -> R {
        if jobs.is_empty() {
            return own();
        }
        let workers = &self.workers[..jobs.len() - 1];
        for w in workers {
            w.signal(RUN);
        }
        let result = catch_unwind(AssertUnwindSafe(|| {
            let r = own();
            jobs[0].run();
            r
        }));
        let mut failed = false;
        for w in workers {
            wait_until(|| w.slot.state.load(Acquire) != RUN);
            failed |= w.slot.failed.swap(false, Relaxed);
        }
        let r = match result {
            Ok(r) => r,
            Err(payload) => resume_unwind(payload),
        };
        assert!(!failed, "a DSP worker panicked");
        r
    }

    /// Clears the worker assignments for a batch of `count` jobs.
    pub fn unbind(&self, count: usize) {
        for w in &self.workers[..count - 1] {
            w.slot.job.try_lock().unwrap().take();
        }
    }
}
impl Drop for RealTimePool {
    fn drop(&mut self) {
        for w in &self.workers {
            w.signal(STOP);
        }
        for w in self.workers.drain(..) {
            let _ = w.thread.join();
        }
    }
}

/// The execution mode and dispatch context for a batch of tasks.
pub enum Executor<'a> {
    /// The caller processes the work directly.
    Inline,
    /// The caller shares the batch with dedicated workers.
    Dedicated(&'a RealTimePool),
    /// A callback dispatches the batch to an external pool.
    External(&'a ExternalPoolHandle, &'a mut dyn FnMut(usize) -> bool),
}

impl Executor<'_> {
    /// The maximum tasks available in this mode.
    #[inline]
    pub fn capacity(&self) -> usize {
        match self {
            Self::Inline => 1,
            Self::Dedicated(p) => p.threads(),
            Self::External(h, _) => h.max_tasks(),
        }
    }
    /// Executes the batch to completion in a dedicated or external pool.
    pub fn execute<J: Job + 'static>(&mut self, jobs: &[Arc<J>]) {
        self.execute_with(jobs, || {});
    }

    /// Executes the batch to completion, running `own` on the calling thread while dedicated
    /// workers run their tasks (or after the batch in external mode).
    pub fn execute_with<J: Job + 'static, R>(
        &mut self,
        jobs: &[Arc<J>],
        own: impl FnOnce() -> R,
    ) -> R {
        if jobs.is_empty() {
            return own();
        }
        match self {
            Self::Inline => unreachable!("parallel batch without executor"),
            Self::External(h, dispatch) => {
                h.execute(jobs, *dispatch);
                own()
            }
            Self::Dedicated(p) => {
                struct Unbind<'a>(&'a RealTimePool, usize);
                impl Drop for Unbind<'_> {
                    fn drop(&mut self) {
                        self.0.unbind(self.1);
                    }
                }
                p.bind(jobs);
                let _unbind = Unbind(p, jobs.len());
                p.run_bound_with(jobs, own)
            }
        }
    }
}

/// `min_work` counts modes over a full [`MAX_BLOCK`] chunk. A shorter chunk does less work per
/// mode for the same staging and wake-up cost, so it needs more modes.
#[inline]
pub fn chunk_min_work(min_work: usize, frames: usize) -> usize {
    min_work.saturating_mul(MAX_BLOCK) / frames.max(1)
}

/// Largest work unit first, with stable tie breaking by unit and slot index. A unit without
/// work gets slot 0, so a caller that stages it anyway never addresses an unused slot.
pub fn partition<const N: usize>(
    weights: &[usize; N],
    min_work: usize,
    capacity: usize,
    bins: &mut [usize; N],
) -> usize {
    partition_with_caller_load(weights, 0, min_work, capacity, bins)
}

/// Like [`partition`], seeding slot 0 with `caller_load` work that the calling thread runs
/// alongside the workers (for example via [`Executor::execute_with`]).
pub fn partition_with_caller_load<const N: usize>(
    weights: &[usize; N],
    caller_load: usize,
    min_work: usize,
    capacity: usize,
    bins: &mut [usize; N],
) -> usize {
    let capacity = capacity.min(MAX_THREADS);
    if capacity < 2 {
        return 1;
    }
    let total_work: usize = weights.iter().sum();
    let non_zero = weights.iter().filter(|&&w| w != 0).count();
    if non_zero == 0 {
        return 0;
    }
    if caller_load > 0 && total_work < min_work / 2 {
        return 1;
    }
    let max_count = if caller_load > 0 {
        let worker_cap = (total_work / (min_work / 2).max(1)).clamp(1, capacity - 1);
        (worker_cap + 1).min(non_zero + 1)
    } else {
        non_zero.min(capacity)
    };
    let count = (total_work.saturating_add(caller_load) / min_work.max(1))
        .clamp(1, capacity)
        .min(max_count);
    if count <= 1 {
        return count;
    }
    bins.fill(0);
    let mut order: [usize; N] = std::array::from_fn(|i| i);
    order.sort_unstable_by_key(|&i| (std::cmp::Reverse(weights[i]), i));
    let mut loads = [0; MAX_THREADS];
    loads[0] = caller_load;
    for i in order {
        if weights[i] == 0 {
            break;
        }
        let slot = (0..count).min_by_key(|&s| loads[s]).unwrap();
        bins[i] = slot;
        loads[slot] += weights[i];
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lpt_balances_uneven_chords_without_empty_workers() {
        for weights in [[16, 16, 96, 16, 128, 64, 32, 16, 32, 16], [32; 10]] {
            let mut bins = [0; 10];
            assert_eq!(partition(&weights, 1, 4, &mut bins), 4);
            let mut loads = [0; 4];
            for (bin, weight) in bins.into_iter().zip(weights) {
                loads[bin] += weight;
            }
            assert!(loads.iter().all(|&load| load > 0));
            assert!(
                loads.iter().max().unwrap() - loads.iter().min().unwrap()
                    <= *weights.iter().max().unwrap()
            );
        }
    }

    /// Counts its runs; panics while `armed`.
    #[derive(Debug, Default)]
    struct Trap {
        armed: AtomicBool,
        runs: AtomicUsize,
    }
    impl Job for Trap {
        fn run(&self) {
            self.runs.fetch_add(1, Relaxed);
            assert!(!self.armed.load(Relaxed), "trap");
        }
    }
    fn traps() -> [Arc<Trap>; 4] {
        Default::default()
    }

    /// Runs `body` on its own thread: a hang fails the test instead of stalling the suite.
    fn within_ten_seconds(body: impl FnOnce() + Send + 'static) {
        let (send, receive) = std::sync::mpsc::channel();
        let thread = thread::spawn(move || {
            body();
            let _ = send.send(());
        });
        match receive.recv_timeout(Duration::from_secs(10)) {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("hung"),
            _ => thread.join().unwrap(),
        }
    }

    /// Each slot in turn panics once: the panic reaches the caller, and every task of the next
    /// batch still runs (after a panic an external handle runs them on the caller).
    fn survives_panics(run: impl Fn(&[Arc<Trap>])) {
        for bad in 0..4 {
            let jobs = traps();
            jobs[bad].armed.store(true, Relaxed);
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&jobs)));
            assert!(caught.is_err(), "slot {bad}: the panic is reported");
            let jobs = traps();
            run(&jobs);
            assert!(jobs.iter().all(|j| j.runs.load(Relaxed) == 1), "slot {bad}");
        }
    }

    #[test]
    fn dedicated_pool_survives_a_panicking_task() {
        within_ten_seconds(|| {
            let pool = RealTimePool::new(4).unwrap();
            survives_panics(|jobs| Executor::Dedicated(&pool).execute(jobs));
        });
    }

    #[test]
    fn dropping_the_pool_after_a_panic_does_not_hang() {
        within_ten_seconds(|| {
            let pool = RealTimePool::new(2).unwrap();
            let jobs = [Arc::new(Trap::default()), Arc::new(Trap::default())];
            jobs[0].armed.store(true, Relaxed);
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Executor::Dedicated(&pool).execute(&jobs)
            }));
            assert!(caught.is_err());
            drop(pool);
        });
    }

    #[test]
    fn external_pool_survives_a_panicking_task() {
        within_ten_seconds(|| {
            let handle = ExternalPoolHandle::new(4);
            // a host thread contains the panic, as clack does at the FFI boundary
            survives_panics(|jobs| {
                let mut dispatch = |n: usize| {
                    thread::scope(|s| {
                        for i in 0..n {
                            let handle = &handle;
                            let _ = s.spawn(move || handle.exec(i)).join();
                        }
                    });
                    true
                };
                Executor::External(&handle, &mut dispatch).execute(jobs);
            });
            // nobody runs them: the inline fallback panics on the publisher itself
            survives_panics(|jobs| {
                Executor::External(&handle, &mut |_| false).execute(jobs);
            });
        });
    }

    #[test]
    fn partition_with_caller_load_balances_workers_and_caller() {
        // Light chord with heavy caller_load: bin 0 stays clear for caller's own work, workers get modes.
        let weights = [200, 200, 0, 0];
        let mut bins = [0; 4];
        let count = partition_with_caller_load(&weights, 600, 384, 4, &mut bins);
        assert_eq!(count, 2);
        assert_eq!(bins[0], 1);
        assert_eq!(bins[1], 1);

        // Dense chord: bin 0 starts at 600 so it gets less mode work than workers 1..3.
        let dense = [400, 400, 400, 400, 400, 400];
        let mut bins = [0; 6];
        let count = partition_with_caller_load(&dense, 600, 384, 4, &mut bins);
        assert_eq!(count, 4);
        let mut loads = [600, 0, 0, 0];
        for (b, w) in bins.into_iter().zip(dense) {
            loads[b] += w;
        }
        assert!(loads.iter().all(|&l| l > 0));
        assert!(loads.iter().max().unwrap() - loads.iter().min().unwrap() <= 400);

        // Tiny mode work below min_work/2 stays inline rather than waking workers.
        let tiny = [64, 0, 0, 0];
        let mut bins = [0; 4];
        assert_eq!(partition_with_caller_load(&tiny, 600, 384, 4, &mut bins), 1);

        // Large caller_load with modest total_work caps worker count so workers stay well-fed.
        let modest = [24; 10];
        let mut bins = [0; 10];
        assert_eq!(
            partition_with_caller_load(&modest, 10_000, 384, 4, &mut bins),
            2
        );

        // Edge inputs: min_work == 0, capacity > MAX_THREADS, caller_load == usize::MAX, all-zero.
        let mut bins = [0; 4];
        assert_eq!(
            partition_with_caller_load(&[0; 4], usize::MAX, 0, MAX_THREADS + 4, &mut bins),
            0
        );
        let c =
            partition_with_caller_load(&[50, 50, 0, 0], usize::MAX, 0, MAX_THREADS + 4, &mut bins);
        assert_eq!(c, 3);
        assert!(bins[0] < c && bins[1] < c);
    }

    #[test]
    fn execute_with_runs_own_and_survives_panics() {
        within_ten_seconds(|| {
            let pool = RealTimePool::new(4).unwrap();
            let empty: [Arc<Trap>; 0] = [];
            assert_eq!(
                Executor::Dedicated(&pool).execute_with(&empty, || 7usize),
                7
            );

            let jobs = traps();
            let ran = Executor::Dedicated(&pool).execute_with(&jobs, || 42usize);
            assert_eq!(ran, 42);
            assert!(jobs.iter().all(|j| j.runs.load(Relaxed) == 1));

            // External mode runs `own` after the batch.
            let handle = ExternalPoolHandle::new(4);
            let jobs = traps();
            let order = std::sync::Mutex::new(Vec::new());
            let mut dispatch = |n: usize| {
                for i in 0..n {
                    handle.exec(i);
                }
                order.lock().unwrap().push("batch");
                true
            };
            Executor::External(&handle, &mut dispatch)
                .execute_with(&jobs, || order.lock().unwrap().push("own"));
            assert_eq!(*order.lock().unwrap(), ["batch", "own"]);
            assert!(jobs.iter().all(|j| j.runs.load(Relaxed) == 1));

            // Panic inside `own` unbinds workers and leaves pool reusable.
            let jobs = traps();
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Executor::Dedicated(&pool).execute_with(&jobs, || panic!("own panic"));
            }));
            assert!(caught.is_err());

            // Panic inside a worker while `own` runs also leaves pool reusable.
            let jobs = traps();
            jobs[2].armed.store(true, Relaxed);
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Executor::Dedicated(&pool).execute_with(&jobs, || 123usize)
            }));
            assert!(caught.is_err());

            let jobs = traps();
            let ran = Executor::Dedicated(&pool).execute_with(&jobs, || 99usize);
            assert_eq!(ran, 99);
            assert!(jobs.iter().all(|j| j.runs.load(Relaxed) == 1));
        });
    }
}
