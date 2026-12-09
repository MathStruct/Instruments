//! Coefficient requests and exchange between the piano engine and its worker.

use std::fmt::Debug;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

use super::coeffs::Settings;
use super::edits::{NoteEdits, StringEdits};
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
    pub(super) fn targets(&self, settings: &Settings) -> Option<KeyTargets> {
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

/// The only part of the exchange touched by rendering, generic over the coefficient set it
/// carries (the measured engine's [`CoeffSet`], the physical engine's
/// [`PhysicalCoeffSet`](super::physical::PhysicalCoeffSet)).
#[derive(Debug)]
pub(super) struct AudioExchange<T> {
    incoming: Consumer<Box<T>>,
    retired: Producer<Box<T>>,
}

impl<T> AudioExchange<T> {
    pub fn new() -> (Self, Producer<Box<T>>, Consumer<Box<T>>) {
        let (send_new, incoming) = RingBuffer::new(1);
        let (retired, receive_retired) = RingBuffer::new(2);
        (Self { incoming, retired }, send_new, receive_retired)
    }

    /// Swap once if both rings permit it. The audio thread owns the only retire producer, so
    /// after checking for space only the consumer can change availability, by making more room.
    pub fn swap(&mut self, current: &mut Box<T>) -> bool {
        if self.retired.is_full() {
            return false;
        }
        let Ok(next) = self.incoming.pop() else {
            return false;
        };
        let old = std::mem::replace(current, next);
        self.retired.push(old).expect("retire slot reserved");
        true
    }
}

#[derive(Debug)]
pub(super) struct Worker<T> {
    shutdown: Sender<Shutdown<T>>,
    thread: JoinHandle<()>,
    #[cfg(test)]
    pub stats: Arc<WorkerStats>,
}

/// Transferred only after rendering ends. Giving the worker both audio endpoints lets it reclaim
/// the current set, any waiting set, and retired sets, including a set sent just before shutdown.
struct Shutdown<T> {
    exchange: AudioExchange<T>,
    current: Box<T>,
}

/// What the worker hands the coefficient builder.
pub(super) struct BuildRequest<'a> {
    pub settings: &'a Settings,
    pub targets: Option<&'a KeyTargets>,
    pub edits: &'a NoteEdits,
    pub string_edits: &'a StringEdits,
    /// The worker's test counters (present only in test builds).
    #[cfg(test)]
    pub stats: &'a Arc<WorkerStats>,
}

impl<T: Send + 'static> Worker<T> {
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
        build: impl Fn(&BuildRequest<'_>) -> Box<T> + Send + 'static,
    ) -> io::Result<(Self, AudioExchange<T>)> {
        let (exchange, mut incoming, mut retired) = AudioExchange::new();
        let (shutdown, quit) = mpsc::channel::<Shutdown<T>>();
        #[cfg(test)]
        let stats = Arc::new(WorkerStats::default());
        #[cfg(test)]
        let thread_stats = Arc::clone(&stats);
        let thread = thread::Builder::new()
            .name("piano-coefficients".into())
            .spawn(move || {
                loop {
                    match quit.recv_timeout(POLL_INTERVAL) {
                        Ok(Shutdown {
                            mut exchange,
                            current,
                        }) => {
                            drop(current);
                            while let Ok(waiting) = exchange.incoming.pop() {
                                drop(waiting);
                            }
                            while let Ok(old) = retired.pop() {
                                drop(old);
                            }
                            return;
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    while let Ok(old) = retired.pop() {
                        drop(old);
                    }
                    let generation = requests.generation();
                    if incoming.is_full() || (generation == seen && !requests.polls_external()) {
                        continue;
                    }
                    seen = generation;
                    let latest = requests.settings();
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
                        && !moved
                        && edits == applied_edits
                        && (!watch_strings || string_edits == applied_string_edits)
                    {
                        continue;
                    }
                    let next = build(&BuildRequest {
                        settings: &latest,
                        targets: targets.as_ref(),
                        edits: &edits,
                        string_edits: &string_edits,
                        #[cfg(test)]
                        stats: &thread_stats,
                    });
                    incoming.push(next).expect("new coefficient slot reserved");
                    applied = latest;
                    applied_targets = targets;
                    applied_edits = edits;
                    applied_string_edits = string_edits;
                }
            })?;
        Ok((
            Self {
                shutdown,
                thread,
                #[cfg(test)]
                stats,
            },
            exchange,
        ))
    }

    pub fn stop(self, exchange: AudioExchange<T>, current: Box<T>) {
        let _ = self.shutdown.send(Shutdown { exchange, current });
        let _ = self.thread.join();
    }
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
    use crate::piano::StringField;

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
}
