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
pub use instruments::InstrumentChoice;
use instruments_instrument::midi_map_file;
use instruments_instrument::{Engine, Instrument};
use instruments_params::midi_map::MidiMap;
pub use midi::{Input, MAX_PORTS, Ports};

pub struct Player<I: Instrument> {
    engine: I::Engine,
    instrument: I,
    midi: midi::Midi,
    left: Vec<f32>,
    right: Vec<f32>,
    pub rt_priority: i32,
}
impl<I: Instrument> Player<I> {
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
        let (midi, ports) = midi::Midi::new(map, I::PARAMETERS);
        Ok((
            Self {
                engine,
                instrument,
                midi,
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
        self.midi.drain(&self.instrument, &mut self.engine);
        self.engine.begin_block();
        if channels > 0 {
            let frames = out.chunks_exact_mut(channels);
            frames.into_remainder().fill(convert(0.));
            for chunk in out.chunks_mut(channels.saturating_mul(self.left.len())) {
                let n = chunk.len() / channels;
                self.engine
                    .render_segment(&mut self.left[..n], &mut self.right[..n]);
                for (i, frame) in chunk.chunks_exact_mut(channels).enumerate() {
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
    }
}
