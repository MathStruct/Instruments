//! The audio thread: turns CLAP events into DSP events at their sample offsets and renders.

use clack_extensions::params::PluginAudioProcessorParams;
use clack_extensions::thread_pool::HostThreadPool;
use clack_plugin::events::Match;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::ExternalPoolHandle;

use crate::params::GuiChanges;
pub use instruments_piano::shape_velocity;
use instruments_piano::travel;

use crate::notes::{EditorChange, EditorCursor, End, NoteTable};
use crate::params::{
    GAIN, HALF_PEDAL_END, HALF_PEDAL_START, HARDEST_TOUCH, PARAM_COUNT, PEDAL_NOISE, RELEASE_NOISE,
    SOFT_DEPTH, SYMPATHETIC, VELOCITY_CURVE, param_index,
};
use crate::{PianoMainThread, PianoShared};

/// The audio processor of one plugin instance. Lives on the audio thread between `activate` and
/// `deactivate`; everything it needs (the piano engine with its coefficients for the host's
/// rate) is allocated in `activate`, on the main thread.
pub struct PianoAudioProcessor<'a> {
    host: HostAudioProcessorHandle<'a>,
    shared: &'a PianoShared,
    pool: Option<(HostThreadPool, &'a ExternalPoolHandle)>,
    engine: PianoEngine,
    /// The gain the processor currently uses, in dB (to detect changes from other threads).
    gain_db: f32,
    /// Who holds which key: host addresses and the editor (T-043, T-046).
    notes: Box<NoteTable>,
    /// The editor's strikes applied so far (T-046 D1).
    editor: EditorCursor,
}

impl<'a> PluginAudioProcessor<'a, PianoShared, PianoMainThread<'a>> for PianoAudioProcessor<'a> {
    fn activate(
        host: HostAudioProcessorHandle<'a>,
        main_thread: &PianoMainThread,
        shared: &'a PianoShared,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let mut engine = PianoEngine::new(shared.model).map_err(|e| {
            eprintln!("{}: cannot play the piano model: {e}", crate::PLUGIN_NAME);
            PluginError::Message("Cannot play the piano model")
        })?;
        shared.params.sync_recompute();
        main_thread.warn_if_stretch_unavailable();
        engine
            .activate(config.sample_rate, shared.params.recompute.clone())
            .map_err(|e| {
                eprintln!(
                    "{}: cannot start the coefficient worker: {e}",
                    crate::PLUGIN_NAME
                );
                PluginError::Message("Cannot start the piano coefficient worker")
            })?;
        let gain_db = shared.params.store.cells()[GAIN].value();
        engine.event(Event::Gain(db_to_gain(gain_db)));
        engine.reset(); // start at the target gain, no fade-in
        engine.set_sympathetic_amount(
            shared.params.store.cells()[SYMPATHETIC].applied_value() / 100.0,
        );
        let pool = host.get_extension::<HostThreadPool>().map(|extension| {
            let n = crate::testing::max_tasks();
            let handle = shared.pools[n - 1].get_or_init(|| ExternalPoolHandle::new(n));
            shared
                .active_pool
                .store(n as u8, std::sync::atomic::Ordering::Release);
            (extension, handle.as_ref())
        });
        let mut processor = Self {
            pool,
            host,
            shared,
            engine,
            gain_db,
            notes: Box::default(),
            editor: shared.editor_notes.cursor(),
        };
        shared.params.apply_noises(&mut processor.engine);
        Ok(processor)
    }

    fn process(
        &mut self,
        _process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        let mut port = audio
            .output_port(0)
            .ok_or(PluginError::Message("No output port"))?;
        let mut channels = port
            .channels()?
            .into_f32()
            .ok_or(PluginError::Message("Expected f32 output"))?;
        let stereo = channels.channel_count() > 1;
        let (mut first, mut rest) = channels.split_at_mut(1);
        let left = first
            .channel_mut(0)
            .ok_or(PluginError::Message("Expected at least one output channel"))?;
        let mut right = if stereo { rest.channel_mut(0) } else { None };

        self.engine.begin_block();
        let epochs = self.sync_params(events.output);
        self.shared.params.apply_pedal_settings(&mut self.engine);
        self.shared.params.apply_sympathetic(&mut self.engine);
        self.shared.params.apply_noises(&mut self.engine);

        // The editor's notes start the block (T-046 D1).
        let shared = self.shared;
        let mut cursor = std::mem::take(&mut self.editor);
        shared
            .editor_notes
            .drain(&mut cursor, |change| self.apply_editor(change));
        self.editor = cursor;

        let mut changes = ParamChanges::default();
        let mut rendered = 0;
        for batch in events.input.batch() {
            for event in batch.events() {
                self.handle_event(event, &epochs, &mut changes);
            }
            // CLAP requires ordered timestamps. Apply a late event at the current
            // cursor when a host violates that contract, without repeating any samples.
            let end = batch
                .next_batch_first_sample()
                .unwrap_or(left.len())
                .clamp(rendered, left.len());
            let range = rendered..end;
            rendered = end;
            match right.as_deref_mut() {
                Some(right) => self.render_segment(&mut left[range.clone()], &mut right[range]),
                None => {
                    let mut scratch = [0.; 64];
                    for chunk in left[range].chunks_mut(64) {
                        let n = chunk.len();
                        self.render_segment(chunk, &mut scratch[..n]);
                    }
                }
            }
        }
        // One load observation per host block, however many segments it was split into.
        self.engine.end_block();

        self.shared.view.publish_keys(&self.engine);
        self.shared.view.publish_peaks(left, right.as_deref());

        if changes.gain {
            self.shared.params.store.cells()[GAIN].publish_from_audio(self.gain_db, epochs[GAIN]);
        }
        if changes.gain || changes.recompute || self.shared.params.store.needs_gui_flush() {
            self.host.request_callback(); // Main thread repaints or schedules another flush.
        }

        Ok(if self.engine.is_active() {
            ProcessStatus::Continue
        } else {
            ProcessStatus::Sleep
        })
    }

    fn deactivate(self, _main_thread: &PianoMainThread<'a>) {
        // Dropping the engine here joins its coefficient worker on the main thread.
        self.shared
            .active_pool
            .store(0, std::sync::atomic::Ordering::Release);
        drop(self);
    }

    fn stop_processing(&mut self) {
        self.engine.event(Event::AllNotesOff);
        self.notes.clear();
        self.shared.view.publish_keys(&self.engine);
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.notes.clear();
        self.shared.view.publish_keys(&self.engine);
    }
}

impl PianoAudioProcessor<'_> {
    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        if let Some((pool, handle)) = self.pool {
            self.engine
                .render_segment_with_external(left, right, handle, |n| {
                    pool.request_exec(&mut self.host, n as u32).is_ok()
                });
        } else {
            self.engine.render_segment(left, right);
        }
    }
    fn apply_gain(&mut self, db: f32) {
        self.gain_db = self.shared.params.store.cells()[GAIN].desc().clamp(db);
        self.engine.event(Event::Gain(db_to_gain(self.gain_db)));
    }

    /// Takes each host flag and snapshots its epoch before applying input automation.
    fn sync_params(&mut self, output: &mut OutputEvents) -> [u32; PARAM_COUNT] {
        let params = &self.shared.params;
        let epochs = std::array::from_fn(|index| {
            let cell = &params.store.cells()[index];
            let (changed, since) = cell.take_host_change();
            if changed && index == GAIN {
                self.apply_gain(cell.applied_value());
            }
            since
        });
        params.sync_recompute();
        params.emit_gui_changes(output, |db| self.apply_gain(db));
        epochs
    }

    fn strike(&mut self, key: u8, velocity: f32, address: Pckn) {
        if self.shared.params.is_filtered(key) || !self.notes.strike_host(key, address) {
            return;
        }
        self.strike_engine(key, velocity);
    }

    fn strike_engine(&mut self, key: u8, velocity: f32) {
        let cells = self.shared.params.store.cells();
        let curve = cells[VELOCITY_CURVE].applied_value();
        let hardest = cells[HARDEST_TOUCH].applied_value();
        let velocity =
            shape_velocity(velocity.max(f32::MIN_POSITIVE), curve, hardest).max(f32::MIN_POSITIVE); // a shaped positive strike can underflow
        self.engine.event(Event::NoteOn { key, velocity });
    }

    /// A strike and/or release from the editor (T-046): its own holder of the key, shaped
    /// and filtered like host notes.
    fn apply_editor(&mut self, change: EditorChange) {
        let EditorChange { key, strike, held } = change;
        if let Some(velocity) = strike
            && !self.shared.params.is_filtered(key)
        {
            self.notes.strike_editor(key);
            self.strike_engine(key, f32::from(velocity) / 127.0);
        }
        if !held && self.notes.release_editor(key) {
            self.engine.event(Event::NoteOff { key });
        }
    }

    fn end_notes(&mut self, target: Pckn, choke: bool) {
        let engine = &mut self.engine;
        self.notes.end_host(target, choke, |key, end| match end {
            End::Choke => engine.choke(key),
            End::Release => engine.event(Event::NoteOff { key }),
        });
    }

    fn handle_event(
        &mut self,
        event: &UnknownEvent,
        epochs: &[u32; PARAM_COUNT],
        changes: &mut ParamChanges,
    ) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Match::Specific(key @ 0..=127) = e.key() {
                    // CLAP allows velocity zero. Use the engine's lowest positive strike.
                    self.strike(key as u8, e.velocity() as f32, e.pckn());
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => self.end_notes(e.pckn(), false),
            Some(CoreEventSpace::NoteChoke(e)) => self.end_notes(e.pckn(), true),
            Some(CoreEventSpace::Midi(e)) => {
                let [status, data1, data2] = e.data();
                let key = data1 & 0x7f;
                let channel = u16::from(status & 0x0f);
                let address = Pckn::new(e.port_index(), channel, u16::from(key), Match::All);
                match status & 0xF0 {
                    0x90 if data2 > 0 => self.strike(key, data2 as f32 / 127.0, address),
                    0x80 | 0x90 => self.end_notes(address, false),
                    // the pedals (T-010): sustain and soft by travel, sostenuto on/off
                    0xB0 if data1 == 64 => self.engine.event(Event::Sustain(travel(data2))),
                    0xB0 if data1 == 66 => self.engine.event(Event::Sostenuto(data2 >= 64)),
                    0xB0 if data1 == 67 => self.engine.event(Event::Soft(travel(data2))),
                    // reset all controllers: the pedals up
                    0xB0 if data1 == 121 => {
                        for e in [
                            Event::Sustain(0.0),
                            Event::Sostenuto(false),
                            Event::Soft(0.0),
                        ] {
                            self.engine.event(e);
                        }
                    }
                    // all sound off, all notes off
                    0xB0 if data1 == 120 || data1 == 123 => {
                        self.engine.event(Event::AllNotesOff);
                        self.notes.clear();
                    }
                    _ => {}
                }
            }
            Some(CoreEventSpace::ParamValue(e)) => {
                if let Some(index) = e.param_id().and_then(param_index) {
                    let value = e.value() as f32;
                    if index == GAIN {
                        self.apply_gain(value);
                        changes.gain = true;
                    } else {
                        let params = &self.shared.params;
                        params.store.cells()[index].publish_from_audio(value, epochs[index]);
                        params.update_recompute(index);
                        changes.recompute = true;
                        if matches!(index, HALF_PEDAL_START | HALF_PEDAL_END | SOFT_DEPTH) {
                            self.shared.params.apply_pedal_settings(&mut self.engine);
                        }
                        if index == SYMPATHETIC {
                            self.shared.params.apply_sympathetic(&mut self.engine);
                        }
                        if matches!(index, RELEASE_NOISE | PEDAL_NOISE) {
                            self.shared.params.apply_noises(&mut self.engine);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct ParamChanges {
    gain: bool,
    recompute: bool,
}

impl PluginAudioProcessorParams for PianoAudioProcessor<'_> {
    /// Parameter changes while active but not processing.
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        let epochs = self.sync_params(output);
        let mut changes = ParamChanges::default();
        for event in input {
            self.handle_event(event, &epochs, &mut changes);
        }
        if changes.gain {
            self.shared.params.store.cells()[GAIN].publish_from_audio(self.gain_db, epochs[GAIN]);
        }
        if changes.gain || changes.recompute || self.shared.params.store.needs_gui_flush() {
            self.host.request_callback();
        }
    }
}
