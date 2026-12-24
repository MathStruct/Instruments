//! Whole-engine handoff. Only the slot's event, block, render and telemetry
//! methods run in the callback. Construct and destroy it on the control thread.
use crate::{
    Engine, EngineTelemetry, Instrument, ModelCatalog, ModelEntry, ModelSource, ModelSwitchStatus,
    presets::ApplyReport,
};
use instruments_dsp::{
    Event, Processor, db_to_gain, fade_strikes::FadeStrikes, limiter::OutputLimiter,
    parallel::ExternalPoolHandle,
};
use instruments_params::{ModelId, Snapshot, StringRecord};
use rtrb::{Consumer, Producer, PushError, RingBuffer};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{
            AtomicBool, AtomicU32, AtomicU64,
            Ordering::{AcqRel, Acquire, Release},
        },
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// Runs the closure that creates a new engine's worker threads, e.g. under a raised
/// scheduling policy that the workers inherit.
pub type ThreadHook = Arc<dyn Fn(&mut dyn FnMut()) + Send + Sync>;

pub type ModelSwapper<I> = ModelManager<I>;
pub struct ModelManager<I: Instrument> {
    shared: Arc<Shared<I>>,
    inactive: Mutex<Option<JoinHandle<()>>>,
    scanner: Mutex<Option<JoinHandle<()>>>,
}
impl<I: Instrument> Drop for ModelManager<I> {
    fn drop(&mut self) {
        // Joined so that no thread outlives an unloaded plugin.
        for handle in [&mut self.inactive, &mut self.scanner] {
            if let Some(worker) = handle.get_mut().unwrap().take() {
                let _ = worker.join();
            }
        }
    }
}
struct Shared<I: Instrument> {
    instrument: Arc<I>,
    control: Mutex<Control>,
    generation: AtomicU64,
    latency: AtomicU32,
    changed: AtomicBool,
    loading: AtomicBool,
    /// Engines prepared for an older ticket than this must not be installed.
    min_valid: AtomicU64,
    /// A switch the player asked for has committed (the project changed).
    committed: AtomicBool,
    rescanning: AtomicBool,
    hook: Mutex<Option<ThreadHook>>,
    /// Signalled, with `control`, on requests, shutdown and finished preparations.
    wake: Condvar,
    #[cfg(test)]
    loader_passes: AtomicU64,
}
/// Why the current request was made.
#[derive(Clone)]
enum Kind {
    /// The player picked a model.
    User,
    /// A saved state or preset names this model.
    Restore(ModelId),
    /// The saved model is unavailable; this loads its replacement.
    Fallback,
}
/// A saved model that is not available. It stays in the project until another is chosen.
struct Missing {
    id: ModelId,
    /// Saved string edits the replacement model does not hold.
    strings: Vec<StringRecord>,
}
struct Control {
    catalog: ModelCatalog,
    active: ModelEntry,
    status: ModelSwitchStatus,
    ab: (Option<String>, Option<String>),
    ticket: u64,
    requested: Option<ModelEntry>,
    attached: bool,
    inactive_loader: bool,
    pending_strings: Vec<StringRecord>,
    kind: Kind,
    /// The model of the request in progress.
    target: Option<ModelEntry>,
    missing: Option<Missing>,
    /// Ticket of the newest engine handed to the audio slot.
    prepared: u64,
}
fn same_string(a: &StringRecord, b: &StringRecord) -> bool {
    (a.midi, a.string, a.field) == (b.midi, b.string, b.field)
}
impl<I: Instrument> Shared<I> {
    fn changed(&self) {
        self.generation.fetch_add(1, Release);
    }
    fn latency(&self, n: u32) {
        if self.latency.swap(n, AcqRel) != n {
            self.changed.store(true, Release)
        }
    }
    fn next_ticket(&self, c: &mut Control) {
        c.ticket += 1;
        self.min_valid.store(c.ticket, Release);
    }
    /// Forget the saved string edits the current model has taken over.
    fn prune_missing(&self, c: &mut Control) {
        if let Some(missing) = &mut c.missing
            && !missing.strings.is_empty()
        {
            let applied = self.instrument.snapshot().strings;
            missing
                .strings
                .retain(|r| !applied.iter().any(|a| same_string(a, r)));
        }
    }
    /// The current request has arrived.
    fn settle(&self, c: &mut Control) {
        if !c.pending_strings.is_empty() {
            self.instrument.restore_string_edits(&c.pending_strings);
            c.pending_strings.clear();
        }
        c.target = None;
        self.loading.store(false, Release);
        self.prune_missing(c);
    }
    fn commit(&self, c: &mut Control, ticket: u64, loaded: I::LoadedModel) {
        self.instrument.set_loaded_model(loaded);
        c.active = self.instrument.active_model();
        if c.ticket == ticket {
            if matches!(c.kind, Kind::User) {
                c.missing = None;
                c.status = ModelSwitchStatus::Idle;
                self.committed.store(true, Release);
            } else if !matches!(c.status, ModelSwitchStatus::Fallback { .. }) {
                c.status = ModelSwitchStatus::Idle
            }
            self.settle(c);
        }
        self.changed();
        self.wake.notify_all();
    }
    /// A restore whose model cannot be loaded continues with the embedded default; the
    /// replacement load, if one is needed, is left in `requested`.
    fn fail(&self, c: &mut Control, entry: ModelEntry, message: String) {
        if let Kind::Restore(requested) = c.kind.clone() {
            let fallback = if c.active.source == ModelSource::Embedded {
                Some(c.active.clone())
            } else {
                c.catalog.default_entry().cloned()
            };
            if let Some(fallback) = fallback.filter(|f| f.key != entry.key) {
                eprintln!("Cannot load model {}: {message}", entry.display_name);
                c.missing = Some(Missing {
                    id: requested.clone(),
                    strings: c.pending_strings.clone(),
                });
                c.status = ModelSwitchStatus::Fallback {
                    requested,
                    active_name: fallback.display_name.clone(),
                };
                c.kind = Kind::Fallback;
                if fallback.key == c.active.key {
                    self.settle(c);
                } else {
                    self.next_ticket(c);
                    c.target = Some(fallback.clone());
                    c.requested = Some(fallback);
                }
                self.changed();
                self.wake.notify_all();
                return;
            }
        }
        self.loading.store(false, Release);
        c.pending_strings.clear();
        c.target = None;
        c.status = ModelSwitchStatus::Failed {
            target_key: entry.key,
            target_name: entry.display_name,
            message,
        };
        self.changed();
        self.wake.notify_all();
    }
    /// Load whatever is requested on this thread.
    fn drain(&self, c: &mut Control) -> Result<(), String> {
        while let Some(entry) = c.requested.take() {
            let ticket = c.ticket;
            match self.instrument.load_model(&entry) {
                Ok(loaded) => self.commit(c, ticket, loaded),
                Err(e) => {
                    self.fail(c, entry, e.clone());
                    if matches!(c.status, ModelSwitchStatus::Failed { .. }) {
                        return Err(e);
                    }
                }
            }
        }
        Ok(())
    }
    fn rescan(&self, catalog: ModelCatalog) {
        let mut c = self.control.lock().unwrap();
        let (mut a, mut b) = c.ab.clone();
        if a.as_ref().and_then(|k| catalog.find_by_key(k)).is_none() {
            a = Some(c.active.key.clone())
        }
        if b.as_ref().and_then(|k| catalog.find_by_key(k)).is_none() {
            b = catalog
                .entries
                .iter()
                .find(|e| Some(&e.key) != a.as_ref())
                .map(|e| e.key.clone())
        }
        c.catalog = catalog;
        c.ab = (a, b);
        self.changed()
    }
    fn inactive(self: Arc<Self>) {
        loop {
            let (ticket, entry) = {
                let mut c = self.control.lock().unwrap();
                if c.attached || c.requested.is_none() {
                    c.inactive_loader = false;
                    return;
                }
                (c.ticket, c.requested.take().unwrap())
            };
            let result = self.instrument.load_model(&entry);
            let mut c = self.control.lock().unwrap();
            if c.ticket != ticket {
                continue;
            }
            if c.attached {
                c.requested = Some(entry);
                self.wake.notify_all();
                continue;
            }
            match result {
                Ok(loaded) => self.commit(&mut c, ticket, loaded),
                Err(e) => self.fail(&mut c, entry, e),
            }
        }
    }
}
impl<I: Instrument> ModelManager<I> {
    pub fn new(instrument: Arc<I>, catalog: ModelCatalog) -> Self {
        let active = instrument.active_model();
        let ab = (
            Some(active.key.clone()),
            catalog
                .entries
                .iter()
                .find(|e| e.key != active.key)
                .map(|e| e.key.clone()),
        );
        Self {
            inactive: Mutex::new(None),
            scanner: Mutex::new(None),
            shared: Arc::new(Shared {
                instrument,
                control: Mutex::new(Control {
                    catalog,
                    active,
                    status: ModelSwitchStatus::Idle,
                    ab,
                    ticket: 0,
                    requested: None,
                    attached: false,
                    inactive_loader: false,
                    pending_strings: vec![],
                    kind: Kind::User,
                    target: None,
                    missing: None,
                    prepared: 0,
                }),
                generation: AtomicU64::new(0),
                latency: AtomicU32::new(0),
                changed: AtomicBool::new(false),
                loading: AtomicBool::new(false),
                min_valid: AtomicU64::new(0),
                committed: AtomicBool::new(false),
                rescanning: AtomicBool::new(false),
                hook: Mutex::new(None),
                wake: Condvar::new(),
                #[cfg(test)]
                loader_passes: AtomicU64::new(0),
            }),
        }
    }
    pub fn instrument(&self) -> &Arc<I> {
        &self.shared.instrument
    }
    /// Keep a sleeping host processing until the prepared engine can be installed.
    pub fn loading(&self) -> bool {
        self.shared.loading.load(Acquire)
    }
    pub fn generation(&self) -> u64 {
        self.shared.generation.load(Acquire)
    }
    pub fn active_latency_samples(&self) -> u32 {
        self.shared.latency.load(Acquire)
    }
    pub fn take_latency_changed(&self) -> bool {
        self.shared.changed.swap(false, AcqRel)
    }
    pub fn catalog(&self) -> ModelCatalog {
        self.shared.control.lock().unwrap().catalog.clone()
    }
    pub fn replace_catalog(&self, catalog: ModelCatalog) {
        self.shared.control.lock().unwrap().catalog = catalog;
        self.shared.changed()
    }
    pub fn active_entry(&self) -> ModelEntry {
        self.shared.control.lock().unwrap().active.clone()
    }
    pub fn status(&self) -> ModelSwitchStatus {
        self.shared.control.lock().unwrap().status.clone()
    }
    pub fn ab_slots(&self) -> (Option<String>, Option<String>) {
        self.shared.control.lock().unwrap().ab.clone()
    }
    pub fn set_ab_slots(&self, a: Option<String>, b: Option<String>) {
        self.shared.control.lock().unwrap().ab = (a, b);
        self.shared.changed()
    }
    /// The model being loaded, else the active one.
    pub fn target_key(&self) -> String {
        let c = self.shared.control.lock().unwrap();
        c.target.as_ref().unwrap_or(&c.active).key.clone()
    }
    /// Switch to the other A/B slot, judged from the latest request.
    pub fn toggle_ab(&self) -> Result<(), String> {
        let (a, b) = self.ab_slots();
        let key = if a.as_ref() == Some(&self.target_key()) {
            b
        } else {
            a
        };
        self.request_switch(&key.ok_or("Empty slot")?)
    }
    /// Install a new catalogue, repairing A/B slots that no longer exist.
    pub fn rescan(&self, catalog: ModelCatalog) {
        self.shared.rescan(catalog)
    }
    /// Scan and install on a background thread. `false`: a scan is already running.
    pub fn rescan_in_background(
        &self,
        scan: impl FnOnce() -> ModelCatalog + Send + 'static,
    ) -> bool {
        if self.shared.rescanning.swap(true, AcqRel) {
            return false;
        }
        let mut handle = self.scanner.lock().unwrap();
        if let Some(old) = handle.take() {
            let _ = old.join();
        }
        let shared = self.shared.clone();
        let spawned = thread::Builder::new()
            .name("model-scan".into())
            .spawn(move || {
                shared.rescan(scan());
                shared.rescanning.store(false, Release);
            });
        match spawned {
            Ok(worker) => {
                *handle = Some(worker);
                true
            }
            Err(_) => {
                self.shared.rescanning.store(false, Release);
                false
            }
        }
    }
    pub fn set_thread_hook(&self, hook: Option<ThreadHook>) {
        *self.shared.hook.lock().unwrap() = hook;
    }
    /// Whether a switch the player asked for has committed and was not yet taken.
    pub fn switch_committed(&self) -> bool {
        self.shared.committed.load(Acquire)
    }
    pub fn take_switch_committed(&self) -> bool {
        self.shared.committed.swap(false, AcqRel)
    }
    /// Wait for a pending switch to reach the audio slot (or to finish without one).
    /// `false`: still pending after `timeout`.
    pub fn wait_pending(&self, timeout: Duration) -> bool {
        let c = self.shared.control.lock().unwrap();
        let (_c, result) = self
            .shared
            .wake
            .wait_timeout_while(c, timeout, |c| self.loading() && c.prepared != c.ticket)
            .unwrap();
        !result.timed_out()
    }
    /// The settings to save: a pending switch or a missing model keeps what was asked for.
    pub fn snapshot(&self) -> Snapshot {
        let c = self.shared.control.lock().unwrap();
        let mut snapshot = self.instrument().snapshot();
        if self.loading() && !c.pending_strings.is_empty() {
            snapshot.strings.clone_from(&c.pending_strings);
        }
        // A model the player is loading replaces a missing one.
        let chosen = c.target.is_some() && matches!(c.kind, Kind::User);
        match (&c.missing, &c.target) {
            (Some(missing), _) if !chosen => {
                snapshot.model = Some(missing.id.clone());
                for record in &missing.strings {
                    if !snapshot.strings.iter().any(|r| same_string(r, record)) {
                        snapshot.strings.push(*record);
                    }
                }
            }
            (_, Some(target)) => snapshot.model = Some(target.id.clone()),
            _ => {}
        }
        snapshot
    }
    pub fn request_switch(&self, key: &str) -> Result<(), String> {
        self.request(key, false)
    }
    /// Synchronous state restore is supported before activation.
    pub fn switch_sync(&self, key: &str) -> Result<(), String> {
        self.request(key, true)
    }
    /// Resolve a saved identity before activation. A missing version cannot
    /// silently select another version of the same model.
    pub fn restore_sync(&self, requested: &ModelId) -> Result<(), String> {
        self.restore(requested, true)
    }
    pub fn request_switch_by_id(&self, requested: &ModelId) -> Result<(), String> {
        self.restore(requested, false)
    }
    fn restore(&self, requested: &ModelId, sync: bool) -> Result<(), String> {
        let mut c = self.shared.control.lock().unwrap();
        self.restore_locked(&mut c, requested, sync)
    }
    fn restore_locked(
        &self,
        c: &mut Control,
        requested: &ModelId,
        sync: bool,
    ) -> Result<(), String> {
        if sync && c.attached {
            return Err("Audio session attached".into());
        }
        let exact = if c.active.id == *requested {
            Some(&c.active)
        } else {
            c.catalog.find_by_id(requested)
        };
        let fallback = exact.is_none();
        let entry = exact
            .or_else(|| (c.active.source == ModelSource::Embedded).then_some(&c.active))
            .or_else(|| c.catalog.default_entry())
            .ok_or("No default model")?
            .clone();
        let fallback_name = entry.display_name.clone();
        c.missing = fallback.then(|| Missing {
            id: requested.clone(),
            strings: vec![],
        });
        let kind = if fallback {
            Kind::Fallback
        } else {
            Kind::Restore(requested.clone())
        };
        if entry.key != c.active.key || self.loading() {
            self.select(c, entry, sync, kind)?;
        } else {
            c.status = ModelSwitchStatus::Idle;
            self.shared.changed();
        }
        if fallback {
            c.status = ModelSwitchStatus::Fallback {
                requested: requested.clone(),
                active_name: fallback_name,
            };
            self.shared.changed();
        }
        Ok(())
    }
    /// Apply a saved project state: its model (loaded here when no audio session is
    /// attached) and the common settings. Missing models and their string edits are
    /// preserved for saving until the user chooses another model.
    pub fn apply_snapshot(
        &self,
        snapshot: &Snapshot,
    ) -> Result<(ApplyReport, Vec<String>), String> {
        self.apply_snapshot_inner(snapshot, true)
    }
    /// Apply an imported preset file: if its model is missing, report fallback status
    /// without retaining dropped string edits in future saves.
    pub fn apply_preset_snapshot(
        &self,
        snapshot: &Snapshot,
    ) -> Result<(ApplyReport, Vec<String>), String> {
        self.apply_snapshot_inner(snapshot, false)
    }
    fn apply_snapshot_inner(
        &self,
        snapshot: &Snapshot,
        preserve_missing: bool,
    ) -> Result<(ApplyReport, Vec<String>), String> {
        let mut c = self.shared.control.lock().unwrap();
        if let Some(id) = &snapshot.model {
            let sync = !c.attached;
            self.restore_locked(&mut c, id, sync)?;
        }
        let loading = self.loading();
        let result = if loading {
            // The loader validates string numbers once it knows the destination layout.
            let mut common = snapshot.clone();
            common.strings.clear();
            common.model = None;
            let (mut report, mut warnings) = self.instrument().apply(&common)?;
            let destination = c.target.as_ref().unwrap_or(&c.active);
            let count = snapshot.strings.len();
            if destination.capabilities.per_string_edits {
                report.kept_string_edits = count;
            } else if count > 0 {
                report.dropped_string_edits = count;
                warnings.push(format!(
                    "Instruments {}: {count} string edits do not fit model {:?} and are not applied.",
                    I::INFO.name,
                    destination.display_name
                ));
            }
            if let Some(missing) = &c.missing {
                let loaded = destination.id.clone();
                warnings.push(format!(
                    "Instruments {} settings use model {:?} {:?}. The loaded model is {:?} {:?}.",
                    I::INFO.name,
                    missing.id.name,
                    missing.id.version,
                    loaded.name,
                    loaded.version,
                ));
                report.model_mismatch = Some((missing.id.clone(), loaded));
            }
            c.pending_strings.clone_from(&snapshot.strings);
            (report, warnings)
        } else {
            c.pending_strings.clear();
            self.instrument().apply(snapshot)?
        };
        if !preserve_missing {
            c.missing = None;
        } else if let Some(missing) = &mut c.missing {
            missing.strings.clone_from(&snapshot.strings);
            if !loading {
                self.shared.prune_missing(&mut c);
            }
        }
        Ok(result)
    }
    fn request(&self, key: &str, sync: bool) -> Result<(), String> {
        let s = &self.shared;
        let mut c = s.control.lock().unwrap();
        if sync && c.attached {
            return Err("Audio session attached".into());
        }
        let entry = c
            .catalog
            .find_by_key(key)
            .ok_or_else(|| format!("Unknown model {key}"))?
            .clone();
        if entry.key == c.active.key && !self.loading() {
            // Choosing the model that is already playing: no reload, no fade.
            c.missing = None;
            if c.status != ModelSwitchStatus::Idle {
                c.status = ModelSwitchStatus::Idle;
                s.committed.store(true, Release);
                s.changed();
            }
            return Ok(());
        }
        self.select(&mut c, entry, sync, Kind::User)
    }
    fn select(
        &self,
        c: &mut Control,
        entry: ModelEntry,
        sync: bool,
        kind: Kind,
    ) -> Result<(), String> {
        let s = &self.shared;
        c.pending_strings.clear();
        s.loading.store(true, Release);
        s.next_ticket(c);
        c.kind = kind;
        c.target = Some(entry.clone());
        c.status = ModelSwitchStatus::Loading {
            target_key: entry.key.clone(),
            target_name: entry.display_name.clone(),
        };
        s.changed();
        c.requested = Some(entry);
        if sync {
            return s.drain(c);
        }
        if !c.attached && !c.inactive_loader {
            c.inactive_loader = true;
            let shared = s.clone();
            let mut handle = self.inactive.lock().unwrap();
            // inactive_loader was cleared under control just before the old thread exited.
            if let Some(old) = handle.take() {
                let _ = old.join();
            }
            match thread::Builder::new()
                .name("model-load".into())
                .spawn(move || shared.inactive())
            {
                Ok(worker) => *handle = Some(worker),
                Err(err) => {
                    c.inactive_loader = false;
                    let entry = c.requested.take().unwrap();
                    c.kind = Kind::User;
                    s.fail(c, entry, err.to_string());
                    return Err(err.to_string());
                }
            }
        }
        s.wake.notify_all();
        Ok(())
    }
    /// Prefer this when a pre-activation request may still be completing.
    pub fn activate(&self, rate: f64, max_block: usize) -> Result<AudioEngineSlot<I>, String> {
        let mut c = self.shared.control.lock().unwrap();
        let i = self.instrument();
        let mut e = i.engine()?;
        e.activate(i, rate, max_block)?;
        e.initialize_params(i);
        e.apply_params(i);
        Ok(self.attach(&mut c, e, rate, max_block))
    }
    /// Caller must serialize creation of the initial activated engine with inactive loads.
    pub fn attach_audio(
        &self,
        engine: I::Engine,
        rate: f64,
        max_block: usize,
    ) -> AudioEngineSlot<I> {
        self.attach(
            &mut self.shared.control.lock().unwrap(),
            engine,
            rate,
            max_block,
        )
    }
    fn attach(
        &self,
        c: &mut Control,
        engine: I::Engine,
        rate: f64,
        max_block: usize,
    ) -> AudioEngineSlot<I> {
        assert!(!c.attached, "only one audio session per manager");
        c.attached = true;
        self.shared.latency(engine.latency_samples());
        let (send, incoming) = RingBuffer::new(4);
        let (retired, receive) = RingBuffer::new(4);
        let session = Arc::new(Session {
            threads: engine.threads(),
            stop: false.into(),
            installed: 0.into(),
            mismatch: false.into(),
            rate: rate.to_bits().into(),
            block: (max_block as u64).into(),
        });
        let signals = session.clone();
        let shared = self.shared.clone();
        let worker = thread::Builder::new()
            .name("model-swap".into())
            .spawn(move || loader(shared, signals, send, receive))
            .expect("model loader");
        AudioEngineSlot {
            shared: self.shared.clone(),
            session,
            worker: Some(worker),
            engine: Box::new(engine),
            incoming,
            retired,
            held: None,
            pending: None,
            fade: Fade::Steady,
            rate,
            max_block,
            offline: false,
            pedals: [0.; 3],
            gain: None,
            limiter: OutputLimiter::new(rate),
            strikes: FadeStrikes::default(),
        }
    }
}
struct Session {
    threads: usize,
    stop: AtomicBool,
    installed: AtomicU64,
    mismatch: AtomicBool,
    rate: AtomicU64,
    block: AtomicU64,
}
struct Prepared<E> {
    engine: Box<E>,
    generation: u64,
    rate: f64,
    max_block: usize,
    latency_samples: u32,
}
// One receipt per prepared engine. The box is the predecessor on installation,
// or the rejected engine itself. Never infer installation from FIFO order.
struct Receipt<E> {
    engine: Box<E>,
    generation: u64,
    installed: bool,
}
fn loader<I: Instrument>(
    s: Arc<Shared<I>>,
    session: Arc<Session>,
    mut send: Producer<Prepared<I::Engine>>,
    mut receive: Consumer<Receipt<I::Engine>>,
) {
    let mut flight = Vec::with_capacity(2);
    loop {
        #[cfg(test)]
        s.loader_passes.fetch_add(1, AcqRel);
        let stopping = session.stop.load(Acquire);
        while let Ok(r) = receive.pop() {
            let index = flight
                .iter()
                .position(|(id, _, _)| *id == r.generation)
                .unwrap();
            let (ticket, entry, loaded) = flight.swap_remove(index);
            {
                let mut c = s.control.lock().unwrap();
                if r.installed {
                    s.commit(&mut c, ticket, loaded)
                } else if c.ticket == ticket && session.mismatch.swap(false, AcqRel) {
                    c.requested = Some(entry)
                }
            }
            drop(r.engine);
        }
        if stopping {
            let mut c = s.control.lock().unwrap();
            if let Some(index) = flight.iter().position(|(id, _, _)| *id == c.ticket) {
                let (ticket, _, loaded) = flight.swap_remove(index);
                s.commit(&mut c, ticket, loaded)
            }
            // A failure stays in `status`.
            let _ = s.drain(&mut c);
            c.attached = false;
            return;
        }
        let job = {
            let mut c = s.control.lock().unwrap();
            if flight.len() < 2 && c.requested.is_some() {
                let ticket = c.ticket;
                c.requested.take().map(|e| (ticket, e))
            } else {
                // Sleep until asked. Engines in flight are polled: the callback never signals.
                if !session.stop.load(Acquire) {
                    if flight.is_empty() {
                        drop(s.wake.wait(c));
                    } else {
                        drop(s.wake.wait_timeout(c, Duration::from_millis(5)));
                    }
                }
                None
            }
        };
        let Some((ticket, entry)) = job else {
            continue;
        };
        let rate = f64::from_bits(session.rate.load(Acquire));
        let max_block = session.block.load(Acquire) as usize;
        let result = s
            .instrument
            .prepare_engine_for_entry(&entry, rate, max_block)
            .and_then(|(loaded, mut engine)| {
                if engine.threads() != session.threads {
                    let hook = s.hook.lock().unwrap().clone();
                    let mut result = Ok(());
                    let mut set = || result = engine.set_threads(session.threads);
                    match hook {
                        Some(hook) => hook(&mut set),
                        None => set(),
                    }
                    result.map_err(|e| e.to_string())?;
                }
                Ok((loaded, engine))
            });
        let mut c = s.control.lock().unwrap();
        if c.ticket != ticket {
            continue;
        }
        match result {
            Ok((loaded, engine)) => {
                let latency_samples = engine.latency_samples();
                flight.push((ticket, entry, loaded));
                assert!(
                    send.push(Prepared {
                        engine,
                        generation: ticket,
                        rate,
                        max_block,
                        latency_samples
                    })
                    .is_ok()
                );
                c.prepared = ticket;
                s.wake.notify_all();
            }
            Err(e) => s.fail(&mut c, entry, e),
        }
    }
}
enum Fade {
    Steady,
    Out { remaining: usize, total: usize },
    In { remaining: usize, total: usize },
}
pub struct AudioEngineSlot<I: Instrument> {
    shared: Arc<Shared<I>>,
    session: Arc<Session>,
    worker: Option<JoinHandle<()>>,
    engine: Box<I::Engine>,
    incoming: Consumer<Prepared<I::Engine>>,
    retired: Producer<Receipt<I::Engine>>,
    held: Option<Receipt<I::Engine>>,
    pending: Option<Prepared<I::Engine>>,
    fade: Fade,
    rate: f64,
    max_block: usize,
    offline: bool,
    pedals: [f32; 3],
    gain: Option<f32>,
    /// The last stage of the output, after the gain and the fades (T-111 D3).
    limiter: OutputLimiter,
    /// The strikes of a fade-out, replayed on the new engine.
    strikes: FadeStrikes,
}
impl<I: Instrument> Drop for AudioEngineSlot<I> {
    fn drop(&mut self) {
        {
            // Under the lock, so that the loader cannot miss the signal.
            let _control = self.shared.control.lock().unwrap();
            self.session.stop.store(true, Release);
        }
        self.shared.wake.notify_all();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl<I: Instrument> AudioEngineSlot<I> {
    pub fn engine(&self) -> &I::Engine {
        &self.engine
    }
    pub fn engine_mut(&mut self) -> &mut I::Engine {
        &mut self.engine
    }
    pub fn installed_generation(&self) -> u64 {
        self.session.installed.load(Acquire)
    }
    pub fn telemetry(&self, cpu_load_percent: f32) -> EngineTelemetry {
        EngineTelemetry {
            active_voices: self.engine.active_voices(),
            active_partials: self.engine.active_partials(),
            latency_samples: self.engine.latency_samples(),
            sample_rate_hz: self.rate.round() as u32,
            cpu_load_percent,
        }
    }
    /// Callback-side fade policy. The control thread separately calls Instrument::set_offline
    /// to prepare the offline quality settings (that operation may wait).
    pub fn set_offline(&mut self, value: bool) {
        self.offline = value
    }
    pub fn reset(&mut self) {
        self.engine.reset();
        self.pedals = [0.; 3];
        self.strikes.clear();
        self.fade = Fade::Steady;
        self.limiter.reset();
    }
    /// The positions of the sustain, sostenuto and soft pedal, and whether the sustain pedal
    /// counts as pressed for its noise: for [`Self::hold_pedals`] of a slot that replaces this one.
    pub fn held_pedals(&self) -> ([f32; 3], bool) {
        (self.pedals, self.engine.sustain_engaged())
    }
    /// Puts the pedals where the player holds them, without the noise of pressing them.
    pub fn hold_pedals(&mut self, (positions, engaged): ([f32; 3], bool)) {
        self.pedals = positions;
        self.engine.set_sustain(positions[0], engaged);
        self.engine.event(Event::Sostenuto(positions[1] != 0.));
        self.engine.event(Event::Soft(positions[2]));
    }
    pub fn choke(&mut self, key: u8) {
        self.strikes.forget(key);
        self.engine.choke(key);
    }
    pub fn event(&mut self, event: Event) {
        self.engine.event(event);
        let engine = &self.engine;
        match event {
            Event::Sustain(v) => {
                self.pedals[0] = v;
                self.strikes.pedal_moved(|key| engine.rings_released(key));
            }
            Event::Sostenuto(v) => {
                self.pedals[1] = u8::from(v) as f32;
                self.strikes.pedal_moved(|key| engine.rings_released(key));
            }
            Event::Soft(v) => self.pedals[2] = v,
            Event::Gain(v) => self.gain = Some(v),
            Event::AllNotesOff => {
                self.pedals = [0.; 3];
                self.strikes.clear();
            }
            Event::NoteOn { key, velocity } if velocity > 0. && velocity.is_finite() => {
                if matches!(self.fade, Fade::Out { .. }) {
                    self.strikes.strike(key, velocity, self.pedals[2]);
                }
            }
            // a note-on without velocity is a note-off, as in MIDI
            Event::NoteOff { key }
            | Event::NoteOn {
                key,
                velocity: ..=0.,
            } => {
                self.strikes.release(key, engine.rings_released(key));
            }
            Event::NoteOn { .. } => (),
        }
    }
    // At most two outstanding credits for a four-place return ring. If that
    // invariant ever changes, stall polling and installation until space returns.
    fn retire(&mut self, r: Receipt<I::Engine>) {
        if let Err(PushError::Full(r)) = self.retired.push(r) {
            self.held = Some(r)
        }
    }
    fn reject(&mut self, p: Prepared<I::Engine>) {
        self.retire(Receipt {
            engine: p.engine,
            generation: p.generation,
            installed: false,
        })
    }
    fn install(&mut self, fade: bool) {
        let p = self.pending.take().unwrap();
        let old = std::mem::replace(&mut self.engine, p.engine);
        let i = &self.shared.instrument;
        self.engine.apply_params(i);
        self.engine.set_gain(
            self.gain
                .unwrap_or_else(|| db_to_gain(i.store().cells()[I::GAIN].applied_value())),
        );
        self.engine
            .set_sustain(self.pedals[0], old.sustain_engaged());
        // Preserve attacks played during the fade without restriking the old chord or
        // re-firing key-release noise on notes already released during the fade-out.
        let engine = &mut self.engine;
        self.strikes.replay(
            self.pedals[2],
            self.pedals[1] != 0.,
            |key| old.caught(key),
            |event| match event {
                Event::NoteOff { key } => engine.release_silent(key),
                other => engine.event(other),
            },
        );
        self.shared.latency(p.latency_samples);
        self.session.installed.store(p.generation, Release);
        self.retire(Receipt {
            engine: old,
            generation: p.generation,
            installed: true,
        });
        self.fade = if fade {
            let total = (self.rate * 0.005).round().max(1.) as usize;
            Fade::In {
                remaining: total,
                total,
            }
        } else {
            Fade::Steady
        };
    }
    pub fn begin_block(&mut self) {
        if let Some(r) = self.held.take() {
            self.retire(r)
        }
        let min_valid = self.shared.min_valid.load(Acquire);
        // Snapshot occupancy to bound callback work even under continuous requests.
        for _ in 0..self.incoming.slots() {
            if self.held.is_some() {
                break;
            }
            let Ok(p) = self.incoming.pop() else { break };
            let outdated = if p.generation < min_valid {
                Some(p)
            } else if p.rate != self.rate || p.max_block != self.max_block {
                self.session.rate.store(self.rate.to_bits(), Release);
                self.session.block.store(self.max_block as u64, Release);
                self.session.mismatch.store(true, Release);
                Some(p)
            } else {
                self.pending.replace(p)
            };
            if let Some(p) = outdated {
                self.reject(p)
            }
        }
        // A newer request cancels an engine that is waiting for its fade.
        if self.held.is_none()
            && let Some(p) = self.pending.take_if(|p| p.generation < min_valid)
        {
            self.reject(p);
            if let Fade::Out { remaining, total } = self.fade {
                self.fade = Fade::In {
                    remaining: total - remaining,
                    total,
                };
            }
            // The old engine has already played these.
            self.strikes.clear();
        }
        if self.held.is_none() && self.pending.is_some() {
            if self.offline || !self.engine.is_active() {
                self.install(false)
            } else if matches!(self.fade, Fade::Steady) {
                let total = (self.rate * 0.015).round().max(1.) as usize;
                self.fade = Fade::Out {
                    remaining: total,
                    total,
                }
            }
        }
        self.engine.begin_block();
        self.shared.latency(self.engine.latency_samples());
    }
    pub fn end_block(&mut self) {
        self.engine.end_block()
    }
    pub fn render_segment(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.render_with(l, r, |e, l, r| e.render_segment(l, r))
    }
    pub fn render_segment_with_external(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        handle: &ExternalPoolHandle,
        mut request: impl FnMut(usize) -> bool,
    ) {
        self.render_with(l, r, |e, l, r| {
            e.render_segment_with_external(l, r, handle, &mut request)
        })
    }
    fn render_with(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        render: impl FnMut(&mut I::Engine, &mut [f32], &mut [f32]),
    ) {
        self.render_faded(l, r, render);
        self.limiter.process(l, r);
    }
    fn render_faded(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        mut render: impl FnMut(&mut I::Engine, &mut [f32], &mut [f32]),
    ) {
        let mut pos = 0;
        while pos < l.len() {
            let out = matches!(self.fade, Fade::Out { .. });
            let (remaining, total) = match &mut self.fade {
                Fade::Steady => {
                    render(&mut self.engine, &mut l[pos..], &mut r[pos..]);
                    break;
                }
                Fade::In { remaining, total } | Fade::Out { remaining, total } => {
                    (remaining, *total)
                }
            };
            let end = (pos + *remaining).min(l.len());
            render(&mut self.engine, &mut l[pos..end], &mut r[pos..end]);
            for j in pos..end {
                *remaining -= 1;
                let down = *remaining as f32 / (total - 1).max(1) as f32;
                let g = if out { down } else { 1. - down };
                l[j] *= g;
                r[j] *= g;
            }
            pos = end;
            if *remaining == 0 {
                if out && self.held.is_none() {
                    self.engine.end_block();
                    self.install(true);
                    self.engine.begin_block();
                } else {
                    if out {
                        self.strikes.clear();
                    }
                    self.fade = Fade::Steady
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

/// Single audio writer, independent instantaneous readings for meters.
#[derive(Default)]
pub struct TelemetryMeters {
    active_voices: AtomicU32,
    active_partials: AtomicU32,
    latency_samples: AtomicU32,
    sample_rate_hz: AtomicU32,
    cpu_load_bits: AtomicU32,
}
impl TelemetryMeters {
    pub fn publish(&self, t: &EngineTelemetry) {
        use std::sync::atomic::Ordering::Relaxed;
        self.active_voices.store(t.active_voices, Relaxed);
        self.active_partials.store(t.active_partials, Relaxed);
        self.latency_samples.store(t.latency_samples, Relaxed);
        self.sample_rate_hz.store(t.sample_rate_hz, Relaxed);
        self.cpu_load_bits
            .store(t.cpu_load_percent.to_bits(), Relaxed);
    }
    pub fn read(&self) -> EngineTelemetry {
        use std::sync::atomic::Ordering::Relaxed;
        EngineTelemetry {
            active_voices: self.active_voices.load(Relaxed),
            active_partials: self.active_partials.load(Relaxed),
            latency_samples: self.latency_samples.load(Relaxed),
            sample_rate_hz: self.sample_rate_hz.load(Relaxed),
            cpu_load_percent: f32::from_bits(self.cpu_load_bits.load(Relaxed)),
        }
    }
}
impl<I: Instrument> AudioEngineSlot<I> {
    pub fn timed_telemetry(
        &self,
        start: std::time::Instant,
        frames: usize,
        ema: &mut f32,
    ) -> EngineTelemetry {
        if frames != 0 {
            let load = (100. * start.elapsed().as_secs_f64() * self.rate / frames as f64) as f32;
            *ema += 0.1 * (load - *ema);
        }
        self.telemetry(*ema)
    }
}
