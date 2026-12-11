//! T-024 test support: an in-process CLAP host that offers `thread-pool`
//! (`clack_extensions::thread_pool::HostThreadPool`) in several behaviours, for
//! `thread_pool_spec.rs` and `thread_pool_no_alloc.rs`.
//!
//! Written before the implementation exists and not compiled yet. The clack host-side calls
//! marked `CLACK-API` could not be checked against the crate source when this was written
//! (registry not readable from the writing session); they are the only places to adjust if
//! clack-host / clack-extensions 0.2 differ:
//!
//! 1. `SharedHandler::initializing(&self, InitializingPluginHandle<'a>)` stores the instance;
//! 2. `InitializingPluginHandle::shared()` gives the `PluginSharedHandle<'a>` (assumed `Copy`);
//! 3. `PluginThreadPool::exec(&self, &mut PluginSharedHandle, u32)` (`&mut` coerces to `&` if
//!    the parameter is a shared reference);
//! 4. `HostThreadPoolImpl::request_exec(&mut self, u32) -> Result<(), HostError>` on the
//!    audio-processor handler;
//! 5. `PluginInstance::plugin_shared_handle()` (used directly by `thread_pool_spec.rs` to call
//!    `exec` on an inactive plugin);
//! 6. the workspace must enable clack-extensions' `thread-pool` feature.

#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, OnceLock};
use std::thread::JoinHandle;

use assert_no_alloc::assert_no_alloc;
use clack_extensions::thread_pool::{HostThreadPool, HostThreadPoolImpl, PluginThreadPool};
use clack_host::factory::plugin::PluginFactory;
use clack_host::prelude::*;
use instruments_plugin::PianoEntry;

/// How the host answers `request_exec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The host does not offer `thread-pool` at all (the reference).
    Absent,
    /// Pre-spawned workers run the tasks concurrently.
    Parallel,
    /// `0..n` on the audio thread.
    Sequential,
    /// `(0..n).rev()` on the audio thread.
    Reverse,
    /// Even indices only, then `Ok(())` (a buggy host).
    PartialSkip,
    /// `Err(HostError::Message("denied"))` without running anything.
    Deny,
}

pub const WORKERS: usize = 3;

// ---------------------------------------------------------------------------------------------
// Pre-spawned workers: no thread is spawned (or allocated) during `request_exec`
// ---------------------------------------------------------------------------------------------

type Job = &'static (dyn Fn(u32) + Sync);

struct Inner {
    start: Barrier,
    done: Barrier,
    count: AtomicU32,
    next: AtomicU32,
    stop: AtomicBool,
    job: Mutex<Option<Job>>,
    /// Wrap every task in `assert_no_alloc` on the worker.
    check_alloc: bool,
}

pub struct Workers {
    inner: Arc<Inner>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl Workers {
    pub fn new(workers: usize, check_alloc: bool) -> Self {
        let inner = Arc::new(Inner {
            start: Barrier::new(workers + 1),
            done: Barrier::new(workers + 1),
            count: AtomicU32::new(0),
            next: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            job: Mutex::new(None),
            check_alloc,
        });
        let threads = (0..workers)
            .map(|_| {
                let s = Arc::clone(&inner);
                std::thread::spawn(move || {
                    loop {
                        s.start.wait();
                        if s.stop.load(Ordering::Acquire) {
                            break;
                        }
                        let job = s.job.lock().unwrap().expect("a job while started");
                        let work = || {
                            loop {
                                let i = s.next.fetch_add(1, Ordering::AcqRel);
                                if i >= s.count.load(Ordering::Acquire) {
                                    break;
                                }
                                job(i);
                            }
                        };
                        if s.check_alloc {
                            assert_no_alloc(work);
                        } else {
                            work();
                        }
                        s.done.wait();
                    }
                })
            })
            .collect();
        Self {
            inner,
            threads: Mutex::new(threads),
        }
    }

    /// Runs `job(0..n)` on the workers and returns when all are done. Allocation-free.
    pub fn run(&self, n: u32, job: &(dyn Fn(u32) + Sync)) {
        // SAFETY: the workers only call `job` between the two barriers below, and the slot is
        // cleared before this function returns, so the reference never outlives `job`.
        let job: Job = unsafe { std::mem::transmute::<&(dyn Fn(u32) + Sync), Job>(job) };
        *self.inner.job.lock().unwrap() = Some(job);
        self.inner.count.store(n, Ordering::Release);
        self.inner.next.store(0, Ordering::Release);
        self.inner.start.wait();
        self.inner.done.wait();
        *self.inner.job.lock().unwrap() = None;
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Release);
        self.inner.start.wait();
        for t in self.threads.get_mut().unwrap().drain(..) {
            let _ = t.join();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The host
// ---------------------------------------------------------------------------------------------

pub struct PoolHost;

/// What the host saw; the test keeps a clone of the `Arc`.
#[derive(Default)]
pub struct Counters {
    /// `request_exec` calls.
    pub requests: AtomicUsize,
    /// The largest `task_count` asked for.
    pub max_task_count: AtomicU32,
    /// `exec` calls the host made.
    pub executed: AtomicUsize,
}

impl Counters {
    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }
    pub fn max_task_count(&self) -> u32 {
        self.max_task_count.load(Ordering::Relaxed)
    }
    pub fn executed(&self) -> usize {
        self.executed.load(Ordering::Relaxed)
    }
}

pub struct PoolShared<'a> {
    pub mode: Mode,
    /// CLACK-API 1: set in `initializing`.
    instance: OnceLock<InitializedPluginHandle<'a>>,
    counters: Arc<Counters>,
    workers: Option<Workers>,
}

impl PoolShared<'_> {
    pub fn new(mode: Mode, check_alloc: bool, counters: Arc<Counters>) -> Self {
        Self {
            mode,
            instance: OnceLock::new(),
            counters,
            workers: (mode == Mode::Parallel).then(|| Workers::new(WORKERS, check_alloc)),
        }
    }
}

impl<'a> SharedHandler<'a> for PoolShared<'a> {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

pub struct PoolMain<'a>(&'a PoolShared<'a>);
impl<'a> MainThreadHandler<'a> for PoolMain<'a> {
    fn initialized(&self, instance: InitializedPluginHandle<'a>) {
        let _ = self.0.instance.set(instance);
    }
}

pub struct PoolAudio<'a> {
    pub shared: &'a PoolShared<'a>,
}
impl<'a> AudioProcessorHandler<'a> for PoolAudio<'a> {}

impl HostHandlers for PoolHost {
    type Shared<'a> = PoolShared<'a>;
    type MainThread<'a> = PoolMain<'a>;
    type AudioProcessor<'a> = PoolAudio<'a>;

    fn declare_extensions(builder: &mut HostExtensions<Self>, shared: &PoolShared) {
        if shared.mode != Mode::Absent {
            builder.register::<HostThreadPool>();
        }
    }
}

/// CLACK-API 4.
impl HostThreadPoolImpl for PoolAudio<'_> {
    fn request_exec(&mut self, task_count: u32) -> Result<(), HostError> {
        let s = self.shared;
        let c = &*s.counters;
        c.requests.fetch_add(1, Ordering::Relaxed);
        c.max_task_count.fetch_max(task_count, Ordering::Relaxed);
        if s.mode == Mode::Deny {
            return Err(HostError::Message("denied"));
        }
        let instance = s.instance.get().ok_or(HostError::Message("no instance"))?;
        let pool = instance
            .get_extension::<PluginThreadPool>()
            .ok_or(HostError::Message("no plugin thread pool"))?;
        // CLACK-API 2
        instance
            .access(|handle| {
                let exec = |i: u32| {
                    // CLACK-API 3
                    pool.exec(&handle, i);
                    c.executed.fetch_add(1, Ordering::Relaxed);
                };
                match s.mode {
                    Mode::Parallel => s.workers.as_ref().unwrap().run(task_count, &exec),
                    Mode::Sequential => (0..task_count).for_each(exec),
                    Mode::Reverse => (0..task_count).rev().for_each(exec),
                    Mode::PartialSkip => (0..task_count).step_by(2).for_each(exec),
                    Mode::Absent | Mode::Deny => unreachable!(),
                }
            })
            .ok_or(HostError::Message("instance unavailable"))?;
        Ok(())
    }
}

/// Loads the piano into a host of `mode`; with `check_alloc`, the `Parallel` host's workers run
/// every task under `assert_no_alloc`. The counters record what the host saw.
pub fn load(
    mode: Mode,
    check_alloc: bool,
) -> (PluginEntry, PluginInstance<PoolHost>, Arc<Counters>) {
    let counters = Arc::new(Counters::default());
    let theirs = Arc::clone(&counters);
    let info = HostInfo::new("instruments-t024-test", "", "", "").unwrap();
    let entry = PluginEntry::load_from_clack::<PianoEntry>(c"").unwrap();
    let descriptor = entry
        .get_factory::<PluginFactory>()
        .unwrap()
        .plugin_descriptor(0)
        .unwrap();
    let instance = PluginInstance::<PoolHost>::new(
        move |_| PoolShared::new(mode, check_alloc, theirs),
        |shared| PoolMain(shared),
        &entry,
        descriptor.id().unwrap(),
        &info,
    )
    .unwrap();
    (entry, instance, counters)
}

/// Restores `set_thread_pool_max_tasks(None)` however the test ends.
pub struct MaxTasks;
impl MaxTasks {
    pub fn force(max_tasks: usize) -> Self {
        instruments_plugin::testing::set_thread_pool_max_tasks(Some(max_tasks));
        Self
    }
}
impl Drop for MaxTasks {
    fn drop(&mut self) {
        instruments_plugin::testing::set_thread_pool_max_tasks(None);
    }
}

/// Restores `use_physical_model(false)` however the test ends.
pub struct Physical;
impl Physical {
    pub fn enable() -> Self {
        instruments_plugin::testing::use_physical_model(true);
        Self
    }
}
impl Drop for Physical {
    fn drop(&mut self) {
        instruments_plugin::testing::use_physical_model(false);
    }
}
