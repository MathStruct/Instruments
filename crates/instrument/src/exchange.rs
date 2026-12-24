//! Coefficient sets built beside the audio thread and swapped in without waiting (T-016, T-122).
//!
//! An engine whose coefficients are too slow to compute between two blocks keeps the current set
//! in an [`Arc`]. A [`Worker`] thread watches a [`Signal`], lets a [`Builder`] make the next set,
//! and hands it over through an [`AudioExchange`]. The audio thread never allocates, frees or
//! blocks: it takes the newest set, and gives the old one back to the worker, which frees it.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, PushError, RingBuffer};

const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Says that something a set is built from has changed, and how far the workers have come.
/// Several engines (the active one and one being prepared) may share it.
#[derive(Debug, Default)]
pub struct Signal {
    generation: AtomicUsize,
    /// Per worker, the generation it has handed over; `None` for a free slot.
    progress: Mutex<Vec<Option<usize>>>,
    wake: Condvar,
}

impl Signal {
    /// Announces a change. Real-time safe.
    pub fn publish(&self) {
        self.generation.fetch_add(1, Ordering::Release);
    }

    pub fn generation(&self) -> usize {
        self.generation.load(Ordering::Acquire)
    }

    /// Runs `publish` (which announces a change) and waits until every worker has handed over
    /// what it built for it: the next block takes it. `false` after `timeout`. For the control
    /// thread.
    pub fn publish_sync(&self, timeout: Duration, publish: impl FnOnce()) -> bool {
        let progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        publish();
        let generation = self.generation();
        self.wake.notify_all();
        let (progress, _) = self
            .wake
            .wait_timeout_while(progress, timeout, |p| {
                p.iter()
                    .flatten()
                    .any(|&g| !generation_reached(g, generation))
            })
            .unwrap_or_else(PoisonError::into_inner);
        progress
            .iter()
            .flatten()
            .all(|&g| generation_reached(g, generation))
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
/// Retired sets waiting for the worker to free them.
const RETIRED_CAPACITY: usize = 4;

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

// Active and prepared engines share a signal. Offline mode must wait for
// every registered builder, even while the previous engine is retiring.
struct Registration {
    signal: Arc<Signal>,
    index: usize,
}
impl Registration {
    fn new(signal: Arc<Signal>, seen: usize) -> Self {
        let mut slots = signal.progress.lock().unwrap();
        let index = slots
            .iter()
            .position(Option::is_none)
            .unwrap_or(slots.len());
        if index == slots.len() {
            slots.push(None)
        }
        slots[index] = Some(seen);
        drop(slots);
        Self { signal, index }
    }
    fn publish(&self, progress: Option<usize>) {
        self.signal.progress.lock().unwrap()[self.index] = progress;
        self.signal.wake.notify_all();
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.publish(None)
    }
}

/// Makes coefficient sets on the worker's thread.
pub trait Builder: Send + 'static {
    type Set: Send + Sync + 'static;

    /// The set for the latest requests, or `None` if they give the set built last.
    fn rebuild(&mut self) -> Option<Arc<Self::Set>>;

    /// Whether something outside the [`Signal`] can change (an external tuning): the worker then
    /// asks [`Self::rebuild`] at every poll.
    fn polls(&self) -> bool {
        false
    }
}

/// The thread that builds the sets.
#[derive(Debug)]
pub struct Worker<T> {
    signal: Arc<Signal>,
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
    /// Starts the thread `name`, which looks every 5 ms whether `signal` has moved on from
    /// `seen`, the generation the engine's current set was built for. The engine keeps the
    /// returned exchange.
    pub fn start(
        name: &str,
        signal: Arc<Signal>,
        mut seen: usize,
        mut builder: impl Builder<Set = T>,
    ) -> io::Result<(Self, AudioExchange<T>)> {
        let (exchange, mut incoming, mut retired) = AudioExchange::new();
        let (shutdown, quit) = mpsc::channel::<Shutdown<T>>();
        let watched = Arc::clone(&signal);
        let registration = Registration::new(Arc::clone(&signal), seen);
        // A finished build the incoming ring had no room for (the audio thread is not taking
        // sets, e.g. the host paused callbacks), paired with the generation it satisfies; a
        // newer build replaces it here, on the worker, and progress is published only once the
        // build actually enters `incoming` (review M1).
        let mut unsent: Option<(usize, Arc<T>)> = None;
        let thread = thread::Builder::new().name(name.into()).spawn(move || {
            loop {
                let progress = watched.progress.lock().unwrap();
                let _wait = watched
                    .wake
                    .wait_timeout_while(progress, POLL_INTERVAL, |_| watched.generation() == seen)
                    .unwrap();
                drop(_wait);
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
                    registration.publish(Some(delivered));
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
                        registration.publish(Some(seen));
                    }
                    continue;
                };
                // A superseded unsent build is freed here, on the worker.
                drop(unsent.replace((seen, next)));
                if let Some(delivered) = send(&mut incoming, &mut unsent) {
                    registration.publish(Some(delivered));
                }
            }
        })?;
        Ok((
            Self {
                signal,
                shutdown,
                thread,
            },
            exchange,
        ))
    }

    /// Ends the thread, which frees every set. Call off the audio thread, after rendering.
    pub fn stop(self, exchange: AudioExchange<T>, current: Arc<T>) {
        let _ = self.shutdown.send(Shutdown { exchange, current });
        self.signal.wake.notify_all();
        let _ = self.thread.join();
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
        let refresh = |timeout| signal.publish_sync(timeout, || signal.publish());
        signal.generation.store(usize::MAX, Ordering::Release);
        let reg = Registration::new(Arc::clone(&signal), usize::MAX);
        // Publishing wraps generation from usize::MAX to 0; a worker still at usize::MAX is
        // behind generation 0, so publish_sync must NOT treat usize::MAX >= 0 as complete.
        assert!(
            !refresh(Duration::ZERO),
            "wrapped generation 0 was falsely satisfied by stale worker progress usize::MAX"
        );
        reg.publish(Some(0));
        assert!(!refresh(Duration::ZERO));
        // After a second refresh (gen = 1), publishing 1 satisfies it.
        reg.publish(Some(signal.generation()));
        assert!(signal.publish_sync(Duration::ZERO, || {}));
    }

    #[test]
    fn retiring_one_builder_keeps_the_barrier_for_the_other() {
        let signal = Arc::new(Signal::default());
        let refresh = || signal.publish_sync(Duration::ZERO, || signal.publish());
        let old = Registration::new(Arc::clone(&signal), signal.generation());
        let next = Registration::new(Arc::clone(&signal), signal.generation());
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
        fn rebuild(&mut self) -> Option<Arc<usize>> {
            let latest = self.latest.load(Ordering::Acquire);
            (std::mem::replace(&mut self.built, latest) != latest).then(|| Arc::new(latest))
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
                Worker::start("test", Arc::clone(&signal), signal.generation(), number).unwrap();
            let mut current = Arc::new(0);
            let wait = Duration::from_secs(5);
            // Announced, but nothing changed: handed over at once, and no set comes.
            assert!(signal.publish_sync(wait, || signal.publish()));
            assert!(exchange.pending().is_none());
            // Changed and announced.
            latest.store(1, Ordering::Release);
            assert!(signal.publish_sync(wait, || signal.publish()));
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
            worker.stop(exchange, current);
        }
    }
}
