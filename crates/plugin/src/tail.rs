//! Aliasing-safe CLAP `tail` extension returning an infinite tail (T-119, review H1).
//!
//! `clap_plugin_tail::get` is specified as `[main-thread,audio-thread]`, and `clap-wrapper`
//! calls it from the VST3 host thread while `process` runs. `clack-extensions 0.2.0`'s
//! `PluginTail` trampoline borrows `&AudioProcessor` via `NonNull::as_ref()` while `process`
//! holds `&mut AudioProcessor`, creating overlapping shared and mutable references.
//!
//! Because this plugin always reports an infinite tail (and relies on `ProcessStatus::Sleep`
//! to signal silence), this implementation returns `i32::MAX as u32` directly without
//! dereferencing `plugin` or borrowing the audio processor. It is therefore sound to call
//! concurrently from any thread and before `activate`.

use std::ffi::CStr;

use clack_plugin::extensions::prelude::*;
use clap_sys::ext::tail::{CLAP_EXT_TAIL, clap_plugin_tail};

#[derive(Copy, Clone)]
pub(crate) struct ConstantInfiniteTail(
    #[allow(dead_code)] RawExtension<PluginExtensionSide, clap_plugin_tail>,
);

// SAFETY: `CLAP_EXT_TAIL` is the official CLAP identifier for `clap_plugin_tail`.
unsafe impl Extension for ConstantInfiniteTail {
    const IDENTIFIERS: &[&CStr] = &[CLAP_EXT_TAIL];
    type ExtensionSide = PluginExtensionSide;

    #[inline]
    unsafe fn from_raw(raw: RawExtension<Self::ExtensionSide>) -> Self {
        // SAFETY: caller guarantees `raw` points to a `clap_plugin_tail`.
        Self(unsafe { raw.cast() })
    }
}

// SAFETY: `clap_plugin_tail` is `#[repr(C)]` and matches the CLAP ABI for `CLAP_EXT_TAIL`.
unsafe impl<P: Plugin> ExtensionImplementation<P> for ConstantInfiniteTail {
    const IMPLEMENTATION: RawExtensionImplementation =
        RawExtensionImplementation::new(&clap_plugin_tail {
            get: Some(get_infinite_tail),
        });
}

/// Returns `i32::MAX as u32`, which CLAP defines as an infinite tail (matching
/// `clack_extensions::tail::TailLength::Infinite` and `clap-wrapper`'s `kInfiniteTail` check).
/// Never dereferences `plugin`, so concurrent calls from any thread (or before activation) are
/// sound.
unsafe extern "C" fn get_infinite_tail(_plugin: *const clap_plugin) -> u32 {
    i32::MAX as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[test]
    fn tail_callback_is_constant_without_dereferencing_plugin() {
        let raw = <ConstantInfiniteTail as ExtensionImplementation<
            crate::InstrumentPlugin<instruments_piano::Piano>,
        >>::IMPLEMENTATION
            .as_ptr()
            .as_ptr() as *const clap_plugin_tail;
        // SAFETY: `IMPLEMENTATION` points to a `'static` `clap_plugin_tail` struct.
        let get = unsafe { (*raw).get.expect("tail.get callback") };
        // Works without an active processor (even with a null plugin pointer).
        // SAFETY: `get_infinite_tail` never dereferences its argument.
        assert_eq!(unsafe { get(std::ptr::null()) }, i32::MAX as u32);

        // Concurrent queries from multiple threads synchronize via a barrier (no timing sleeps).
        let barrier = Arc::new(Barrier::new(2));
        let b = Arc::clone(&barrier);
        let reader = std::thread::spawn(move || {
            b.wait();
            for _ in 0..10_000 {
                // SAFETY: `get_infinite_tail` never dereferences its argument.
                assert_eq!(unsafe { get(std::ptr::null()) }, i32::MAX as u32);
            }
        });
        barrier.wait();
        for _ in 0..10_000 {
            // SAFETY: `get_infinite_tail` never dereferences its argument.
            assert_eq!(unsafe { get(std::ptr::null()) }, i32::MAX as u32);
        }
        reader.join().unwrap();
    }
}
