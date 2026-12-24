//! OS thread scheduling and termination signals.
use std::sync::atomic::{AtomicBool, Ordering};
pub static STOP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
pub fn install_signals() -> std::io::Result<()> {
    extern "C" fn stop(_: libc::c_int) {
        STOP.store(true, Ordering::Relaxed);
    }
    for signal in [libc::SIGINT, libc::SIGTERM] {
        // SAFETY: the handler has C ABI, lives for the process and sets one atomic.
        if unsafe { libc::signal(signal, stop as *const () as libc::sighandler_t) } == libc::SIG_ERR
        {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}
#[cfg(not(unix))]
pub fn install_signals() -> std::io::Result<()> {
    Ok(())
}

/// The calling thread's id, for [`crate::rtkit`]; 0 where it is not used. Safe to call on the
/// audio thread.
pub fn current_tid() -> i32 {
    #[cfg(target_os = "linux")]
    // SAFETY: gettid takes nothing and cannot fail.
    return unsafe { libc::gettid() };
    #[cfg(not(target_os = "linux"))]
    0
}

/// To be called off the audio thread before any thread is raised: see
/// [`crate::rtkit::guard_inherited_limit`].
pub fn guard_realtime() -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    crate::rtkit::guard_inherited_limit()?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub struct Policy(i32, libc::sched_param);
#[cfg(not(target_os = "linux"))]
pub struct Policy;

#[cfg(target_os = "linux")]
impl Policy {
    pub fn raise(priority: i32) -> Option<Self> {
        let mut old = libc::sched_param { sched_priority: 0 };
        // SAFETY: pid 0 is the calling thread, both parameter pointers are valid.
        unsafe {
            let policy = libc::sched_getscheduler(0);
            if policy < 0 || libc::sched_getparam(0, &mut old) != 0 {
                return None;
            }
            let param = libc::sched_param {
                sched_priority: priority,
            };
            (libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) == 0)
                .then_some(Self(policy, old))
        }
    }
    pub fn restore(self) -> std::io::Result<()> {
        // SAFETY: the saved policy/parameter describe this same thread.
        if unsafe { libc::sched_setscheduler(0, self.0, &self.1) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
}
#[cfg(not(target_os = "linux"))]
impl Policy {
    pub fn raise(_: i32) -> Option<Self> {
        Some(Self)
    }
    pub fn restore(self) -> std::io::Result<()> {
        Ok(())
    }
}
