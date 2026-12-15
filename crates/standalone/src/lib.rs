#![deny(unsafe_code)]
#[cfg(target_os = "linux")]
pub mod ble_bluez;
pub mod ble_midi;
mod midi;
#[allow(unsafe_code)]
pub mod priority;
pub mod settings;
pub mod stats;
use instruments_dsp::{Event, Processor, db_to_gain};
mod instruments;
pub use instruments::{InstrumentChoice, RemoteInstrument};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicI8, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed},
};
pub mod web;
#[derive(Default)]
pub struct RemoteTelemetry {
    pub held: [AtomicU64; 2],
    pub sounding: [AtomicU64; 2],
    pub sustain: AtomicU8,
    pub sostenuto: AtomicBool,
    pub soft: AtomicU8,
    pub peak_left: AtomicU32,
    pub peak_right: AtomicU32,
}
impl RemoteTelemetry {
    pub fn take_peaks(&self) -> [f32; 2] {
        [&self.peak_left, &self.peak_right].map(|p| f32::from_bits(p.swap(0, Relaxed)))
    }
}
use instruments_instrument::midi_map_file;
use instruments_instrument::{Engine, Instrument};
use instruments_params::midi_map::MidiMap;
pub use midi::{Input, MAX_PORTS, Ports};

pub struct Player<I: Instrument> {
    engine: I::Engine,
    instrument: Arc<I>,
    transpose: Arc<AtomicI8>,
    telemetry: Arc<RemoteTelemetry>,
    midi: midi::Midi,
    left: Vec<f32>,
    right: Vec<f32>,
    pub rt_priority: i32,
}
impl<I: RemoteInstrument> Player<I> {
    pub fn use_normal_priority(&mut self) -> std::io::Result<()> {
        let threads = self.engine.threads();
        self.engine.set_threads(1)?;
        self.engine.set_threads(threads)?;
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
        let map = midi_map_file::path(I::INFO.name).map_or_else(MidiMap::new, |path| {
            midi_map_file::load(&path, I::PARAMETERS)
        });
        Self::with_midi_map(instrument, rate, scratch, threads, priority, &map)
    }

    pub fn with_midi_map(
        instrument: I,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
        map: &MidiMap,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        Self::with_shared(
            Arc::new(instrument),
            rate,
            scratch,
            threads,
            priority,
            map,
            Arc::default(),
            Arc::default(),
        )
    }
    pub fn instrument(&self) -> &Arc<I> {
        &self.instrument
    }
    pub fn transpose(&self) -> &Arc<AtomicI8> {
        &self.transpose
    }
    pub fn telemetry(&self) -> &Arc<RemoteTelemetry> {
        &self.telemetry
    }
    #[allow(clippy::too_many_arguments)]
    pub fn with_shared(
        instrument: Arc<I>,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
        map: &MidiMap,
        transpose: Arc<AtomicI8>,
        telemetry: Arc<RemoteTelemetry>,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        let mut engine = instrument.engine()?;
        instrument.sync_params();
        engine.activate(&instrument, f64::from(rate), scratch)?;
        let policy = (cfg!(target_os = "linux") && priority > 0)
            .then(|| priority::Policy::raise(priority))
            .flatten();
        let rt_priority = if policy.is_some() { priority } else { 0 };
        let workers = engine.set_threads(threads);
        if let Some(policy) = policy {
            policy.restore()?;
        }
        workers?;
        engine.event(Event::Gain(db_to_gain(
            instrument.store().cells()[I::GAIN].applied_value(),
        )));
        engine.reset();
        engine.apply_params(&instrument);
        for cell in instrument.store().cells() {
            cell.take_host_change();
        }
        let (midi, ports) = midi::Midi::new(map, I::PARAMETERS);
        Ok((
            Self {
                engine,
                instrument,
                midi,
                transpose,
                telemetry,
                left: vec![0.; scratch.max(1)],
                right: vec![0.; scratch.max(1)],
                rt_priority,
            },
            ports,
        ))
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
        self.midi.transpose = self.transpose.load(Relaxed);
        for (index, cell) in self.instrument.store().cells().iter().enumerate() {
            if cell.take_host_change().0 {
                if index == I::GAIN {
                    self.engine
                        .event(Event::Gain(db_to_gain(cell.applied_value())));
                } else {
                    self.instrument.param_changed(index);
                    self.engine.param_changed(&self.instrument, index);
                }
            }
        }
        self.midi.drain(self.instrument.as_ref(), &mut self.engine);
        self.engine.begin_block();
        self.engine.apply_params(&self.instrument);
        let (mut l, mut r) = (0f32, 0f32);
        if channels > 0 {
            let frames = out.chunks_exact_mut(channels);
            frames.into_remainder().fill(convert(0.));
            for chunk in out.chunks_mut(channels.saturating_mul(self.left.len())) {
                let n = chunk.len() / channels;
                self.engine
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
        self.engine.end_block();
        // Nonnegative IEEE floats sort in unsigned bit order.
        self.telemetry.peak_left.fetch_max(l.to_bits(), Relaxed);
        self.telemetry.peak_right.fetch_max(r.to_bits(), Relaxed);
        self.instrument
            .publish_telemetry(&self.engine, &self.telemetry);
    }
}
