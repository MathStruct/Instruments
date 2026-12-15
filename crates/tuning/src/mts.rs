//! MTS-ESP client (T-049 D2): a Rust port of the parts of ODDSound's `libMTSClient.cpp`
//! (<https://github.com/ODDSound/MTS-ESP>, 0BSD) that a channel-agnostic instrument needs.
//!
//! libMTS is loaded once per process from ODDSound's fixed location; without it every client
//! reports *no master*. A master writes the 128 note frequencies into memory that libMTS shares
//! with its clients, at any time; a client reads them as often as it likes. Single tuning table
//! only: no multi-channel tables, no MTS SysEx (T-049 D1).
//!
//! Every method of [`MtsClient`] except [`MtsClient::scale_name`] is real-time safe: no
//! allocation, no lock, a few function calls into libMTS and plain memory reads.
//!
//! A bare WASM page cannot load a shared library (T-027): there the stub client reports *no
//! master*, the same state as a machine without libMTS installed.

/// MIDI notes in the tuning table.
pub const NOTES: usize = 128;

/// The dynamic-loading implementation, where `dlopen` exists.
#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::ffi::{CStr, c_char};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, OnceLock};

    use libloading::Library;

    use super::NOTES;

    /// "No channel" for libMTS: the single tuning table (T-049 D1).
    const NO_CHANNEL: i8 = -1;

    type VoidFn = unsafe extern "C" fn();
    type BoolFn = unsafe extern "C" fn() -> bool;
    type FilterFn = unsafe extern "C" fn(c_char, i8) -> bool;
    type TableFn = unsafe extern "C" fn() -> *const f64;
    type NameFn = unsafe extern "C" fn() -> *const c_char;

    /// The loaded libMTS with the client functions it exports. Any of them may be missing (older
    /// libraries); a missing one behaves as in ODDSound's client.
    #[derive(Debug)]
    pub struct LibMts {
        register: Option<VoidFn>,
        deregister: Option<VoidFn>,
        has_master: Option<BoolFn>,
        should_filter: Option<FilterFn>,
        scale_name: Option<NameFn>,
        /// 128 frequencies in memory owned by libMTS, valid while `_library` is loaded.
        table: *const f64,
        _library: Library,
    }

    // SAFETY: libMTS's client functions are called from every thread of a host (ODDSound's client
    // keeps the same pointers in a process-wide global); the table is read-only for clients.
    unsafe impl Send for LibMts {}
    unsafe impl Sync for LibMts {}

    impl LibMts {
        /// Where ODDSound's installers put libMTS (`libMTSClient.cpp`, `load_lib`).
        pub fn default_paths() -> Vec<PathBuf> {
            if cfg!(windows) {
                std::env::var_os("CommonProgramFiles")
                    .map(|dir| PathBuf::from(dir).join("MTS-ESP").join("LIBMTS.dll"))
                    .into_iter()
                    .collect()
            } else {
                vec![
                    PathBuf::from("/Library/Application Support/MTS-ESP/libMTS.dylib"),
                    PathBuf::from("/usr/local/lib/libMTS.so"),
                ]
            }
        }

        /// The process-wide libMTS from [`Self::default_paths`], loaded on first use. `None` if it
        /// is not installed. Call off the audio thread the first time (it may load a library).
        pub fn system() -> Option<Arc<Self>> {
            static SYSTEM: OnceLock<Option<Arc<LibMts>>> = OnceLock::new();
            SYSTEM
                .get_or_init(|| {
                    Self::default_paths()
                        .iter()
                        .find(|path| path.exists())
                        .and_then(|path| Self::open(path).ok())
                        .map(Arc::new)
                })
                .clone()
        }

        /// Loads libMTS from `path`.
        pub fn open(path: &Path) -> Result<Self, libloading::Error> {
            // SAFETY: libMTS has no initialisers beyond its own globals (as in ODDSound's client).
            let library = unsafe { Library::new(path) }?;
            // SAFETY: the symbol types are those of ODDSound's client (`libMTSClient.cpp`).
            unsafe {
                let register = symbol::<VoidFn>(&library, b"MTS_RegisterClient\0");
                let deregister = symbol::<VoidFn>(&library, b"MTS_DeregisterClient\0");
                let has_master = symbol::<BoolFn>(&library, b"MTS_HasMaster\0");
                let should_filter = symbol::<FilterFn>(&library, b"MTS_ShouldFilterNote\0");
                let scale_name = symbol::<NameFn>(&library, b"MTS_GetScaleName\0");
                let table = symbol::<TableFn>(&library, b"MTS_GetTuningTable\0")
                    .map_or(std::ptr::null(), |get| get());
                Ok(Self {
                    register,
                    deregister,
                    has_master,
                    should_filter,
                    scale_name,
                    table,
                    _library: library,
                })
            }
        }

        fn online(&self) -> bool {
            // SAFETY: a libMTS function without arguments.
            !self.table.is_null() && self.has_master.is_some_and(|f| unsafe { f() })
        }
    }

    /// # Safety
    /// `T` must be the symbol's real type.
    unsafe fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Option<T> {
        // SAFETY: forwarded to the caller.
        unsafe { library.get::<T>(name).ok().map(|s| *s) }
    }

    /// One registered client per plugin instance (deregistered on drop).
    #[derive(Debug)]
    pub struct MtsClient {
        lib: Option<Arc<LibMts>>,
    }

    impl MtsClient {
        /// A client of the installed libMTS, or a client that never has a master when none is
        /// installed. Call off the audio thread.
        pub fn new() -> Self {
            Self::with_library(LibMts::system())
        }

        /// A client of a given library (`None`: never a master).
        pub fn with_library(lib: Option<Arc<LibMts>>) -> Self {
            if let Some(register) = lib.as_ref().and_then(|lib| lib.register) {
                // SAFETY: a libMTS function without arguments.
                unsafe { register() };
            }
            Self { lib }
        }

        /// Whether libMTS was found.
        pub fn is_loaded(&self) -> bool {
            self.lib.is_some()
        }

        /// Whether a master is connected.
        pub fn has_master(&self) -> bool {
            self.lib.as_ref().is_some_and(|lib| lib.online())
        }

        /// Copies the master's frequency of every MIDI note into `out`; `false` (and `out`
        /// untouched) without a master.
        pub fn note_frequencies(&self, out: &mut [f64; NOTES]) -> bool {
            let Some(lib) = self.lib.as_ref().filter(|lib| lib.online()) else {
                return false;
            };
            for (note, hz) in out.iter_mut().enumerate() {
                // SAFETY: `table` points to 128 doubles in libMTS's memory, alive while the
                // library is loaded (held by `lib`). The master writes them concurrently, as in
                // ODDSound's client; a volatile read sees some complete value of each double.
                *hz = unsafe { lib.table.add(note).read_volatile() };
            }
            true
        }

        /// Whether the master's keyboard map leaves `note` unmapped (it should not be played).
        pub fn should_filter_note(&self, note: u8) -> bool {
            let Some(lib) = self.lib.as_ref().filter(|lib| lib.online()) else {
                return false;
            };
            // SAFETY: the signature of `MTS_ShouldFilterNote(char, signed char)`.
            lib.should_filter
                .is_some_and(|f| unsafe { f((note & 127) as c_char, NO_CHANNEL) })
        }

        /// The master's scale name. Allocates.
        pub fn scale_name(&self) -> Option<String> {
            let lib = self.lib.as_ref().filter(|lib| lib.online())?;
            // SAFETY: libMTS returns a NUL-terminated string it owns, or null.
            let name = unsafe { lib.scale_name?() };
            (!name.is_null()).then(|| {
                unsafe { CStr::from_ptr(name) }
                    .to_string_lossy()
                    .into_owned()
            })
        }
    }

    impl Default for MtsClient {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Drop for MtsClient {
        fn drop(&mut self) {
            if let Some(deregister) = self.lib.as_ref().and_then(|lib| lib.deregister) {
                // SAFETY: a libMTS function without arguments, paired with the registration.
                unsafe { deregister() };
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use std::path::Path;

        use super::*;

        #[test]
        fn without_libmts_there_is_never_a_master() {
            let client = MtsClient::with_library(None);
            assert!(!client.is_loaded());
            assert!(!client.has_master());
            let mut table = [1.0; NOTES];
            assert!(!client.note_frequencies(&mut table));
            assert_eq!(table, [1.0; NOTES]);
            assert!(!client.should_filter_note(60));
            assert_eq!(client.scale_name(), None);
        }

        #[test]
        fn a_missing_library_is_an_error() {
            assert!(LibMts::open(Path::new("/nonexistent/libMTS.so")).is_err());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{LibMts, MtsClient};

/// The browser's stand-in (T-027): no dynamic loading, so exactly the state of a machine
/// without libMTS. Zero `unsafe`.
#[cfg(target_arch = "wasm32")]
mod web {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::NOTES;

    #[derive(Debug)]
    pub struct LibMts {
        _unconstructible: (),
    }

    impl LibMts {
        /// ODDSound's fixed locations, none of which exist in a browser.
        pub fn default_paths() -> Vec<PathBuf> {
            Vec::new()
        }

        /// No library can be loaded.
        pub fn system() -> Option<Arc<Self>> {
            None
        }
    }

    /// A client that never has a master.
    #[derive(Debug, Default)]
    pub struct MtsClient;

    impl MtsClient {
        pub fn new() -> Self {
            Self
        }

        pub fn with_library(_lib: Option<Arc<LibMts>>) -> Self {
            Self
        }

        /// Always `false`: no library can be loaded.
        pub fn is_loaded(&self) -> bool {
            false
        }

        /// Always `false`.
        pub fn has_master(&self) -> bool {
            false
        }

        /// Always `false` (and `out` untouched).
        pub fn note_frequencies(&self, _out: &mut [f64; NOTES]) -> bool {
            false
        }

        /// Always `false`.
        pub fn should_filter_note(&self, _note: u8) -> bool {
            false
        }

        /// Always `None`.
        pub fn scale_name(&self) -> Option<String> {
            None
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::{LibMts, MtsClient};
