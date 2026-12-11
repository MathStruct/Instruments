#![deny(unsafe_code)]
mod midi;
#[allow(unsafe_code)]
pub mod priority;
pub mod settings;
pub mod stats;
use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_piano::PianoEngine;
use instruments_piano::model_file::PianoModelV8;
use instruments_piano::params::{GAIN, SharedParams};
use instruments_tuning::MtsClient;
pub use midi::{Input, MAX_PORTS, Ports};
use std::sync::Arc;

pub struct Player {
    engine: PianoEngine,
    params: SharedParams,
    midi: midi::Midi,
    left: Vec<f32>,
    right: Vec<f32>,
    pub rt_priority: i32,
}
impl Player {
    pub fn use_normal_priority(&mut self) -> std::io::Result<()> {
        let threads = self.engine.threads();
        self.engine.set_threads(1)?;
        self.engine.set_threads(threads)?;
        self.rt_priority = 0;
        Ok(())
    }
    pub fn new(
        model: &PianoModelV8,
        params: SharedParams,
        rate: u32,
        scratch: usize,
        threads: usize,
        priority: i32,
    ) -> Result<(Self, Ports), Box<dyn std::error::Error>> {
        let mut engine = PianoEngine::new(model)?;
        if params.recompute.external().is_none() {
            params.recompute.set_external(Arc::new(MtsClient::new()));
        }
        params.sync_recompute();
        engine.activate(f64::from(rate), params.recompute.clone())?;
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
            params.store.cells()[GAIN].applied_value(),
        )));
        engine.reset();
        params.apply_pedal_settings(&mut engine);
        params.apply_sympathetic(&mut engine);
        params.apply_noises(&mut engine);
        let (midi, ports) = midi::Midi::new();
        Ok((
            Self {
                engine,
                params,
                midi,
                left: vec![0.; scratch.max(1)],
                right: vec![0.; scratch.max(1)],
                rt_priority,
            },
            ports,
        ))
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
        self.midi.drain(&self.params, &mut self.engine);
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
