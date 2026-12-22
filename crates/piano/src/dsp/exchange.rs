//! Coefficient requests and exchange between the piano engine and its worker.

use std::fmt::Debug;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, PushError, RingBuffer};

use super::coeffs::Settings;
use super::edits::{NoteEdits, StringEdits};
use super::quality::*;
use super::tuning::KeyTargets;
use instruments_tuning::MtsClient;
use instruments_tuning::mts::NOTES;

const POLL_INTERVAL: Duration = Duration::from_millis(5);
/// A key whose external target moved by less than this keeps its coefficients (T-049 D3).
const RETUNE_CENTS: f64 = 0.01;

/// A tuning that can change at any moment, such as an MTS-ESP master (T-049). The worker reads
/// it at every poll; the audio thread asks it only whether a note is to be played.
pub trait ExternalTuning: Send + Sync + Debug {
    /// Writes the frequency of every MIDI note; `false` while the source is inactive.
    fn note_frequencies(&self, out: &mut [f64; NOTES]) -> bool;
    /// Whether a note is unmapped and must not sound. Real-time safe.
    fn should_filter_note(&self, note: u8) -> bool;
    /// Whether the source is active (an MTS-ESP master is connected). Real-time safe.
    fn has_master(&self) -> bool;
    /// The active tuning's name, for display. Allocates.
    fn scale_name(&self) -> Option<String>;
}

impl ExternalTuning for MtsClient {
    fn note_frequencies(&self, out: &mut [f64; NOTES]) -> bool {
        MtsClient::note_frequencies(self, out)
    }

    fn should_filter_note(&self, note: u8) -> bool {
        MtsClient::should_filter_note(self, note)
    }

    fn has_master(&self) -> bool {
        MtsClient::has_master(self)
    }

    fn scale_name(&self) -> Option<String> {
        MtsClient::scale_name(self)
    }
}

/// A shared mailbox for recompute requests. Each control can be written independently by any
/// thread. The worker samples the latest values when the generation advances.
#[derive(Debug)]
pub struct SettingsRequests {
    offline: AtomicBool,
    worker_progress: Mutex<Vec<Option<usize>>>,
    wake: std::sync::Condvar,
    quality_level: AtomicUsize,
    partial_fmax_hz: AtomicU32,
    cull_db: AtomicU32,
    separate_string_partials: AtomicUsize,
    second_polarisation_partials: AtomicUsize,
    sympathetic_partials: AtomicUsize,
    sympathetic_fmax_hz: AtomicU32,
    sympathetic_rate: AtomicUsize,
    phantom_max_key: AtomicUsize,
    engine_rate_cap: AtomicUsize,
    adaptive_quality: AtomicBool,
    sustain: AtomicU32,
    a4_hz: AtomicU32,
    tuning: AtomicUsize,
    stretch: AtomicU32,
    temperament: AtomicUsize,
    root: AtomicUsize,
    mts: AtomicBool,
    brightness: AtomicU32,
    release: AtomicU32,
    contact: AtomicU32,
    generation: AtomicUsize,
    /// Set once, by the plugin, before activation.
    external: OnceLock<Arc<dyn ExternalTuning>>,
    /// The loaded Scala tuning. Main thread and worker only.
    scala: Mutex<Option<KeyTargets>>,
    /// The per-note edits (T-047 D4). Main thread, editor and worker only.
    edits: Mutex<NoteEdits>,
    string_edits: Mutex<StringEdits>,
}

impl Default for SettingsRequests {
    fn default() -> Self {
        let settings = Settings::default();
        Self {
            offline: AtomicBool::new(false),
            worker_progress: Mutex::new(Vec::new()),
            wake: Default::default(),
            quality_level: AtomicUsize::new(settings.quality.level as usize),
            partial_fmax_hz: AtomicU32::new(settings.quality.custom.partial_fmax_hz.to_bits()),
            cull_db: AtomicU32::new(settings.quality.custom.cull_db.to_bits()),
            separate_string_partials: AtomicUsize::new(
                settings.quality.custom.separate_string_partials as usize,
            ),
            second_polarisation_partials: AtomicUsize::new(
                settings.quality.custom.second_polarisation_partials as usize,
            ),
            sympathetic_partials: AtomicUsize::new(
                settings.quality.custom.sympathetic_partials as usize,
            ),
            sympathetic_fmax_hz: AtomicU32::new(
                settings.quality.custom.sympathetic_fmax_hz.to_bits(),
            ),
            sympathetic_rate: AtomicUsize::new(settings.quality.custom.sympathetic_rate as usize),
            phantom_max_key: AtomicUsize::new(settings.quality.custom.phantom_max_key as usize),
            engine_rate_cap: AtomicUsize::new(settings.quality.custom.engine_rate_cap as usize),
            adaptive_quality: AtomicBool::new(settings.quality.custom.adaptive_quality),
            sustain: AtomicU32::new(settings.sustain.to_bits()),
            a4_hz: AtomicU32::new(settings.a4_hz.to_bits()),
            tuning: AtomicUsize::new(settings.tuning),
            stretch: AtomicU32::new(settings.stretch.to_bits()),
            temperament: AtomicUsize::new(settings.temperament),
            root: AtomicUsize::new(settings.root),
            mts: AtomicBool::new(settings.mts),
            brightness: AtomicU32::new(settings.brightness.to_bits()),
            release: AtomicU32::new(settings.release.to_bits()),
            contact: AtomicU32::new(settings.contact.to_bits()),
            generation: AtomicUsize::new(0),
            external: OnceLock::new(),
            scala: Mutex::new(None),
            edits: Mutex::new(NoteEdits::default()),
            string_edits: Mutex::default(),
        }
    }
}

impl SettingsRequests {
    /// Latest requested values. Independent writes can be observed independently.
    pub fn settings(&self) -> Settings {
        Settings {
            quality: QualitySettings {
                level: QualityLevel::from_index(self.quality_level.load(Ordering::Relaxed)),
                custom: QualityProfile {
                    partial_fmax_hz: f32::from_bits(self.partial_fmax_hz.load(Ordering::Relaxed)),
                    cull_db: f32::from_bits(self.cull_db.load(Ordering::Relaxed)),
                    separate_string_partials: self.separate_string_partials.load(Ordering::Relaxed)
                        as u16,
                    second_polarisation_partials: self
                        .second_polarisation_partials
                        .load(Ordering::Relaxed)
                        as u16,
                    sympathetic_partials: self.sympathetic_partials.load(Ordering::Relaxed) as u16,
                    sympathetic_fmax_hz: f32::from_bits(
                        self.sympathetic_fmax_hz.load(Ordering::Relaxed),
                    ),
                    sympathetic_rate: SympatheticRate::from_index(
                        self.sympathetic_rate.load(Ordering::Relaxed),
                    ),
                    phantom_max_key: PhantomKeyCap::from_index(
                        self.phantom_max_key.load(Ordering::Relaxed),
                    ),
                    engine_rate_cap: EngineRateCap::from_index(
                        self.engine_rate_cap.load(Ordering::Relaxed),
                    ),
                    adaptive_quality: self.adaptive_quality.load(Ordering::Relaxed),
                    ..QualityProfile::ULTRA
                }
                .sanitized(),
            },
            sustain: f32::from_bits(self.sustain.load(Ordering::Relaxed)),
            a4_hz: f32::from_bits(self.a4_hz.load(Ordering::Relaxed)),
            tuning: self.tuning.load(Ordering::Relaxed),
            stretch: f32::from_bits(self.stretch.load(Ordering::Relaxed)),
            temperament: self.temperament.load(Ordering::Relaxed),
            root: self.root.load(Ordering::Relaxed),
            mts: self.mts.load(Ordering::Relaxed),
            brightness: f32::from_bits(self.brightness.load(Ordering::Relaxed)),
            release: f32::from_bits(self.release.load(Ordering::Relaxed)),
            contact: f32::from_bits(self.contact.load(Ordering::Relaxed)),
        }
    }

    /// Requests all settings, for example when loading a saved state.
    pub fn request(&self, settings: Settings) {
        let quality = settings.quality;
        let quality = QualitySettings {
            custom: quality.custom.sanitized(),
            ..quality
        };
        self.quality_level
            .store(quality.level as usize, Ordering::Relaxed);
        self.partial_fmax_hz
            .store(quality.custom.partial_fmax_hz.to_bits(), Ordering::Relaxed);
        self.cull_db
            .store(quality.custom.cull_db.to_bits(), Ordering::Relaxed);
        self.separate_string_partials.store(
            quality.custom.separate_string_partials as usize,
            Ordering::Relaxed,
        );
        self.second_polarisation_partials.store(
            quality.custom.second_polarisation_partials as usize,
            Ordering::Relaxed,
        );
        self.sympathetic_partials.store(
            quality.custom.sympathetic_partials as usize,
            Ordering::Relaxed,
        );
        self.sympathetic_fmax_hz.store(
            quality.custom.sympathetic_fmax_hz.to_bits(),
            Ordering::Relaxed,
        );
        self.sympathetic_rate
            .store(quality.custom.sympathetic_rate as usize, Ordering::Relaxed);
        self.phantom_max_key
            .store(quality.custom.phantom_max_key as usize, Ordering::Relaxed);
        self.engine_rate_cap
            .store(quality.custom.engine_rate_cap as usize, Ordering::Relaxed);
        self.adaptive_quality
            .store(quality.custom.adaptive_quality, Ordering::Relaxed);
        self.store_sustain(settings.sustain);
        self.store_a4_hz(settings.a4_hz);
        self.store_stretch(settings.stretch);
        self.tuning
            .store(settings.tuning.min(Settings::TUNING_MAX), Ordering::Relaxed);
        self.temperament.store(
            settings.temperament.min(Settings::TEMPERAMENT_MAX),
            Ordering::Relaxed,
        );
        self.root
            .store(settings.root.min(Settings::ROOT_MAX), Ordering::Relaxed);
        self.mts.store(settings.mts, Ordering::Relaxed);
        self.store_brightness(settings.brightness);
        self.store_release(settings.release);
        self.store_contact(settings.contact);
        self.publish();
    }

    pub fn set_quality_level(&self, value: usize) {
        self.quality_level.store(value, Ordering::Relaxed);
        self.publish();
    }
    pub fn set_partial_fmax_hz(&self, value: f32) {
        self.partial_fmax_hz
            .store(value.to_bits(), Ordering::Relaxed);
        self.publish();
    }
    pub fn set_cull_db(&self, value: f32) {
        self.cull_db.store(value.to_bits(), Ordering::Relaxed);
        self.publish();
    }
    pub fn set_separate_string_partials(&self, value: u16) {
        self.separate_string_partials
            .store(value as usize, Ordering::Relaxed);
        self.publish();
    }
    pub fn set_second_polarisation_partials(&self, value: u16) {
        self.second_polarisation_partials
            .store(value as usize, Ordering::Relaxed);
        self.publish();
    }
    pub fn set_sympathetic_partials(&self, value: u16) {
        self.sympathetic_partials
            .store(value as usize, Ordering::Relaxed);
        self.publish();
    }
    pub fn set_sympathetic_fmax_hz(&self, value: f32) {
        self.sympathetic_fmax_hz
            .store(value.to_bits(), Ordering::Relaxed);
        self.publish();
    }
    pub fn set_sympathetic_rate(&self, value: usize) {
        self.sympathetic_rate.store(value, Ordering::Relaxed);
        self.publish();
    }
    pub fn set_phantom_max_key(&self, value: usize) {
        self.phantom_max_key.store(value, Ordering::Relaxed);
        self.publish();
    }
    pub fn set_engine_rate_cap(&self, value: usize) {
        self.engine_rate_cap.store(value, Ordering::Relaxed);
        self.publish();
    }
    pub fn set_adaptive_quality(&self, value: bool) {
        self.adaptive_quality.store(value, Ordering::Relaxed);
        self.publish();
    }

    pub fn is_offline(&self) -> bool {
        self.offline.load(Ordering::Acquire)
    }
    pub fn set_offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::Release);
        self.publish();
    }
    pub fn set_offline_sync(&self, offline: bool, timeout: Duration) -> bool {
        self.publish_sync(timeout, || self.set_offline(offline))
    }
    /// Makes every worker look at the requests (and an external tuning) again and waits until
    /// their builds are handed over: the next block takes them. `false` after `timeout`. For
    /// the control thread; tests use it instead of a guessed sleep.
    pub fn refresh_sync(&self, timeout: Duration) -> bool {
        self.publish_sync(timeout, || self.publish())
    }
    fn publish_sync(&self, timeout: Duration, publish: impl FnOnce()) -> bool {
        let progress = self
            .worker_progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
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
    pub(super) fn build_settings(&self) -> Settings {
        self.build_settings_for(self.is_offline())
    }
    pub(super) fn build_settings_for(&self, offline: bool) -> Settings {
        let mut settings = self.settings();
        if offline {
            settings.quality.level = QualityLevel::Reference;
        }
        settings
    }
    /// Requests a new free-decay multiplier.
    pub fn set_sustain(&self, sustain: f32) {
        self.store_sustain(sustain);
        self.publish();
    }

    /// Requests a new reference pitch.
    pub fn set_a4_hz(&self, a4_hz: f32) {
        self.store_a4_hz(a4_hz);
        self.publish();
    }

    pub fn set_tuning(&self, tuning: usize) {
        self.tuning
            .store(tuning.min(Settings::TUNING_MAX), Ordering::Relaxed);
        self.publish();
    }

    pub fn set_stretch(&self, stretch: f32) {
        self.store_stretch(stretch);
        self.publish();
    }

    pub fn set_temperament(&self, temperament: usize) {
        self.temperament.store(
            temperament.min(Settings::TEMPERAMENT_MAX),
            Ordering::Relaxed,
        );
        self.publish();
    }

    pub fn set_root(&self, root: usize) {
        self.root
            .store(root.min(Settings::ROOT_MAX), Ordering::Relaxed);
        self.publish();
    }

    pub fn set_mts(&self, mts: bool) {
        self.mts.store(mts, Ordering::Relaxed);
        self.publish();
    }

    /// Requests the instrument-wide brightness in dB per octave (T-047 D3).
    pub fn set_brightness(&self, brightness: f32) {
        self.store_brightness(brightness);
        self.publish();
    }

    /// Requests the instrument-wide factor on damped decay times (T-047 D3).
    pub fn set_release(&self, release: f32) {
        self.store_release(release);
        self.publish();
    }

    /// Requests the instrument-wide factor on the hammer contact time (T-047 D3).
    pub fn set_contact(&self, contact: f32) {
        self.store_contact(contact);
        self.publish();
    }

    /// Requests per-note edits (T-047 D4). Call off the audio thread.
    pub fn set_note_edits(&self, edits: &NoteEdits) {
        {
            let mut current = self.edits.lock().unwrap_or_else(PoisonError::into_inner);
            if *current == *edits {
                return;
            }
            current.clone_from(edits);
        }
        self.publish();
    }

    /// The requested per-note edits. Off the audio thread.
    pub fn note_edits(&self) -> NoteEdits {
        self.edits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Requests per-string edits (T-068 D4). Call off the audio thread.
    pub fn set_string_edits(&self, edits: &StringEdits) {
        {
            let mut current = self
                .string_edits
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if *current == *edits {
                return;
            }
            current.clone_from(edits);
        }
        self.publish();
    }

    /// The requested per-string edits. Off the audio thread.
    pub fn string_edits(&self) -> StringEdits {
        self.string_edits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Installs the external tuning (once; later calls are ignored and return `false`).
    pub fn set_external(&self, source: Arc<dyn ExternalTuning>) -> bool {
        self.external.set(source).is_ok()
    }

    pub fn external(&self) -> Option<&Arc<dyn ExternalTuning>> {
        self.external.get()
    }

    /// Requests a Scala tuning (`None`: none loaded). Call off the audio thread.
    pub fn set_scala(&self, targets: Option<KeyTargets>) {
        *self.scala.lock().unwrap_or_else(PoisonError::into_inner) = targets;
        self.publish();
    }

    /// The targets `settings` select: the external source's while it is active and `mts` is
    /// on, else the Scala tuning under [`Settings::TUNING_SCALA`] (T-049 D4). Off the audio
    /// thread.
    pub(crate) fn targets(&self, settings: &Settings) -> Option<KeyTargets> {
        if settings.mts
            && let Some(source) = self.external.get()
        {
            let mut notes = [0.0; NOTES];
            if source.note_frequencies(&mut notes) {
                return Some(KeyTargets::from_notes(&notes));
            }
        }
        if settings.tuning == Settings::TUNING_SCALA {
            return *self.scala.lock().unwrap_or_else(PoisonError::into_inner);
        }
        None
    }

    /// Whether the worker has to read the external source at every poll.
    fn polls_external(&self) -> bool {
        self.mts.load(Ordering::Relaxed) && self.external.get().is_some()
    }

    fn store_stretch(&self, stretch: f32) {
        let stretch = if stretch.is_nan() {
            Settings::STRETCH_DEFAULT
        } else {
            stretch.clamp(Settings::STRETCH_MIN, Settings::STRETCH_MAX)
        };
        self.stretch.store(stretch.to_bits(), Ordering::Relaxed);
    }

    fn store_brightness(&self, value: f32) {
        let value = if value.is_nan() {
            Settings::BRIGHTNESS_DEFAULT
        } else {
            value.clamp(Settings::BRIGHTNESS_MIN, Settings::BRIGHTNESS_MAX)
        };
        self.brightness.store(value.to_bits(), Ordering::Relaxed);
    }

    fn store_release(&self, value: f32) {
        let value = if value.is_nan() {
            Settings::RELEASE_DEFAULT
        } else {
            value.clamp(Settings::RELEASE_MIN, Settings::RELEASE_MAX)
        };
        self.release.store(value.to_bits(), Ordering::Relaxed);
    }

    fn store_contact(&self, value: f32) {
        let value = if value.is_nan() {
            Settings::CONTACT_DEFAULT
        } else {
            value.clamp(Settings::CONTACT_MIN, Settings::CONTACT_MAX)
        };
        self.contact.store(value.to_bits(), Ordering::Relaxed);
    }

    fn store_sustain(&self, sustain: f32) {
        let sustain = if sustain.is_nan() {
            Settings::SUSTAIN_DEFAULT
        } else {
            sustain.clamp(Settings::SUSTAIN_MIN, Settings::SUSTAIN_MAX)
        };
        self.sustain.store(sustain.to_bits(), Ordering::Relaxed);
    }

    fn store_a4_hz(&self, a4_hz: f32) {
        let a4_hz = if a4_hz.is_nan() {
            Settings::A4_DEFAULT
        } else {
            a4_hz.clamp(Settings::A4_MIN, Settings::A4_MAX)
        };
        self.a4_hz.store(a4_hz.to_bits(), Ordering::Relaxed);
    }

    fn publish(&self) {
        self.generation.fetch_add(1, Ordering::Release);
    }

    pub(super) fn generation(&self) -> usize {
        self.generation.load(Ordering::Acquire)
    }
}

/// Builds the worker can hand over before the audio thread takes one (review M1). Both rings are
/// wait-free SPSC (`rtrb`); the worker never replaces an item in the ring, it keeps a build the
/// ring has no room for and retries at its next poll, and the audio thread drains the ring so
/// the newest build wins.
pub(super) const INCOMING_CAPACITY: usize = 4;
/// Retired sets waiting for the worker to free them.
const RETIRED_CAPACITY: usize = 4;

/// The only part of the exchange touched by rendering, generic over the coefficient set it
/// carries (the measured engine's [`CoeffSet`], the physical engine's
/// [`PhysicalCoeffSet`](super::physical::PhysicalCoeffSet)).
#[derive(Debug)]
pub(super) struct AudioExchange<T> {
    incoming: Consumer<Arc<T>>,
    pending: Option<Arc<T>>,
    retired: Producer<Arc<T>>,
}

impl<T> AudioExchange<T> {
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

// Active and prepared engines share requests. Offline mode must wait for
// every registered builder, even while the previous engine is retiring.
struct Registration {
    requests: Arc<SettingsRequests>,
    index: usize,
}
impl Registration {
    fn new(requests: Arc<SettingsRequests>, seen: usize) -> Self {
        let mut slots = requests.worker_progress.lock().unwrap();
        let index = slots
            .iter()
            .position(Option::is_none)
            .unwrap_or(slots.len());
        if index == slots.len() {
            slots.push(None)
        }
        slots[index] = Some(seen);
        drop(slots);
        Self { requests, index }
    }
    fn publish(&self, progress: Option<usize>) {
        self.requests.worker_progress.lock().unwrap()[self.index] = progress;
        self.requests.wake.notify_all();
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.publish(None)
    }
}

#[derive(Debug)]
pub(super) struct Worker<T> {
    mailbox: Arc<SettingsRequests>,
    shutdown: Sender<Shutdown<T>>,
    thread: JoinHandle<()>,
    #[cfg(test)]
    pub stats: Arc<WorkerStats>,
}

/// Transferred only after rendering ends. Giving the worker both audio endpoints lets it reclaim
/// the current set, any waiting set, and retired sets, including a set sent just before shutdown.
struct Shutdown<T> {
    exchange: AudioExchange<T>,
    current: Arc<T>,
}

/// What the worker hands the coefficient builder.
pub(super) struct BuildRequest<'a> {
    pub settings: &'a Settings,
    pub targets: Option<&'a KeyTargets>,
    pub edits: &'a NoteEdits,
    pub string_edits: &'a StringEdits,
    /// The build is for offline rendering: the engine installs it at once, without the
    /// real-time crossfade (D7, review H2).
    pub offline: bool,
    /// The worker's test counters (present only in test builds).
    #[cfg(test)]
    pub stats: &'a Arc<WorkerStats>,
}

impl<T: Send + Sync + 'static> Worker<T> {
    /// Starts the background thread that polls `requests` every 5 ms and builds the latest
    /// settings' coefficient set with `build`. The engine keeps the returned exchange.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        requests: Arc<SettingsRequests>,
        mut seen: usize,
        mut applied: Settings,
        mut applied_targets: Option<KeyTargets>,
        mut applied_edits: NoteEdits,
        mut applied_string_edits: StringEdits,
        watch_strings: bool,
        mut build: impl FnMut(&BuildRequest<'_>) -> Arc<T> + Send + 'static,
    ) -> io::Result<(Self, AudioExchange<T>)> {
        let (exchange, mut incoming, mut retired) = AudioExchange::new();
        let (shutdown, quit) = mpsc::channel::<Shutdown<T>>();
        #[cfg(test)]
        let stats = Arc::new(WorkerStats::default());
        #[cfg(test)]
        let thread_stats = Arc::clone(&stats);
        let mailbox = Arc::clone(&requests);
        let registration = Registration::new(requests.clone(), seen);
        // Track the offline flag of the applied build alongside `applied` settings so a
        // transition to/from offline always emits a build with the matching `offline` flag
        // derived from the same snapshot (Codex recheck M1).
        let mut applied_offline = requests.is_offline();
        // A finished build the incoming ring had no room for (the audio thread is not taking
        // sets, e.g. the host paused callbacks), paired with the generation it satisfies; a
        // newer build replaces it here, on the worker, and progress is published only once the
        // build actually enters `incoming` (review M1).
        let mut unsent: Option<(usize, Arc<T>)> = None;
        let thread = thread::Builder::new()
            .name("piano-coefficients".into())
            .spawn(move || {
                loop {
                    let progress = requests.worker_progress.lock().unwrap();
                    let _wait = requests
                        .wake
                        .wait_timeout_while(progress, POLL_INTERVAL, |_| {
                            requests.generation() == seen
                        })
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
                    let generation = requests.generation();
                    if generation == seen && !requests.polls_external() {
                        continue;
                    }
                    seen = generation;
                    let offline = requests.is_offline();
                    let latest = requests.build_settings_for(offline);
                    let targets = requests.targets(&latest);
                    let moved = match (&targets, &applied_targets) {
                        (Some(a), Some(b)) => a.differs(b, RETUNE_CENTS),
                        (None, None) => false,
                        _ => true,
                    };
                    let edits = requests.note_edits();
                    let string_edits = if watch_strings {
                        requests.string_edits()
                    } else {
                        applied_string_edits.clone()
                    };
                    if latest == applied
                        && offline == applied_offline
                        && !moved
                        && edits == applied_edits
                        && (!watch_strings || string_edits == applied_string_edits)
                    {
                        if let Some((pending_gen, _)) = &mut unsent {
                            *pending_gen = seen;
                        } else {
                            registration.publish(Some(seen));
                        }
                        continue;
                    }
                    let next = build(&BuildRequest {
                        settings: &latest,
                        targets: targets.as_ref(),
                        edits: &edits,
                        string_edits: &string_edits,
                        offline,
                        #[cfg(test)]
                        stats: &thread_stats,
                    });
                    // A superseded unsent build is freed here, on the worker.
                    drop(unsent.replace((seen, next)));
                    if let Some(delivered) = send(&mut incoming, &mut unsent) {
                        registration.publish(Some(delivered));
                    }
                    applied = latest;
                    applied_offline = offline;
                    applied_targets = targets;
                    applied_edits = edits;
                    applied_string_edits = string_edits;
                }
            })?;
        Ok((
            Self {
                mailbox,
                shutdown,
                thread,
                #[cfg(test)]
                stats,
            },
            exchange,
        ))
    }

    pub fn stop(self, exchange: AudioExchange<T>, current: Arc<T>) {
        let _ = self.shutdown.send(Shutdown { exchange, current });
        self.mailbox.wake.notify_all();
        let _ = self.thread.join();
    }
}

/// Wrap-aware modular comparison: `true` if `progress` is at or ahead of `target`
/// (assuming fewer than `isize::MAX` generations are in flight at once).
fn generation_reached(progress: usize, target: usize) -> bool {
    (progress.wrapping_sub(target) as isize) >= 0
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
#[derive(Debug, Default)]
pub(super) struct WorkerStats {
    pub built: AtomicUsize,
    pub freed: AtomicUsize,
    pub freed_elsewhere: AtomicUsize,
}

#[cfg(test)]
#[derive(Debug)]
pub(super) struct DropProbe {
    stats: Arc<WorkerStats>,
    worker: thread::ThreadId,
}

#[cfg(test)]
impl DropProbe {
    /// Records the building worker thread and counts the build.
    pub(super) fn build(stats: &Arc<WorkerStats>) -> Self {
        stats.built.fetch_add(1, Ordering::Relaxed);
        Self {
            stats: Arc::clone(stats),
            worker: thread::current().id(),
        }
    }
}

#[cfg(test)]
impl Drop for DropProbe {
    fn drop(&mut self) {
        self.stats.freed.fetch_add(1, Ordering::Relaxed);
        if thread::current().id() != self.worker {
            self.stats.freed_elsewhere.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod string_tests {
    use super::*;
    use crate::dsp::StringField;

    #[test]
    fn retiring_one_builder_keeps_the_offline_barrier_for_the_other() {
        let requests = Arc::new(SettingsRequests::default());
        let old = Registration::new(requests.clone(), requests.generation());
        let next = Registration::new(requests.clone(), requests.generation());
        drop(old);
        assert!(!requests.set_offline_sync(true, Duration::ZERO));
        drop(next);
        assert!(requests.set_offline_sync(false, Duration::ZERO));
    }

    #[test]
    fn only_a_changed_string_override_publishes_a_generation() {
        let requests = SettingsRequests::default();
        let initial = requests.generation();
        let mut edits = requests.string_edits();
        requests.set_string_edits(&edits);
        assert_eq!(requests.generation(), initial);
        edits.set(60, 0, StringField::Sustain, 1.0);
        requests.set_string_edits(&edits);
        assert_eq!(requests.generation(), initial + 1);
        requests.set_string_edits(&edits);
        assert_eq!(requests.generation(), initial + 1);
        assert_eq!(requests.string_edits(), edits);
    }

    #[test]
    fn refresh_sync_waits_until_full_incoming_ring_delivers_the_latest_build() {
        let requests = Arc::new(SettingsRequests::default());
        let initial = requests.build_settings();
        let (worker, mut exchange) = Worker::start(
            Arc::clone(&requests),
            requests.generation(),
            initial,
            None,
            NoteEdits::default(),
            StringEdits::default(),
            false,
            |req| Arc::new(*req.settings),
        )
        .unwrap();

        // Fill all INCOMING_CAPACITY slots without the audio thread draining them.
        for i in 1..=INCOMING_CAPACITY {
            requests.set_a4_hz(440.0 + i as f32);
            assert!(
                requests.refresh_sync(Duration::from_secs(5)),
                "slot {i} should fit in the incoming ring"
            );
        }

        // The 5th distinct build cannot enter the full ring yet; refresh_sync must NOT claim
        // handover while the build sits in `unsent` on the worker.
        requests.set_a4_hz(440.0 + (INCOMING_CAPACITY + 1) as f32);
        assert!(
            !requests.refresh_sync(Duration::from_millis(60)),
            "refresh_sync returned true while the incoming ring was full"
        );

        // Once the audio thread drains the ring, the worker delivers the held build and
        // refresh_sync completes with the 5th build available on the next swap.
        let mut current = Arc::new(Settings::default());
        assert!(exchange.pending().is_some());
        assert!(exchange.swap(&mut current, |_, _| {}));
        assert!(
            requests.refresh_sync(Duration::from_secs(5)),
            "refresh_sync should finish after the ring has space"
        );
        assert!(exchange.pending().is_some());
        assert!(exchange.swap(&mut current, |_, _| {}));
        assert_eq!(current.a4_hz, 440.0 + (INCOMING_CAPACITY + 1) as f32);

        worker.stop(exchange, current);
    }

    #[test]
    fn publish_sync_handles_generation_wraparound() {
        let requests = Arc::new(SettingsRequests::default());
        requests.generation.store(usize::MAX, Ordering::Release);
        let reg = Registration::new(Arc::clone(&requests), usize::MAX);
        // Publishing wraps generation from usize::MAX to 0; a worker still at usize::MAX is
        // behind generation 0, so publish_sync must NOT treat usize::MAX >= 0 as complete.
        assert!(
            !requests.refresh_sync(Duration::ZERO),
            "wrapped generation 0 was falsely satisfied by stale worker progress usize::MAX"
        );
        reg.publish(Some(0));
        assert!(!requests.refresh_sync(Duration::ZERO));
        // After a second refresh (gen = 1), publishing 1 satisfies it.
        reg.publish(Some(requests.generation()));
        assert!(requests.publish_sync(Duration::ZERO, || {}));
    }

    #[test]
    fn offline_flag_and_settings_come_from_one_snapshot() {
        let requests = Arc::new(SettingsRequests::default());
        let initial = requests.build_settings();
        let (worker, mut exchange) = Worker::start(
            Arc::clone(&requests),
            requests.generation(),
            initial,
            None,
            NoteEdits::default(),
            StringEdits::default(),
            false,
            |req| Arc::new((req.offline, *req.settings)),
        )
        .unwrap();

        // Transitioning to offline must produce a build with offline=true and Reference quality,
        // and transitioning back must produce offline=false with the live quality.
        assert!(requests.set_offline_sync(true, Duration::from_secs(5)));
        let mut current = Arc::new((false, initial));
        assert!(exchange.pending().is_some());
        assert!(exchange.swap(&mut current, |_, _| {}));
        assert!(current.0);
        assert_eq!(current.1.quality.level, QualityLevel::Reference);

        assert!(requests.set_offline_sync(false, Duration::from_secs(5)));
        assert!(exchange.pending().is_some());
        assert!(exchange.swap(&mut current, |_, _| {}));
        assert!(!current.0);
        assert_eq!(current.1.quality.level, initial.quality.level);

        worker.stop(exchange, current);
    }
}
