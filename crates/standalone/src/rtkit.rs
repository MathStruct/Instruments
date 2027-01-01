//! Real-time scheduling through RealtimeKit (T-142), for users without an `rtprio` limit.
//!
//! `SCHED_FIFO` needs `RLIMIT_RTPRIO`, which a desktop user usually does not have. RealtimeKit
//! (the daemon PipeWire itself uses) grants it over the system D-Bus, to threads of a process
//! whose real-time CPU time is limited (`RLIMIT_RTTIME`). All of this runs on a thread of its own
//! ([`Keeper`]), which D-Bus may keep waiting; the audio thread only reports its thread id.
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::*},
    },
    time::{Duration, Instant},
};

/// How long a real-time thread may run without sleeping before `SIGXCPU`, in microseconds. It
/// is below [`RTTIME_HARD_US`], so the thread can still give up real time before the kernel
/// kills the process.
const RTTIME_SOFT_US: u64 = 150_000;
/// The hard limit in microseconds, RealtimeKit's default `RTTimeUSecMax`.
const RTTIME_HARD_US: u64 = 200_000;
/// The DSP workers' thread names start with this (`instruments_dsp::parallel`).
const WORKER_NAME: &str = "dsp-worker-";

/// How often [`Keeper`] looks for new threads: a new model's workers must not stay behind the
/// callback for long.
const POLL: Duration = Duration::from_millis(100);
/// How long a D-Bus call may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
/// How often, and how far apart, a refused group of threads is tried.
const ATTEMPTS: u32 = 3;
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// `SCHED_RESET_ON_FORK`, which RealtimeKit sets. A process without privileges may not clear
/// it: every later change of the policy must carry it, or fails with `EPERM`.
const RESET_ON_FORK: i32 = 0x4000_0000;

/// The real-time DSP threads, which the `SIGXCPU` handler returns to normal scheduling.
static PROMOTED: [AtomicI32; 32] = [const { AtomicI32::new(0) }; 32];
/// The callback of the stream these threads belong to.
static CALLBACK: AtomicI32 = AtomicI32::new(0);
/// The callback whose stream overran, until [`Promoter`] has seen it (0: none).
static OVERRAN: AtomicI32 = AtomicI32::new(0);
/// The limits set by [`limit_rttime`] (0: none yet), which the handler sets again.
static LIMITS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The priority to ask for: RealtimeKit refuses more than its maximum.
pub fn capped_priority(wanted: i32, max: i32) -> u32 {
    wanted.clamp(1, max.max(1)) as u32
}

/// The `RLIMIT_RTTIME` (soft, hard) to set, from the present limits and RealtimeKit's maximum:
/// within the maximum, never above what the process already has.
pub fn rttime_limits(present: (u64, u64), max_us: u64) -> (u64, u64) {
    let hard = present.1.min(max_us).min(RTTIME_HARD_US);
    let soft = present.0.min(RTTIME_SOFT_US).min(hard / 4 * 3);
    (soft, hard)
}

/// Is this `sched_getscheduler` result a real-time class (ignoring `SCHED_RESET_ON_FORK`).
pub fn is_realtime(policy: i32) -> bool {
    policy >= 0 && matches!(policy & !RESET_ON_FORK, libc::SCHED_FIFO | libc::SCHED_RR)
}

/// The DSP worker threads listed in a `/proc/<pid>/task` directory. A thread that ends
/// meanwhile is left out; one that cannot be read otherwise is an error, not a missing worker.
pub fn worker_threads(task_dir: &Path) -> std::io::Result<Vec<i32>> {
    let mut workers = Vec::new();
    for entry in fs::read_dir(task_dir)? {
        let entry = entry?;
        let name = match fs::read_to_string(entry.path().join("comm")) {
            Ok(name) => name,
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    || error.raw_os_error() == Some(libc::ESRCH) =>
            {
                continue;
            }
            Err(error) => return Err(error),
        };
        if name.starts_with(WORKER_NAME)
            && let Some(tid) = entry.file_name().to_str().and_then(|n| n.parse().ok())
        {
            workers.push(tid);
        }
    }
    Ok(workers)
}

/// Signal zero checks membership without delivering a signal. A TID may have been
/// reused since the last poll. This narrows the race but cannot pin a Linux TID.
fn our_thread(tid: i32) -> bool {
    // SAFETY: integer arguments only, no signal is sent.
    tid > 0 && unsafe { libc::syscall(libc::SYS_tgkill, libc::getpid(), tid, 0) == 0 }
}

/// Returns a thread of this process (0: the calling one) to normal scheduling.
/// Async-signal-safe.
fn demote(tid: i32) {
    let normal = libc::sched_param { sched_priority: 0 };
    // SAFETY: async-signal-safe system calls with valid parameters. Signal 0 only checks that
    // the thread is ours: the id of one that ended may have gone to another process.
    unsafe {
        if tid == 0 || our_thread(tid) {
            libc::sched_setscheduler(tid, libc::SCHED_OTHER | RESET_ON_FORK, &normal);
        }
    }
}

fn set_rttime((soft, hard): (u64, u64)) -> bool {
    let limit = libc::rlimit {
        rlim_cur: soft as libc::rlim_t,
        rlim_max: hard as libc::rlim_t,
    };
    // SAFETY: the pointer is to a valid rlimit. On Linux this is a plain system call.
    unsafe { libc::setrlimit(libc::RLIMIT_RTTIME, &limit) == 0 }
}

/// `SIGXCPU`: a thread ran in real time for the soft limit without a pause.
extern "C" fn overrun(_: libc::c_int) {
    // SAFETY: the address of this thread's errno, valid while the thread runs. The interrupted
    // code must find its value unchanged.
    let errno = unsafe { libc::__errno_location() };
    // SAFETY: as above.
    let saved = unsafe { *errno };
    // Told first: a grant that arrives while the threads are gone through is then seen by
    // `Promoter`, which demotes them again.
    OVERRAN.store(CALLBACK.load(SeqCst).max(1), SeqCst);
    // With each signal the kernel raises the soft limit by a second, past the hard one. Left
    // so, the next overrun would end the process without a signal.
    let [soft, hard] = LIMITS.each_ref().map(|limit| limit.load(SeqCst));
    if hard != 0 {
        set_rttime((soft, hard));
    }
    // The kernel signals the thread that overran, listed or not.
    demote(0);
    for tid in &PROMOTED {
        let tid = tid.load(SeqCst);
        if tid != 0 {
            demote(tid);
        }
    }
    // SAFETY: as above.
    unsafe { *errno = saved };
}

/// Makes `slots` hold exactly `threads`, without ever leaving out one that stays. False when
/// there are too many.
fn register(slots: &[AtomicI32], threads: &[i32]) -> bool {
    for slot in slots {
        if !threads.contains(&slot.load(Relaxed)) {
            slot.store(0, Relaxed);
        }
    }
    threads.iter().all(|&tid| {
        let holding = |wanted| slots.iter().find(|slot| slot.load(Relaxed) == wanted);
        holding(tid).is_some() || holding(0).map(|slot| slot.store(tid, Relaxed)).is_some()
    })
}

fn rttime() -> std::io::Result<(u64, u64)> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: the pointer is to a valid, writable rlimit.
    if unsafe { libc::getrlimit(libc::RLIMIT_RTTIME, &mut limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // `rlim_t` has 32 bits on some systems.
    #[allow(clippy::unnecessary_cast)]
    Ok((limit.rlim_cur as u64, limit.rlim_max as u64))
}

/// Sets `RLIMIT_RTTIME` and the handler that keeps reaching it from ending the process.
fn limit_rttime(max_us: u64) -> std::io::Result<()> {
    let limits = rttime_limits(rttime()?, max_us);
    // Reserve at least two 10 ms ticks on a 100 Hz kernel for SIGXCPU recovery.
    if limits.0 == 0 || limits.1 - limits.0 < 20_000 {
        return Err(std::io::Error::other(
            "real-time CPU limit too short for recovery",
        ));
    }
    LIMITS[0].store(limits.0, SeqCst);
    LIMITS[1].store(limits.1, SeqCst);
    let handler = overrun as *const () as libc::sighandler_t;
    // SAFETY: the handler has the C ABI, lives for the process and is async-signal-safe.
    if unsafe { libc::signal(libc::SIGXCPU, handler) } == libc::SIG_ERR || !set_rttime(limits) {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Where the process has inherited a real-time CPU limit, keeps it from ending the process.
/// Before the first thread takes real time.
pub fn guard_inherited_limit() -> std::io::Result<()> {
    if rttime()?.0 as libc::rlim_t == libc::RLIM_INFINITY {
        return Ok(());
    }
    limit_rttime(RTTIME_HARD_US)
}

fn policy_of(tid: i32) -> i32 {
    // SAFETY: a system call taking only the id.
    unsafe { libc::sched_getscheduler(tid) }
}

struct Daemon {
    proxy: zbus::blocking::Proxy<'static>,
    max_priority: i32,
    max_rttime_us: u64,
}
impl Daemon {
    fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let bus = zbus::blocking::connection::Builder::system()?
            .method_timeout(CALL_TIMEOUT)
            .build()?;
        // Without the cache, whose first filling has no timeout.
        let proxy = zbus::blocking::proxy::Builder::<zbus::blocking::Proxy>::new(&bus)
            .destination("org.freedesktop.RealtimeKit1")?
            .path("/org/freedesktop/RealtimeKit1")?
            .interface("org.freedesktop.RealtimeKit1")?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?;
        let max_priority = proxy.get_property("MaxRealtimePriority")?;
        let max_rttime: i64 = proxy.get_property("RTTimeUSecMax")?;
        Ok(Self {
            proxy,
            max_priority,
            max_rttime_us: u64::try_from(max_rttime)?,
        })
    }
}

/// What [`Promoter`] needs from the system.
pub trait Scheduling {
    /// The DSP workers' thread ids, `None` when they cannot be found out.
    fn workers(&self) -> Option<Vec<i32>>;
    fn is_realtime(&self, tid: i32) -> bool;
    /// Takes `SCHED_FIFO` for a thread, which an `rtprio` limit allows.
    fn raise(&self, tid: i32, priority: i32) -> bool;
    /// Gets ready to ask RealtimeKit: connects, and limits the real-time CPU time.
    fn prepare(&mut self) -> Result<(), String>;
    /// Asks RealtimeKit for a thread. Returns the priority granted.
    fn grant(&self, tid: i32, priority: i32) -> Result<u32, String>;
    fn demote(&self, tid: i32);
}

/// This process's threads and RealtimeKit.
#[derive(Default)]
pub struct System {
    daemon: Option<Daemon>,
}
impl Scheduling for System {
    fn workers(&self) -> Option<Vec<i32>> {
        worker_threads(Path::new("/proc/self/task")).ok()
    }
    fn is_realtime(&self, tid: i32) -> bool {
        is_realtime(policy_of(tid))
    }
    fn raise(&self, tid: i32, priority: i32) -> bool {
        if !our_thread(tid) {
            return false;
        }
        let param = libc::sched_param {
            sched_priority: priority,
        };
        // SAFETY: a system call with a valid parameter pointer.
        unsafe { libc::sched_setscheduler(tid, libc::SCHED_FIFO | RESET_ON_FORK, &param) == 0 }
    }
    fn prepare(&mut self) -> Result<(), String> {
        if self.daemon.is_none() {
            self.daemon = Some(Daemon::connect().map_err(|error| error.to_string())?);
        }
        let max_rttime_us = self.daemon.as_ref().unwrap().max_rttime_us;
        limit_rttime(max_rttime_us).map_err(|error| error.to_string())
    }
    fn grant(&self, tid: i32, priority: i32) -> Result<u32, String> {
        let daemon = self.daemon.as_ref().ok_or("not connected")?;
        let priority = capped_priority(priority, daemon.max_priority);
        daemon
            .proxy
            .call_method("MakeThreadRealtime", &(tid as u64, priority))
            .map_err(|error| error.to_string())?;
        Ok(priority)
    }
    fn demote(&self, tid: i32) {
        demote(tid);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    /// Refused so many times, last at that time.
    Trying(u32, Option<Instant>),
    RealTime,
    /// Refused too often, or overran.
    Normal,
}

/// Keeps the callback and the DSP workers in a real-time class: all of them or none, because a
/// real-time callback that waits for a worker at normal priority waits for the whole desktop.
pub struct Promoter<S: Scheduling = System> {
    system: S,
    /// The present threads; the callback is the last.
    group: Vec<i32>,
    /// The workers, and the callback once it was asked for (a grant may come late). A callback
    /// that was real-time before is the sound server's: not ours to take it from.
    ours: Vec<i32>,
    state: State,
    /// The callback that overran: its stream stays at normal priority.
    overran: i32,
}
impl<S: Scheduling> Promoter<S> {
    pub fn new(system: S) -> Self {
        Self {
            system,
            group: Vec::new(),
            ours: Vec::new(),
            state: State::Trying(0, None),
            overran: 0,
        }
    }

    /// `audio` is the callback's thread id (0: not running yet); the DSP workers are found
    /// by name. Returns what to tell the user, if anything.
    pub fn promote(&mut self, audio: i32, priority: i32, now: Instant) -> Option<String> {
        let overran = OVERRAN.swap(0, SeqCst);
        if overran != 0 {
            // Again: a grant may have come after the handler passed that thread.
            self.demote_ours();
            self.overran = overran;
            if overran == audio {
                self.state = State::Normal;
                return Some(
                    "A real-time thread ran too long without a pause: normal scheduling until \
                     the audio restarts"
                        .into(),
                );
            }
        }
        if priority <= 0 || audio == 0 {
            self.group.clear();
            self.ours.clear();
            CALLBACK.store(0, SeqCst);
            register(&PROMOTED, &[]);
            return None;
        }
        if self.state != State::RealTime {
            // RealtimeKit may carry out a request after its timeout.
            self.demote_ours();
        }
        let mut threads = self.system.workers()?;
        threads.push(audio);
        if threads != self.group {
            let grown = threads.iter().any(|tid| !self.group.contains(tid));
            let asked = self.ours.contains(&audio);
            self.ours = threads.clone();
            if !asked {
                self.ours.pop();
            }
            self.group = threads;
            if audio == self.overran {
                self.state = State::Normal;
            } else if grown {
                self.state = State::Trying(0, None);
            }
            // Listed before the requests, so that the handler covers them from the start, and
            // with the threads that are real-time already: the CPU limit is the process's.
            CALLBACK.store(audio, SeqCst);
            if !register(&PROMOTED, &self.group) {
                self.demote_ours();
                self.state = State::Normal;
                return Some("Too many threads for real-time priority".into());
            }
        }
        let refusals = match self.state {
            State::RealTime => return None,
            State::Trying(refusals, last)
                if last.is_none_or(|at| now.saturating_duration_since(at) >= RETRY_AFTER) =>
            {
                refusals
            }
            _ => {
                // A new model's workers may be real-time from the start.
                self.demote_ours();
                return None;
            }
        };
        match self.promote_all(priority) {
            Ok(message) => {
                self.state = State::RealTime;
                message
            }
            Err(error) => {
                self.demote_ours();
                self.state = if refusals + 1 < ATTEMPTS {
                    State::Trying(refusals + 1, Some(now))
                } else {
                    State::Normal
                };
                (refusals == 0).then(|| format!("No real-time priority from RealtimeKit: {error}"))
            }
        }
    }

    fn demote_ours(&self) {
        for &tid in &self.ours {
            if self.system.is_realtime(tid) {
                self.system.demote(tid);
            }
        }
    }

    /// The workers first, the callback (the last) only once they all have it.
    fn promote_all(&mut self, priority: i32) -> Result<Option<String>, String> {
        // The player may have declined promotion after a failed guard. The keeper
        // must independently establish protection before either promotion path.
        guard_inherited_limit().map_err(|error| error.to_string())?;
        let mut missing = self.group.clone();
        missing.retain(|&tid| !self.system.is_realtime(tid));
        self.ours.extend(&missing);
        self.ours.sort_unstable();
        self.ours.dedup();
        missing.retain(|&tid| !self.system.raise(tid, priority));
        if missing.is_empty() {
            return Ok(None);
        }
        self.system.prepare()?;
        let mut granted = 0;
        for &tid in &missing {
            granted = self.system.grant(tid, priority)?;
            if OVERRAN.load(SeqCst) != 0 {
                // The next call reports it and keeps the stream normal.
                self.demote_ours();
                return Ok(None);
            }
        }
        Ok(Some(format!(
            "RealtimeKit: real-time priority {granted} for {} thread(s)",
            missing.len()
        )))
    }
}

/// Runs a [`Promoter`] on its own thread, so that no answer from D-Bus is waited for elsewhere.
pub struct Keeper {
    /// The callback's thread id and the priority wanted.
    target: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}
impl Keeper {
    pub fn start() -> std::io::Result<Self> {
        Self::with(Promoter::new(System::default()))
    }
    fn with(mut promoter: Promoter<impl Scheduling + Send + 'static>) -> std::io::Result<Self> {
        let keeper = Self {
            target: Arc::default(),
            stop: Arc::default(),
        };
        let (target, stop) = (keeper.target.clone(), keeper.stop.clone());
        std::thread::Builder::new()
            .name("rt-priority".into())
            .spawn(move || {
                while !stop.load(Relaxed) {
                    let target = target.load(Relaxed);
                    let (audio, priority) = ((target >> 32) as i32, target as i32);
                    if let Some(message) = promoter.promote(audio, priority, Instant::now()) {
                        eprintln!("{message}");
                    }
                    std::thread::sleep(POLL);
                }
            })?;
        Ok(keeper)
    }
    /// The stream now playing: its callback's thread (0: not running yet) and the priority
    /// wanted (0: none). Never waits.
    pub fn watch(&self, audio: i32, priority: i32) {
        let target = u64::from(audio as u32) << 32 | u64::from(priority as u32);
        self.target.store(target, Relaxed);
    }
}
impl Drop for Keeper {
    /// Does not wait for the thread, which RealtimeKit may be keeping.
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_stays_within_the_daemons_maximum() {
        assert_eq!(capped_priority(70, 20), 20);
        assert_eq!(capped_priority(10, 20), 10);
        assert_eq!(capped_priority(70, 0), 1);
    }

    #[test]
    fn rttime_limits_stay_within_the_daemon_and_the_process() {
        let unlimited = u64::MAX;
        assert_eq!(
            rttime_limits((unlimited, unlimited), 200_000),
            (150_000, 200_000)
        );
        assert_eq!(
            rttime_limits((unlimited, unlimited), 1_000_000),
            (150_000, 200_000)
        );
        assert_eq!(
            rttime_limits((unlimited, 100_000), 200_000),
            (75_000, 100_000)
        );
        assert_eq!(
            rttime_limits((10_000, unlimited), 200_000),
            (10_000, 200_000)
        );
        // After a SIGXCPU the kernel has raised the soft limit past the hard one.
        assert_eq!(
            rttime_limits((1_150_000, 200_000), 200_000),
            (150_000, 200_000)
        );
    }

    #[test]
    fn realtime_classes_are_recognised_with_reset_on_fork() {
        assert!(is_realtime(libc::SCHED_FIFO));
        assert!(is_realtime(libc::SCHED_RR | 0x4000_0000));
        assert!(!is_realtime(libc::SCHED_OTHER));
        assert!(!is_realtime(-1));
    }

    #[test]
    fn only_the_dsp_workers_are_picked_by_name() {
        let dir = std::env::temp_dir().join(format!("instruments-rtkit-{}", std::process::id()));
        for (tid, name) in [
            ("11", "dsp-worker-1\n"),
            ("12", "pw_out\n"),
            ("13", "dsp-worker-2\n"),
        ] {
            fs::create_dir_all(dir.join(tid)).unwrap();
            fs::write(dir.join(tid).join("comm"), name).unwrap();
        }
        let mut found = worker_threads(&dir).unwrap();
        found.sort();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, [11, 13]);
        assert!(worker_threads(&dir).is_err(), "no answer is not no workers");
    }

    /// A thread that `RESET_ON_FORK` marks, as RealtimeKit does, still falls back, and the
    /// handler leaves `errno` alone. `SCHED_BATCH` stands in for a real-time class, which needs
    /// a privilege.
    #[test]
    fn the_overrun_handler_demotes_threads_marked_reset_on_fork() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let (tell, told) = std::sync::mpsc::channel();
        let (end, ended) = std::sync::mpsc::channel::<()>();
        let mark = || {
            let param = libc::sched_param { sched_priority: 0 };
            // SAFETY: the calling thread, a valid parameter.
            let marked =
                unsafe { libc::sched_setscheduler(0, libc::SCHED_BATCH | RESET_ON_FORK, &param) };
            assert_eq!(marked, 0);
            crate::priority::current_tid()
        };
        let listed = std::thread::spawn(move || {
            tell.send(mark()).unwrap();
            let _ = ended.recv();
        });
        let tid = told.recv().unwrap();
        // The second id has no thread, so that the handler meets an error.
        assert!(register(&PROMOTED, &[tid, i32::MAX]));
        CALLBACK.store(tid, SeqCst);
        // The thread that gets the signal is not listed.
        let (own, errno) = std::thread::spawn(move || {
            let own = mark();
            // SAFETY: this thread's errno.
            unsafe { *libc::__errno_location() = libc::EAGAIN };
            overrun(libc::SIGXCPU);
            // SAFETY: as above.
            let errno = unsafe { *libc::__errno_location() };
            (policy_of(own), errno)
        })
        .join()
        .unwrap();
        let policy = policy_of(tid);
        drop(end);
        listed.join().unwrap();
        clear();
        assert_eq!(OVERRAN.swap(0, SeqCst), tid);
        assert_eq!(policy, libc::SCHED_OTHER | RESET_ON_FORK);
        assert_eq!(own, libc::SCHED_OTHER | RESET_ON_FORK);
        assert_eq!(errno, libc::EAGAIN);
    }

    #[test]
    fn registering_keeps_exactly_the_present_threads() {
        let slots: [AtomicI32; 3] = Default::default();
        let held = || {
            let mut held: Vec<_> = slots.iter().map(|slot| slot.load(Relaxed)).collect();
            held.sort();
            held
        };
        assert!(register(&slots, &[5, 6]));
        assert!(register(&slots, &[6, 7, 8]));
        assert_eq!(held(), [6, 7, 8]);
        assert!(!register(&slots, &[6, 7, 8, 9]));
        assert!(register(&slots, &[8]));
        assert_eq!(held(), [0, 0, 8]);
    }

    /// The tests that touch `PROMOTED` and `OVERRAN` take turns.
    static STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn clear() {
        register(&PROMOTED, &[]);
        CALLBACK.store(0, SeqCst);
    }

    #[derive(Default)]
    struct Fake {
        workers: Option<Vec<i32>>,
        realtime: std::cell::RefCell<Vec<i32>>,
        asked: std::cell::RefCell<Vec<i32>>,
        refuse: Vec<i32>,
        /// The grant of this thread meets an overrun.
        overrun_at: i32,
        rtprio_limit: bool,
        unprepared: bool,
        prepared: u32,
    }
    impl Fake {
        fn is(&self, realtime: &[i32]) -> bool {
            let mut have = self.realtime.borrow().clone();
            have.sort();
            have == realtime
        }
    }
    impl Scheduling for Fake {
        fn workers(&self) -> Option<Vec<i32>> {
            self.workers.clone()
        }
        fn is_realtime(&self, tid: i32) -> bool {
            self.realtime.borrow().contains(&tid)
        }
        fn raise(&self, tid: i32, _: i32) -> bool {
            if self.rtprio_limit {
                self.realtime.borrow_mut().push(tid);
            }
            self.rtprio_limit
        }
        fn prepare(&mut self) -> Result<(), String> {
            self.prepared += 1;
            if self.unprepared {
                return Err("no daemon".into());
            }
            Ok(())
        }
        fn grant(&self, tid: i32, priority: i32) -> Result<u32, String> {
            self.asked.borrow_mut().push(tid);
            if self.refuse.contains(&tid) {
                return Err("refused".into());
            }
            self.realtime.borrow_mut().push(tid);
            if tid == self.overrun_at {
                OVERRAN.store(CALLBACK.load(SeqCst), SeqCst);
            }
            Ok(priority as u32)
        }
        fn demote(&self, tid: i32) {
            self.realtime.borrow_mut().retain(|&t| t != tid);
        }
    }

    fn promoter(workers: &[i32], refuse: &[i32]) -> Promoter<Fake> {
        Promoter::new(Fake {
            workers: Some(workers.to_vec()),
            refuse: refuse.to_vec(),
            ..Fake::default()
        })
    }

    #[test]
    fn workers_come_before_the_callback_and_ended_ones_are_forgotten() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let listed = |tid| PROMOTED.iter().any(|slot| slot.load(SeqCst) == tid);
        let mut p = promoter(&[11, 12], &[]);
        assert!(p.promote(0, 20, now).is_none());
        assert!(p.promote(10, 0, now).is_none());
        assert!(p.promote(10, 20, now).unwrap().contains("3 thread(s)"));
        assert_eq!(*p.system.asked.borrow(), [11, 12, 10]);
        assert!(p.promote(10, 20, now).is_none());
        // A switched-in model brings its own workers, and the old ones end.
        p.system.workers = Some(vec![11, 12, 21]);
        assert!(p.promote(10, 20, now).unwrap().contains("1 thread(s)"));
        p.system.workers = Some(vec![21]);
        assert!(p.promote(10, 20, now).is_none());
        assert_eq!(p.system.asked.borrow().len(), 4);
        assert!(!listed(11) && !listed(12) && listed(21) && listed(10));
        // A failed look changes nothing; no priority wanted forgets all.
        p.system.workers = None;
        assert!(p.promote(10, 20, now).is_none());
        assert!(listed(21));
        assert!(p.promote(10, 0, now).is_none());
        assert!(!listed(21) && !listed(10));
        // Not knowing the workers, the callback is not promoted alone.
        let mut p = promoter(&[], &[]);
        p.system.workers = None;
        assert!(p.promote(10, 20, now).is_none());
        assert!(p.system.is(&[]));
        clear();
    }

    #[test]
    fn a_refused_worker_keeps_the_callback_normal_and_is_tried_again() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut p = promoter(&[11, 12], &[12]);
        assert!(p.promote(10, 20, start).unwrap().contains("refused"));
        assert!(p.system.is(&[]));
        assert!(!p.system.asked.borrow().contains(&10));
        assert!(p.promote(10, 20, after(1)).is_none());
        assert_eq!(p.system.asked.borrow().len(), 2);
        p.system.refuse.clear();
        assert!(p.promote(10, 20, after(6)).unwrap().contains("3 thread(s)"));
        // A new model's worker is refused: the callback does not stay real-time alone.
        p.system.workers = Some(vec![21]);
        p.system.refuse = vec![21];
        p.system.realtime.borrow_mut().retain(|&tid| tid == 10);
        for attempt in 0..10 {
            p.promote(10, 20, after(20 + 6 * attempt));
        }
        assert!(p.system.is(&[]));
        let asked = |p: &Promoter<Fake>, tid| {
            let asked = p.system.asked.borrow();
            asked.iter().filter(|&&t| t == tid).count()
        };
        assert_eq!(asked(&p, 21), 3);
        // The next model starts afresh, and so does a daemon that was not there.
        p.system.workers = Some(vec![31]);
        p.system.refuse.clear();
        p.system.unprepared = true;
        assert!(p.promote(10, 20, after(100)).unwrap().contains("no daemon"));
        p.system.unprepared = false;
        assert!(p.promote(10, 20, after(106)).is_some());
        assert!(p.system.is(&[10, 31]));
        clear();
    }

    /// A request that timed out may still be carried out after the group fell back.
    #[test]
    fn a_late_grant_is_taken_back() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let start = Instant::now();
        let mut p = promoter(&[11], &[10]);
        for attempt in 0..4 {
            p.promote(10, 20, start + Duration::from_secs(6 * attempt));
            p.system.realtime.borrow_mut().push(10);
            p.promote(10, 20, start + Duration::from_secs(6 * attempt + 1));
            assert!(p.system.is(&[]), "attempt {attempt}");
        }
        // Also while the threads cannot be listed.
        p.system.workers = None;
        p.system.realtime.borrow_mut().push(10);
        p.promote(10, 20, start + Duration::from_secs(60));
        assert!(p.system.is(&[]));
        clear();
    }

    #[test]
    fn a_sound_servers_own_priority_is_left_alone() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let mut p = promoter(&[11], &[11]);
        p.system.realtime.borrow_mut().push(10);
        assert!(p.promote(10, 20, Instant::now()).is_some());
        assert!(p.system.is(&[10]));
        clear();
    }

    #[test]
    fn an_rtprio_limit_raises_directly_and_known_real_time_threads_are_listed() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let mut p = promoter(&[11], &[]);
        p.system.rtprio_limit = true;
        assert!(p.promote(10, 70, now).is_none());
        assert!(p.system.is(&[10, 11]));
        assert_eq!((p.system.prepared, p.system.asked.borrow().len()), (0, 0));
        // Workers that are real-time already share the process's limit and need the fallback.
        let mut p = promoter(&[11], &[]);
        p.system.realtime.borrow_mut().push(11);
        assert!(p.promote(10, 70, now).is_some());
        assert_eq!(*p.system.asked.borrow(), [10]);
        assert!(PROMOTED.iter().any(|slot| slot.load(SeqCst) == 11));
        clear();
    }

    #[test]
    fn after_an_overrun_only_a_new_stream_is_promoted() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let mut p = promoter(&[11], &[]);
        p.promote(10, 20, now);
        // The threads stay real-time here, as after a grant the handler missed.
        OVERRAN.store(10, SeqCst);
        assert!(p.promote(10, 20, now).unwrap().contains("too long"));
        assert!(p.system.is(&[]));
        // With an `rtprio` limit the loader makes a new model's workers real-time itself.
        p.system.workers = Some(vec![21]);
        p.system.realtime.borrow_mut().push(21);
        assert!(p.promote(10, 20, now).is_none());
        assert!(p.system.is(&[]));
        assert!(p.promote(30, 20, now).is_some());
        assert!(p.system.is(&[21, 30]));
        // An overrun seen only after the stream was rebuilt belongs to the old one.
        OVERRAN.store(30, SeqCst);
        p.system.workers = Some(vec![41]);
        assert!(p.promote(40, 20, now).unwrap().contains("2 thread(s)"));
        assert!(p.system.is_realtime(40) && p.system.is_realtime(41));
        clear();
    }

    #[test]
    fn an_overrun_between_two_grants_stops_and_demotes() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let mut p = promoter(&[11, 12], &[]);
        p.system.overrun_at = 11;
        assert!(p.promote(10, 20, now).is_none());
        assert_eq!(*p.system.asked.borrow(), [11]);
        assert!(p.system.is(&[]));
        assert!(p.promote(10, 20, now).unwrap().contains("too long"));
        assert!(p.promote(10, 20, now).is_none());
        assert!(p.system.is(&[]));
        clear();
    }

    /// Neither naming a new stream nor closing the app waits for a daemon that hangs.
    #[test]
    fn a_hanging_daemon_blocks_nobody() {
        struct Hanging(std::sync::mpsc::Sender<()>);
        impl Scheduling for Hanging {
            fn workers(&self) -> Option<Vec<i32>> {
                Some(Vec::new())
            }
            fn is_realtime(&self, _: i32) -> bool {
                false
            }
            fn raise(&self, _: i32, _: i32) -> bool {
                false
            }
            fn prepare(&mut self) -> Result<(), String> {
                self.0.send(()).unwrap();
                loop {
                    std::thread::park();
                }
            }
            fn grant(&self, _: i32, _: i32) -> Result<u32, String> {
                unreachable!()
            }
            fn demote(&self, _: i32) {}
        }
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let (tell, told) = std::sync::mpsc::channel();
        let keeper = Keeper::with(Promoter::new(Hanging(tell))).unwrap();
        keeper.watch(i32::MAX, 20);
        told.recv_timeout(Duration::from_secs(10)).unwrap();
        let start = Instant::now();
        keeper.watch(i32::MAX - 1, 20);
        drop(keeper);
        assert!(start.elapsed() < Duration::from_secs(1));
        clear();
    }

    /// The real thing: RealtimeKit's grant, then overruns. Without a working fallback the
    /// kernel kills the test. Holds a core for some seconds, partly at real-time priority.
    #[test]
    #[ignore = "needs RealtimeKit and real-time priority; run on a desktop"]
    fn overruns_survive_with_realtimekit() {
        let _state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let mut p = Promoter::new(System::default());
        p.system.prepare().unwrap();
        for round in 0..4 {
            let tid = Arc::new(AtomicI32::new(0));
            let (go, wait) = std::sync::mpsc::channel::<()>();
            let own = tid.clone();
            let audio = std::thread::spawn(move || {
                own.store(crate::priority::current_tid(), Relaxed);
                wait.recv().unwrap();
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(500) {
                    std::hint::spin_loop();
                }
            });
            while tid.load(Relaxed) == 0 {
                std::thread::yield_now();
            }
            let tid = tid.load(Relaxed);
            // Every other round the thread is real-time without being listed, and nothing but
            // the handler has set the limit since the last overrun.
            let listed = round % 2 == 0;
            if listed {
                p.promote(tid, 5, Instant::now());
            } else {
                p.system.grant(tid, 5).unwrap();
            }
            assert!(is_realtime(policy_of(tid)), "round {round}");
            go.send(()).unwrap();
            audio.join().unwrap();
            assert_eq!(rttime().unwrap(), (RTTIME_SOFT_US, RTTIME_HARD_US));
            if listed {
                let message = p.promote(tid, 5, Instant::now()).unwrap();
                assert!(message.contains("too long"), "round {round}: {message}");
            } else {
                assert_ne!(OVERRAN.swap(0, SeqCst), 0);
            }
        }
        clear();
    }

    /// An inherited limit gets the handler before any thread takes real time. In a process of
    /// its own, because a lowered limit cannot be raised again.
    #[test]
    fn an_inherited_limit_is_guarded() {
        const CHILD: &str = "INSTRUMENTS_TEST_INHERITED_LIMIT";
        if std::env::var_os(CHILD).is_none() {
            let name = "rtkit::tests::an_inherited_limit_is_guarded";
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(child.success());
            return;
        }
        // Below what a desktop's own programs may have set already (200 ms on the PC).
        assert!(set_rttime((60_000, 90_000)));
        // As the player does it, before its first real-time thread.
        crate::priority::guard_realtime().unwrap();
        // SAFETY: the handler is installed; without it this ends the process.
        unsafe { libc::raise(libc::SIGXCPU) };
        assert_eq!(OVERRAN.swap(0, SeqCst), 1);
        assert_eq!(rttime().unwrap(), (60_000, 90_000));
        // A zero hard limit leaves no time for the overrun handler.
        assert!(set_rttime((0, 0)));
        assert!(guard_inherited_limit().is_err());
        let mut promoter = Promoter::new(System::default());
        promoter.group.push(crate::priority::current_tid());
        assert!(promoter.promote_all(1).unwrap_err().contains("CPU limit"));
        assert!(promoter.ours.is_empty());
    }

    #[test]
    fn only_live_threads_of_this_process_are_eligible() {
        assert!(our_thread(crate::priority::current_tid()));
        assert!(!our_thread(0));
        assert!(!our_thread(-1));
        let mut child = std::process::Command::new("sleep")
            .arg("10")
            .spawn()
            .unwrap();
        let foreign = our_thread(child.id() as i32);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!foreign);
    }
}
