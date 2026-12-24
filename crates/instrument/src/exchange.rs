//! Coefficient sets built beside the audio thread and swapped in without waiting (T-016, T-122).
//!
//! An engine whose coefficients are too slow to compute between two blocks keeps the current set
//! in an [`Arc`]. A [`Worker`] thread watches a [`Signal`], lets a [`Builder`] make the next set,
//! and hands it over through an [`AudioExchange`]. The audio thread never allocates, frees or
//! blocks: it takes the newest set, and gives the old one back to the worker, which frees it.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, PushError, RingBuffer};

const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Says that something a set is built from has changed, and how far the workers have come.
/// Several engines (the active one and one being prepared) may share it.
#[derive(Debug, Default)]
pub struct Signal {
    generation: AtomicUsize,
    progress: Mutex<Vec<Progress>>,
    wake: Condvar,
}

/// How far one worker is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Progress {
    /// No worker has this slot.
    Free,
    /// It has handed over what it built for this generation.
    Delivered(usize),
    /// Its thread panicked: nothing more will come.
    Failed,
}

impl Signal {
    /// Announces a change. Real-time safe.
    pub fn publish(&self) {
        self.generation.fetch_add(1, Ordering::Release);
    }

    pub fn generation(&self) -> usize {
        self.generation.load(Ordering::Acquire)
    }

    /// Waits until every worker has handed over what it built for all changes published so far:
    /// the next block takes it. `false` after `timeout`, or as soon as a worker has failed. For
    /// the control thread.
    pub fn wait_delivered(&self, timeout: Duration) -> bool {
        let generation = self.generation();
        let progress = self.lock();
        self.wake.notify_all();
        let (progress, _) = self
            .wake
            .wait_timeout_while(progress, timeout, |p| {
                !p.contains(&Progress::Failed) && !p.iter().all(|p| p.reached(generation))
            })
            .unwrap_or_else(PoisonError::into_inner);
        progress.iter().all(|p| p.reached(generation))
    }

    /// Whether a worker has panicked: no change reaches its engine any more.
    pub fn failed(&self) -> bool {
        self.lock().contains(&Progress::Failed)
    }

    /// The slots. They stay consistent if a thread panics with the lock held, so a poisoned
    /// lock is taken as it is.
    fn lock(&self) -> MutexGuard<'_, Vec<Progress>> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Progress {
    fn reached(self, generation: usize) -> bool {
        match self {
            Self::Free => true,
            Self::Delivered(own) => generation_reached(own, generation),
            Self::Failed => false,
        }
    }
}

/// Wrap-aware modular comparison: `true` if `progress` is at or ahead of `target`
/// (assuming fewer than `isize::MAX` generations are in flight at once).
fn generation_reached(progress: usize, target: usize) -> bool {
    (progress.wrapping_sub(target) as isize) >= 0
}

/// Builds the worker can hand over before the audio thread takes one (review M1). Both rings are
/// wait-free SPSC (`rtrb`); the worker never replaces an item in the ring, it keeps a build the
/// ring has no room for and retries at its next poll, and the audio thread drains the ring so
/// the newest build wins.
pub const INCOMING_CAPACITY: usize = 4;
/// Retired sets waiting for the worker to free them. Never full, or a set that the worker has
/// reported as delivered would have to wait: between two times that the worker empties this ring,
/// the audio thread can retire at most a full incoming ring, the pending set and the two sets
/// that one round of the worker sends.
const RETIRED_CAPACITY: usize = INCOMING_CAPACITY + 4;

/// The only part of the exchange touched by rendering, generic over the coefficient set it
/// carries.
#[derive(Debug)]
pub struct AudioExchange<T> {
    incoming: Consumer<Arc<T>>,
    pending: Option<Arc<T>>,
    retired: Producer<Arc<T>>,
}

impl<T> AudioExchange<T> {
    /// The exchange and the worker's two ends of it: the sets to come and the retired ones.
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> (Self, Producer<Arc<T>>, Consumer<Arc<T>>) {
        let (incoming, receive) = RingBuffer::new(INCOMING_CAPACITY);
        let (retired, receive_retired) = RingBuffer::new(RETIRED_CAPACITY);
        (
            Self {
                incoming: receive,
                pending: None,
                retired,
            },
            incoming,
            receive_retired,
        )
    }

    /// Retain the newest published build throughout the fade. Every set taken from the ring
    /// reserves a retire slot first (one for the later swap, one more for each superseded
    /// pending set), so a superseded set is destroyed only by the worker. Wait-free: at most
    /// [`INCOMING_CAPACITY`] pops, never a spin.
    pub fn pending(&mut self) -> Option<&T> {
        if self.retired.is_full() {
            return None;
        }
        loop {
            let need = if self.pending.is_some() { 2 } else { 1 };
            if self.retired.slots() < need {
                break;
            }
            match self.incoming.pop() {
                Ok(next) => {
                    if let Some(old) = self.pending.replace(next) {
                        self.retired.push(old).expect("reserved retire slot");
                    }
                }
                Err(_) => break,
            }
        }
        self.pending.as_deref()
    }

    pub fn swap(&mut self, current: &mut Arc<T>, transfer: impl FnOnce(&mut T, &mut T)) -> bool {
        let Some(mut next) = self.pending.take() else {
            return false;
        };
        transfer(
            Arc::get_mut(current).expect("all render tasks finished"),
            Arc::get_mut(&mut next).expect("unpublished set"),
        );
        let old = std::mem::replace(current, next);
        self.retired.push(old).expect("retire slot reserved");
        true
    }
}

/// A place among those a [`Signal::wait_delivered`] waits for, held from before an engine reads
/// its first settings until its worker ends. Active and prepared engines share a signal, and
/// offline mode must wait for each of them, also for one that is still being prepared and while
/// the previous engine is retiring.
#[derive(Debug)]
pub struct Registration {
    signal: Arc<Signal>,
    index: usize,
    seen: usize,
}
impl Registration {
    /// Take it first, then read what the set is built from: a change in between is seen by the
    /// worker and holds up the barrier until it is built.
    pub fn new(signal: Arc<Signal>) -> Self {
        let seen = signal.generation();
        let mut slots = signal.lock();
        let index = slots
            .iter()
            .position(|&p| p == Progress::Free)
            .unwrap_or(slots.len());
        if index == slots.len() {
            slots.push(Progress::Free)
        }
        slots[index] = Progress::Delivered(seen);
        drop(slots);
        Self {
            signal,
            index,
            seen,
        }
    }
    fn publish(&self, progress: Progress) {
        self.signal.lock()[self.index] = progress;
        self.signal.wake.notify_all();
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.publish(Progress::Free)
    }
}

/// Marks the slot while the worker's thread unwinds, so that nobody takes the silence of a dead
/// worker for a delivery.
struct MarkFailure<'a>(&'a Registration);
impl Drop for MarkFailure<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.publish(Progress::Failed)
        }
    }
}

/// Makes coefficient sets on the worker's thread.
pub trait Builder: Send + 'static {
    type Set: Send + Sync + 'static;

    /// The set for the latest requests, or `None` if they give the set built last.
    fn rebuild(&mut self) -> Option<Self::Set>;

    /// Whether something outside the [`Signal`] can change (an external tuning): the worker then
    /// asks [`Self::rebuild`] at every poll.
    fn polls(&self) -> bool {
        false
    }
}

/// The thread that builds the sets.
#[derive(Debug)]
pub struct Worker<T> {
    /// Kept here, not by the thread: a failed worker's slot stays marked until it is stopped.
    registration: Arc<Registration>,
    stopping: Arc<AtomicBool>,
    shutdown: Sender<Shutdown<T>>,
    thread: JoinHandle<()>,
}

/// Transferred only after rendering ends. Giving the worker both audio endpoints lets it reclaim
/// the current set, any waiting set, and retired sets, including a set sent just before shutdown.
#[derive(Debug)]
struct Shutdown<T> {
    exchange: AudioExchange<T>,
    current: Arc<T>,
}

impl<T: Send + Sync + 'static> Worker<T> {
    /// Starts the thread `name`, which looks every 5 ms whether the signal has moved on since
    /// `registration` was taken, before the engine's current set was built. The engine keeps
    /// the returned exchange.
    pub fn start(
        name: &str,
        registration: Registration,
        mut builder: impl Builder<Set = T>,
    ) -> io::Result<(Self, AudioExchange<T>)> {
        let (exchange, mut incoming, mut retired) = AudioExchange::new();
        let (shutdown, quit) = mpsc::channel::<Shutdown<T>>();
        let watched = Arc::clone(&registration.signal);
        let mut seen = registration.seen;
        let registration = Arc::new(registration);
        let own = Arc::clone(&registration);
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopping);
        // A finished build the incoming ring had no room for (the audio thread is not taking
        // sets, e.g. the host paused callbacks), paired with the generation it satisfies; a
        // newer build replaces it here, on the worker, and progress is published only once the
        // build actually enters `incoming` (review M1).
        let mut unsent: Option<(usize, Arc<T>)> = None;
        let thread = thread::Builder::new().name(name.into()).spawn(move || {
            let registration = own;
            let _failure = MarkFailure(&registration);
            loop {
                let wait = watched
                    .wake
                    .wait_timeout_while(watched.lock(), POLL_INTERVAL, |_| {
                        watched.generation() == seen && !stop.load(Ordering::Acquire)
                    })
                    .unwrap_or_else(PoisonError::into_inner);
                drop(wait);
                match quit.try_recv() {
                    Ok(Shutdown {
                        mut exchange,
                        current,
                    }) => {
                        drop(current);
                        drop(exchange.pending.take());
                        while let Ok(waiting) = exchange.incoming.pop() {
                            drop(waiting);
                        }
                        drop(unsent.take());
                        while let Ok(old) = retired.pop() {
                            drop(old);
                        }
                        return;
                    }
                    Err(TryRecvError::Disconnected) => return,
                    Err(TryRecvError::Empty) => {}
                }
                while let Ok(old) = retired.pop() {
                    drop(old);
                }
                if let Some(delivered) = send(&mut incoming, &mut unsent) {
                    registration.publish(Progress::Delivered(delivered));
                }
                let generation = watched.generation();
                if generation == seen && !builder.polls() {
                    continue;
                }
                seen = generation;
                let Some(next) = builder.rebuild() else {
                    if let Some((pending_gen, _)) = &mut unsent {
                        *pending_gen = seen;
                    } else {
                        registration.publish(Progress::Delivered(seen));
                    }
                    continue;
                };
                // A superseded unsent build is freed here, on the worker.
                drop(unsent.replace((seen, Arc::new(next))));
                if let Some(delivered) = send(&mut incoming, &mut unsent) {
                    registration.publish(Progress::Delivered(delivered));
                }
            }
        })?;
        Ok((
            Self {
                registration,
                stopping,
                shutdown,
                thread,
            },
            exchange,
        ))
    }

    /// Ends the thread, which frees every set. `false` if it had panicked. Call off the audio
    /// thread, after rendering.
    pub fn stop(self, exchange: AudioExchange<T>, current: Arc<T>) -> bool {
        let _ = self.shutdown.send(Shutdown { exchange, current });
        {
            // Under the lock, or the worker could check the flag just before and sleep on.
            let _slots = self.registration.signal.lock();
            self.stopping.store(true, Ordering::Release);
        }
        self.registration.signal.wake.notify_all();
        self.thread.join().is_ok()
    }
}

/// Hands the worker's newest build to the audio thread if the ring has room; otherwise keeps it
/// for the next poll. Returns the delivered generation when the push succeeds. Never blocks.
fn send<T>(incoming: &mut Producer<Arc<T>>, unsent: &mut Option<(usize, Arc<T>)>) -> Option<usize> {
    if let Some((generation, next)) = unsent.take() {
        match incoming.push(next) {
            Ok(()) => return Some(generation),
            Err(PushError::Full(next)) => *unsent = Some((generation, next)),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_sync_handles_generation_wraparound() {
        let signal = Arc::new(Signal::default());
        let refresh = |timeout| {
            signal.publish();
            signal.wait_delivered(timeout)
        };
        signal.generation.store(usize::MAX, Ordering::Release);
        let reg = Registration::new(Arc::clone(&signal));
        // Publishing wraps generation from usize::MAX to 0; a worker still at usize::MAX is
        // behind generation 0, so the barrier must NOT treat usize::MAX >= 0 as complete.
        assert!(
            !refresh(Duration::ZERO),
            "wrapped generation 0 was falsely satisfied by stale worker progress usize::MAX"
        );
        reg.publish(Progress::Delivered(0));
        assert!(!refresh(Duration::ZERO));
        // After a second refresh (gen = 1), publishing 1 satisfies it.
        reg.publish(Progress::Delivered(signal.generation()));
        assert!(signal.wait_delivered(Duration::ZERO));
    }

    #[test]
    fn retiring_one_builder_keeps_the_barrier_for_the_other() {
        let signal = Arc::new(Signal::default());
        let refresh = || {
            signal.publish();
            signal.wait_delivered(Duration::ZERO)
        };
        let old = Registration::new(Arc::clone(&signal));
        let next = Registration::new(Arc::clone(&signal));
        drop(old);
        assert!(!refresh());
        drop(next);
        assert!(refresh());
    }

    /// Builds a set only when the number it watches has changed.
    struct Number {
        latest: Arc<AtomicUsize>,
        built: usize,
        polls: bool,
    }

    impl Builder for Number {
        type Set = usize;
        fn rebuild(&mut self) -> Option<usize> {
            let latest = self.latest.load(Ordering::Acquire);
            (std::mem::replace(&mut self.built, latest) != latest).then_some(latest)
        }
        fn polls(&self) -> bool {
            self.polls
        }
    }

    #[test]
    fn only_a_changed_request_or_a_polled_source_brings_a_set() {
        for polls in [false, true] {
            let signal = Arc::new(Signal::default());
            let latest = Arc::new(AtomicUsize::new(0));
            let number = Number {
                latest: Arc::clone(&latest),
                built: 0,
                polls,
            };
            let (worker, mut exchange) =
                Worker::start("test", Registration::new(Arc::clone(&signal)), number).unwrap();
            let mut current = Arc::new(0);
            let wait = Duration::from_secs(5);
            // Announced, but nothing changed: handed over at once, and no set comes.
            signal.publish();
            assert!(signal.wait_delivered(wait));
            assert!(exchange.pending().is_none());
            // Changed and announced.
            latest.store(1, Ordering::Release);
            signal.publish();
            assert!(signal.wait_delivered(wait));
            assert_eq!(exchange.pending(), Some(&1));
            assert!(exchange.swap(&mut current, |_, _| {}));
            assert_eq!(*current, 1);
            // Changed without an announcement: seen only by a builder that polls.
            latest.store(2, Ordering::Release);
            let end = std::time::Instant::now() + if polls { wait } else { 10 * POLL_INTERVAL };
            while exchange.pending().is_none() && std::time::Instant::now() < end {
                thread::sleep(POLL_INTERVAL);
            }
            assert_eq!(exchange.pending(), polls.then_some(&2));
            assert!(worker.stop(exchange, current));
        }
    }

    /// A builder that panics at its first call.
    struct Broken;
    impl Builder for Broken {
        type Set = usize;
        fn rebuild(&mut self) -> Option<usize> {
            panic!("a builder's fault, on purpose")
        }
    }

    #[test]
    fn the_barrier_waits_for_an_engine_in_preparation() {
        let signal = Arc::new(Signal::default());
        let latest = Arc::new(AtomicUsize::new(0));
        let registration = Registration::new(Arc::clone(&signal));
        let read = latest.load(Ordering::Acquire);
        // The request changes while the engine prepares with what it has read.
        latest.store(1, Ordering::Release);
        signal.publish();
        assert!(!signal.wait_delivered(Duration::from_millis(20)));
        let number = Number {
            latest,
            built: read,
            polls: false,
        };
        let (worker, mut exchange) = Worker::start("test", registration, number).unwrap();
        assert!(signal.wait_delivered(Duration::from_secs(5)));
        assert_eq!(exchange.pending(), Some(&1));
        assert!(worker.stop(exchange, Arc::new(0)));
    }

    #[test]
    fn a_dead_worker_is_no_delivery() {
        let signal = Arc::new(Signal::default());
        let (worker, exchange) =
            Worker::start("test", Registration::new(Arc::clone(&signal)), Broken).unwrap();
        signal.publish();
        let start = std::time::Instant::now();
        assert!(!signal.failed());
        assert!(!signal.wait_delivered(Duration::from_secs(20)));
        assert!(signal.failed());
        assert!(!signal.wait_delivered(Duration::from_secs(20)));
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "it waited for a dead worker"
        );
        assert!(!worker.stop(exchange, Arc::new(0)));
        // Its slot is free again and does not block the next worker's barrier.
        assert!(signal.wait_delivered(Duration::ZERO) && !signal.failed());
    }

    /// The most the audio thread can retire while the worker is busy with one round.
    #[test]
    fn a_delivered_set_is_taken_however_many_were_retired() {
        let (mut exchange, mut incoming, _retired) = AudioExchange::new();
        let mut current = Arc::new(0);
        incoming.push(Arc::new(1)).unwrap();
        assert_eq!(exchange.pending(), Some(&1));
        let mut newest = 1;
        for _ in 0..INCOMING_CAPACITY + 2 {
            newest += 1;
            incoming.push(Arc::new(newest)).unwrap();
            assert_eq!(exchange.pending(), Some(&newest));
        }
        assert!(exchange.swap(&mut current, |_, _| {}));
        assert_eq!(*current, newest);
    }

    #[test]
    fn a_poisoned_lock_does_not_end_the_worker() {
        let signal = Arc::new(Signal::default());
        let latest = Arc::new(AtomicUsize::new(0));
        let number = Number {
            latest: Arc::clone(&latest),
            built: 0,
            polls: false,
        };
        let (worker, exchange) =
            Worker::start("test", Registration::new(Arc::clone(&signal)), number).unwrap();
        let poisoned = Arc::clone(&signal);
        let _ = thread::spawn(move || {
            let _slots = poisoned.progress.lock();
            panic!("on purpose, with the lock held")
        })
        .join();
        assert!(signal.progress.is_poisoned());
        latest.store(1, Ordering::Release);
        signal.publish();
        assert!(signal.wait_delivered(Duration::from_secs(5)));
        assert!(worker.stop(exchange, Arc::new(0)));
    }
}
