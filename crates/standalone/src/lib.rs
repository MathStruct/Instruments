#![deny(unsafe_code)]
#[cfg(target_os = "linux")]
pub mod ble_bluez;
pub mod ble_midi;
mod midi;
#[allow(unsafe_code)]
pub mod priority;
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub mod rtkit;
pub mod settings;
pub mod setup;
pub mod stats;
use instruments_dsp::{Event, db_to_gain};
use instruments_instrument::{
    AudioEngineSlot, ModelCatalog, ModelManager,
    swap::{TelemetryMeters, ThreadHook},
};
#[derive(Clone, Default)]
pub struct ModelPaths {
    pub extra: Option<std::path::PathBuf>,
    pub explicit: Option<std::path::PathBuf>,
}
impl ModelPaths {
    pub fn scan<I: Instrument>(&self) -> ModelCatalog {
        ModelCatalog::scan::<I>(self.extra.as_slice(), self.explicit.as_slice())
    }
}

mod instruments;
pub use instruments::{InstrumentChoice, RemoteInstrument};
use std::sync::{
    Arc,
    atomic::{
        AtomicBool, AtomicI8, AtomicU8, AtomicU32, AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
    },
};
pub mod web;
#[cfg(feature = "window")]
pub mod window;
#[derive(Default)]
pub struct RemoteTelemetry {
    pub engine: TelemetryMeters,
    /// Bits by key code ([`instruments_remote_protocol::KeySet`]).
    pub held: [AtomicU64; 4],
    pub sounding: [AtomicU64; 4],
    pub sustain: AtomicU8,
    pub sostenuto: AtomicBool,
    pub soft: AtomicU8,
    pub peak_left: AtomicU32,
    pub peak_right: AtomicU32,
    /// Whether the instrument has a rotary speaker; `rotor_hz` counts only then.
    has_rotors: AtomicBool,
    /// Horn and drum as the two halves of one word, so that they belong together.
    rotor_hz: AtomicU64,
}
impl RemoteTelemetry {
    /// Rounded to 0.01 Hz, so that rotors at a steady speed send no messages.
    pub fn publish_rotors(&self, hz: [f32; 2]) {
        let [horn, drum] = hz.map(|hz| u64::from(((hz * 100.0).round() / 100.0).to_bits()));
        self.rotor_hz.store(horn << 32 | drum, Relaxed);
        self.has_rotors.store(true, Release);
    }
    pub fn rotor_hz(&self) -> Option<[f32; 2]> {
        self.has_rotors.load(Acquire).then(|| {
            let both = self.rotor_hz.load(Relaxed);
            [both >> 32, both].map(|hz| f32::from_bits(hz as u32))
        })
    }
    pub fn publish_keys(&self, held: KeySet, sounding: KeySet) {
        for (stored, keys) in [(&self.held, held), (&self.sounding, sounding)] {
            for (word, bits) in stored.iter().zip(keys) {
                word.store(bits, Relaxed);
            }
        }
    }
    pub fn take_peaks(&self) -> [f32; 2] {
        [&self.peak_left, &self.peak_right].map(|p| f32::from_bits(p.swap(0, Relaxed)))
    }
}
use instruments_instrument::midi_map_file::{self, UserPedals};
use instruments_instrument::{Engine, Instrument};
use instruments_params::midi_map::MidiMap;
use instruments_remote_protocol::KeySet;
pub use midi::{Input, MAX_PORTS, Ports};

/// The user's MIDI map and pedal polarities, shared with the plugin.
fn user_midi<I: Instrument>() -> (MidiMap, Arc<UserPedals>) {
    midi_map_file::path(I::INFO.name).map_or_else(Default::default, |path| {
        (
            midi_map_file::load(&path, I::PARAMETERS),
            Arc::new(UserPedals::open(path, I::PARAMETERS)),
        )
    })
}

pub struct Player<I: Instrument> {
    slot: AudioEngineSlot<I>,
    cpu: f32,
    pub model_manager: Arc<ModelManager<I>>,
    paths: ModelPaths,
    instrument: Arc<I>,
    transpose: Arc<AtomicI8>,
    pedals: Arc<UserPedals>,
    telemetry: Arc<RemoteTelemetry>,
    /// Boxed to keep `Player` small on the stack across by-value setup and backend handoffs
    /// (`sounding` is 16 KiB across ports and channels; review L5).
    midi: Box<midi::Midi>,
    left: Vec<f32>,
    right: Vec<f32>,
    pub rt_priority: i32,
}
impl<I: RemoteInstrument> Player<I> {
    pub fn use_normal_priority(&mut self) -> std::io::Result<()> {
        let threads = self.slot.engine().threads();
        self.model_manager.set_thread_hook(None);
        self.slot.engine_mut().set_threads(1)?;
        self.slot.engine_mut().set_threads(threads)?;
        self.rt_priority = 0;
        Ok(())
    }
    pub fn new(
        instrument: I,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        let (map, pedals) = user_midi::<I>();
        Self::with_user_midi(
            Arc::new(instrument),
            rate,
            scratch,
            threads,
            priority,
            &map,
            pedals,
        )
    }

    pub fn with_midi_map(
        instrument: I,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
        map: &MidiMap,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        Self::with_user_midi(
            Arc::new(instrument),
            rate,
            scratch,
            threads,
            priority,
            map,
            Arc::default(),
        )
    }
    /// Like [`Self::with_midi_map`], with the player's pedal polarities (T-143).
    pub fn with_user_midi(
        instrument: Arc<I>,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
        map: &MidiMap,
        pedals: Arc<UserPedals>,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        let paths = ModelPaths::default();
        Self::managed(
            Arc::new(ModelManager::new(instrument, paths.scan::<I>())),
            paths,
            rate,
            scratch,
            threads,
            priority,
            map,
            pedals,
        )
    }
    pub fn instrument(&self) -> &Arc<I> {
        &self.instrument
    }
    pub fn transpose(&self) -> &Arc<AtomicI8> {
        &self.transpose
    }
    pub fn pedals(&self) -> &Arc<UserPedals> {
        &self.pedals
    }
    pub fn telemetry(&self) -> &Arc<RemoteTelemetry> {
        &self.telemetry
    }
    pub fn with_models(
        manager: Arc<ModelManager<I>>,
        paths: ModelPaths,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        let (map, pedals) = user_midi::<I>();
        Self::managed(
            manager, paths, rate, scratch, threads, priority, &map, pedals,
        )
    }
    /// An engine activated for `rate` and `scratch` with its worker threads, and the
    /// priority they got (0 when SCHED_FIFO was refused).
    fn prepare_engine(
        model_manager: &ModelManager<I>,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
    ) -> Result<(I::Engine, i32), Box<dyn std::error::Error>> {
        let instrument = model_manager.instrument();
        let mut engine = instrument.engine()?;
        instrument.sync_params();
        engine.activate(instrument, f64::from(rate), scratch)?;
        // As in the plugin: the engine stands where the parameters are, without gliding there.
        engine.initialize_params(instrument);
        engine.apply_params(instrument);
        let guarded = priority <= 0
            || priority::guard_realtime()
                .inspect_err(|error| eprintln!("No real-time priority: {error}"))
                .is_ok();
        let policy = (cfg!(target_os = "linux") && priority > 0 && guarded)
            .then(|| priority::Policy::raise(priority))
            .flatten();
        let rt_priority = if policy.is_some() { priority } else { 0 };
        let workers = engine.set_threads(threads);
        if let Some(policy) = policy {
            policy.restore()?;
        }
        workers?;
        // The workers of a switched-in model need the same priority as the first ones.
        model_manager.set_thread_hook((rt_priority > 0).then(|| -> ThreadHook {
            Arc::new(move |create: &mut dyn FnMut()| {
                let policy = priority::Policy::raise(rt_priority);
                create();
                if let Some(policy) = policy
                    && let Err(error) = policy.restore()
                {
                    eprintln!("Cannot restore the loader's scheduling: {error}");
                }
            })
        }));
        Ok((engine, rt_priority))
    }
    /// Attaches a prepared engine to the manager's audio session.
    fn attach(
        model_manager: &ModelManager<I>,
        engine: I::Engine,
        rate: u32,
        scratch: usize,
        telemetry: &RemoteTelemetry,
    ) -> AudioEngineSlot<I> {
        let instrument = model_manager.instrument().clone();
        let mut slot = model_manager.attach_audio(engine, f64::from(rate), scratch);
        telemetry.engine.publish(&slot.telemetry(0.));
        slot.event(Event::Gain(db_to_gain(
            instrument.store().cells()[I::GAIN].applied_value(),
        )));
        slot.reset();
        slot.engine_mut().apply_params(&instrument);
        for cell in instrument.store().cells() {
            cell.take_host_change();
        }
        slot
    }
    #[allow(clippy::too_many_arguments)]
    fn managed(
        model_manager: Arc<ModelManager<I>>,
        paths: ModelPaths,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
        map: &MidiMap,
        pedals: Arc<UserPedals>,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        let instrument = model_manager.instrument().clone();
        let (engine, rt_priority) =
            Self::prepare_engine(&model_manager, rate, scratch, threads, priority)?;
        let telemetry = Arc::<RemoteTelemetry>::default();
        let slot = Self::attach(&model_manager, engine, rate, scratch, &telemetry);
        let (midi, ports) = midi::Midi::new(map, I::PARAMETERS, pedals.clone());
        Ok((
            Self {
                slot,
                model_manager,
                paths,
                cpu: 0.,
                instrument,
                midi: Box::new(midi),
                pedals,
                transpose: Arc::default(),
                telemetry,
                left: vec![0.; scratch.max(1)],
                right: vec![0.; scratch.max(1)],
                rt_priority,
            },
            ports,
        ))
    }
    /// The same player for another sample rate, buffer or priority (T-112 C): a new engine,
    /// silent, while the instrument, its parameters, the MIDI inputs, the transpose and the
    /// telemetry stay. Call it off the audio thread, with the stream stopped. If the new
    /// engine cannot start, the player comes back unchanged with the error.
    #[allow(
        clippy::type_complexity,
        clippy::result_large_err,
        reason = "rare, off the audio thread: the player comes back so the old setup can play on"
    )]
    pub fn reconfigure(
        self,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
    ) -> Result<Self, (Box<dyn std::error::Error>, Self)> {
        let (engine, rt_priority) =
            match Self::prepare_engine(&self.model_manager, rate, scratch, threads, priority) {
                Ok(prepared) => prepared,
                Err(error) => return Err((error, self)),
            };
        let Self {
            slot,
            model_manager,
            paths,
            instrument,
            transpose,
            pedals,
            telemetry,
            midi,
            ..
        } = self;
        // The manager has one audio session: the old one ends before the new one starts.
        let pedals_held = slot.held_pedals();
        drop(slot);
        let mut slot = Self::attach(&model_manager, engine, rate, scratch, &telemetry);
        // The MIDI side keeps what the inputs last sent, so the engine must match it.
        slot.hold_pedals(pedals_held);
        Ok(Self {
            slot,
            model_manager,
            paths,
            cpu: 0.,
            instrument,
            midi,
            pedals,
            transpose,
            telemetry,
            left: vec![0.; scratch.max(1)],
            right: vec![0.; scratch.max(1)],
            rt_priority,
        })
    }
    /// Change the shift for subsequent MIDI strikes. Held notes keep their sounding keys.
    pub fn set_transpose(&mut self, transpose: i8) {
        use instruments_params::MAX_TRANSPOSE;
        self.midi.transpose = transpose.clamp(-MAX_TRANSPOSE, MAX_TRANSPOSE);
        self.transpose.store(self.midi.transpose, Relaxed);
    }
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        self.render_into(out, channels, |x| x);
    }
    pub fn render_into<T: Copy>(
        &mut self,
        out: &mut [T],
        channels: usize,
        convert: impl Fn(f32) -> T,
    ) {
        let start = std::time::Instant::now();
        self.slot.begin_block();
        self.midi.transpose = self.transpose.load(Relaxed);
        for (index, cell) in self.instrument.store().cells().iter().enumerate() {
            if cell.take_host_change().0 {
                if index == I::GAIN {
                    self.slot
                        .event(Event::Gain(db_to_gain(cell.applied_value())));
                } else {
                    self.instrument.param_changed(index);
                    self.slot
                        .engine_mut()
                        .param_changed(&self.instrument, index);
                }
            }
        }
        // A strike meets the tuning of now, as in the plugin; controllers may move more.
        self.slot.engine_mut().apply_params(&self.instrument);
        self.midi.drain(self.instrument.as_ref(), &mut self.slot);

        self.slot.engine_mut().apply_params(&self.instrument);
        let (mut l, mut r) = (0f32, 0f32);
        if channels > 0 {
            let frames = out.chunks_exact_mut(channels);
            frames.into_remainder().fill(convert(0.));
            for chunk in out.chunks_mut(channels.saturating_mul(self.left.len())) {
                let n = chunk.len() / channels;
                self.slot
                    .render_segment(&mut self.left[..n], &mut self.right[..n]);
                for (i, frame) in chunk.chunks_exact_mut(channels).enumerate() {
                    l = l.max(self.left[i].abs());
                    r = r.max(self.right[i].abs());
                    if channels == 1 {
                        frame[0] = convert((self.left[i] + self.right[i]) * 0.5);
                    } else {
                        frame[0] = convert(self.left[i]);
                        frame[1] = convert(self.right[i]);
                        frame[2..].fill(convert(0.));
                    }
                }
            }
        }
        self.slot.end_block();
        self.telemetry.engine.publish(&self.slot.timed_telemetry(
            start,
            out.len().checked_div(channels).unwrap_or(0),
            &mut self.cpu,
        ));
        // Nonnegative IEEE floats sort in unsigned bit order.
        self.telemetry.peak_left.fetch_max(l.to_bits(), Relaxed);
        self.telemetry.peak_right.fetch_max(r.to_bits(), Relaxed);
        self.instrument
            .publish_telemetry(self.slot.engine(), &self.telemetry);
    }
}
