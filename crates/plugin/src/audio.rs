//! The audio thread: turns CLAP events into DSP events at their sample offsets and renders.

use clack_extensions::params::PluginAudioProcessorParams;
use clack_extensions::thread_pool::HostThreadPool;
use clack_plugin::events::event_types::ParamValueEvent;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::{Event as _, EventFlags, Match};
use clack_plugin::prelude::*;
use instruments_dsp::parallel::ExternalPoolHandle;
use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_instrument::{Engine, VelocityPrefix, pedal_event};
use instruments_params::midi_map::{Message, Pedal, PedalInputs};
use std::sync::atomic::Ordering;

use crate::gui::Editor;
use crate::midi::AudioMidi;
use crate::notes::{End, NoteTable};
use crate::params::emit_gui_changes;
use crate::{InstrumentMainThread, InstrumentShared, plugin_name};
use instruments_instrument::editor_notes::{EditorChange, EditorCursor};

/// The audio processor of one plugin instance. Lives on the audio thread between `activate` and
/// `deactivate`; everything it needs (the instrument engine with its coefficients for the host's
/// rate) is allocated in `activate`, on the main thread.
pub(crate) struct InstrumentAudioProcessor<'a, I: Editor> {
    host: HostAudioProcessorHandle<'a>,
    shared: &'a InstrumentShared<I>,
    pool: Option<(HostThreadPool, &'a ExternalPoolHandle)>,
    slot: instruments_instrument::AudioEngineSlot<I>,
    cpu: f32,
    midi: AudioMidi,
    velocity_prefix: VelocityPrefix,
    pedals: PedalInputs<1>,
    transpose: i8,
    epochs: Box<[u32]>,
    /// The gain the processor currently uses, in dB (to detect changes from other threads).
    gain_db: f32,
    /// Who holds which key: host addresses and the editor (T-043, T-046).
    notes: Box<NoteTable>,
    /// The editor's strikes applied so far (T-046 D1).
    editor: EditorCursor,
}

impl<'a, I: Editor> PluginAudioProcessor<'a, InstrumentShared<I>, InstrumentMainThread<'a, I>>
    for InstrumentAudioProcessor<'a, I>
{
    fn activate(
        host: HostAudioProcessorHandle<'a>,
        main_thread: &InstrumentMainThread<I>,
        shared: &'a InstrumentShared<I>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let instrument = shared.instrument.as_ref();
        instrument.sync_params();
        main_thread.warn_if_needed();
        let mut slot = shared
            .model_manager
            .activate(config.sample_rate, config.max_frames_count as usize)
            .map_err(|e| {
                eprintln!("{}: {e}", plugin_name::<I>());
                PluginError::Message("Cannot activate the instrument engine")
            })?;
        let latency = shared.model_manager.active_latency_samples();
        shared.model_manager.take_latency_changed();
        let previous = shared.reported_latency.swap(latency, Ordering::Relaxed);
        shared.active.store(true, Ordering::Release);
        shared.meters.publish(&slot.telemetry(0.));
        if latency != previous
            && let Some(ext) = main_thread
                .host
                .get_extension::<clack_extensions::latency::HostLatency>()
        {
            ext.changed(&main_thread.host);
        }
        let gain_db = instrument.store().cells()[I::GAIN].value();
        slot.event(Event::Gain(db_to_gain(gain_db)));
        slot.reset(); // start at the target gain, no fade-in

        let pool = host.get_extension::<HostThreadPool>().map(|extension| {
            let n = crate::testing::max_tasks();
            let handle = shared.pools[n - 1].get_or_init(|| ExternalPoolHandle::new(n));
            shared
                .active_pool
                .store(n as u8, std::sync::atomic::Ordering::Release);
            (extension, handle.as_ref())
        });
        Ok(Self {
            pool,
            host,
            shared,
            slot,
            cpu: 0.,
            transpose: 0,
            midi: shared.midi.activate(),
            velocity_prefix: VelocityPrefix::default(),
            pedals: PedalInputs::new(shared.midi.pedals.load()),
            epochs: vec![0; instrument.store().cells().len()].into_boxed_slice(),
            gain_db,
            notes: Box::default(),
            editor: shared.editor_notes.cursor(),
        })
    }

    fn process(
        &mut self,
        _process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        self.transpose = self
            .shared
            .transpose
            .load(std::sync::atomic::Ordering::Relaxed);
        if self.midi.swap_table() {
            self.host.request_callback();
        }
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

        let start = std::time::Instant::now();
        let before = self.slot.installed_generation();
        let latency = self.shared.model_manager.active_latency_samples();
        self.slot
            .set_offline(self.shared.offline.load(Ordering::Acquire));
        self.slot.begin_block();
        self.sync_params(events.output);
        self.slot.engine_mut().apply_params(&self.shared.instrument);

        // A polarity the player changed (T-143) moves a pedal that has reported its state.
        let inverted = self.shared.midi.pedals.load();
        for pedal in Pedal::ALL {
            if let Some(position) = self.pedals.set_inverted(pedal, inverted[pedal as usize]) {
                self.slot.event(pedal_event(pedal, position));
            }
        }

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
                self.handle_event(event, &mut changes, events.output);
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
        self.slot.end_block();
        self.shared
            .meters
            .publish(&self.slot.timed_telemetry(start, left.len(), &mut self.cpu));
        if before != self.slot.installed_generation()
            || latency != self.shared.model_manager.active_latency_samples()
            || self.shared.model_manager.switch_committed()
        {
            self.host.request_callback();
        }

        I::publish_editor_state(&self.shared.editor_state, self.slot.engine());
        self.shared.peaks.publish_peaks(left, right.as_deref());

        if changes.gain {
            self.shared.instrument.store().cells()[I::GAIN]
                .publish_from_audio(self.gain_db, self.epochs[I::GAIN]);
        }
        if changes.gain
            || changes.recompute
            || changes.learned
            || self.shared.instrument.store().needs_gui_flush()
        {
            self.host.request_callback(); // Main thread repaints or schedules another flush.
        }

        Ok(
            if self.slot.engine().is_active() || self.shared.model_manager.loading() {
                ProcessStatus::Continue
            } else {
                ProcessStatus::Sleep
            },
        )
    }

    fn deactivate(self, _main_thread: &InstrumentMainThread<'a, I>) {
        // Dropping the engine here joins its coefficient worker on the main thread.
        self.shared
            .active_pool
            .store(0, std::sync::atomic::Ordering::Release);
        self.shared.active.store(false, Ordering::Release);
        self.shared.meters.publish(&Default::default());
        self.shared.midi.deactivate();
        drop(self);
    }

    fn stop_processing(&mut self) {
        self.slot.event(Event::AllNotesOff);
        self.notes.clear();
        self.velocity_prefix.clear();
        self.pedals.clear();
        I::publish_editor_state(&self.shared.editor_state, self.slot.engine());
    }

    fn reset(&mut self) {
        self.slot.reset();
        self.notes.clear();
        self.velocity_prefix.clear();
        self.pedals.clear();
        I::publish_editor_state(&self.shared.editor_state, self.slot.engine());
    }
}

impl<I: Editor> InstrumentAudioProcessor<'_, I> {
    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        if let Some((pool, handle)) = self.pool {
            self.slot
                .render_segment_with_external(left, right, handle, |n| {
                    pool.request_exec(&mut self.host, n as u32).is_ok()
                });
        } else {
            self.slot.render_segment(left, right);
        }
    }
    fn apply_gain(&mut self, db: f32) {
        self.gain_db = self.shared.instrument.store().cells()[I::GAIN]
            .desc()
            .clamp(db);
        self.slot.event(Event::Gain(db_to_gain(self.gain_db)));
    }

    /// Takes each host flag and snapshots its epoch before applying input automation.
    fn sync_params(&mut self, output: &mut OutputEvents) {
        let instrument = self.shared.instrument.as_ref();
        for (index, cell) in instrument.store().cells().iter().enumerate() {
            let (changed, since) = cell.take_host_change();
            if changed && index == I::GAIN {
                self.apply_gain(cell.applied_value());
            } else if changed {
                // Also with the old value: a loaded state is a command to a switch.
                self.slot.engine_mut().param_changed(instrument, index);
            }
            self.epochs[index] = since;
        }
        instrument.sync_params();
        emit_gui_changes(instrument, output, |index, value| {
            if index == I::GAIN {
                self.apply_gain(value);
            } else {
                self.slot.engine_mut().param_changed(instrument, index);
            }
        });
    }

    fn strike(&mut self, key: u8, velocity: f32, address: Pckn) {
        // A note without a channel plays the first keyboard.
        let channel = match address.channel {
            Match::Specific(channel) => channel as u8 & 15,
            Match::All => 0,
        };
        let next = self
            .shared
            .instrument
            .route_key(channel, key, self.transpose);
        self.notes
            .release_moved(address, next, |key| self.slot.event(Event::NoteOff { key }));
        if let Some(key) = next
            && self.notes.strike_host(key, address)
        {
            self.strike_engine(key, velocity);
        }
    }

    fn strike_engine(&mut self, key: u8, velocity: f32) {
        let velocity = self
            .shared
            .instrument
            .shape_velocity(velocity.max(f32::MIN_POSITIVE))
            .max(f32::MIN_POSITIVE); // a shaped positive strike can underflow
        self.slot.event(Event::NoteOn { key, velocity });
    }

    /// A strike and/or release from the editor (T-046): its own holder of the key, shaped
    /// and filtered like host notes.
    fn apply_editor(&mut self, change: EditorChange) {
        let EditorChange { key, strike, held } = change;
        if let Some(velocity) = strike
            && self.shared.instrument.accepts_key(key)
        {
            self.notes.strike_editor(key);
            self.strike_engine(key, f32::from(velocity) / 127.0);
        }
        if !held && self.notes.release_editor(key) {
            self.slot.event(Event::NoteOff { key });
        }
    }

    fn end_notes(&mut self, target: Pckn, choke: bool) {
        let engine = &mut self.slot;
        self.notes.end_host(target, choke, |key, end| match end {
            End::Choke => engine.choke(key),
            End::Release => engine.event(Event::NoteOff { key }),
        });
    }

    fn apply_param(&mut self, index: usize, value: f32, changes: &mut ParamChanges) {
        if index == I::GAIN {
            self.apply_gain(value);
            changes.gain = true;
        } else {
            let instrument = self.shared.instrument.as_ref();
            instrument.store().cells()[index].publish_from_audio(value, self.epochs[index]);
            instrument.param_changed(index);
            self.slot.engine_mut().param_changed(instrument, index);
            changes.recompute = true;
        }
    }

    fn map_midi(
        &mut self,
        message: Message,
        time: u32,
        changes: &mut ParamChanges,
        output: &mut OutputEvents,
    ) {
        if self.midi.report(&self.shared.midi, message) {
            changes.learned = true;
        }
        let mut targets = self.midi.targets(message);
        let mut mapped = false;
        while let Some(index) = self.midi.next_target(&mut targets) {
            mapped = true;
            let cell = &self.shared.instrument.store().cells()[index];
            let current = if index == I::GAIN {
                self.gain_db
            } else {
                cell.applied_value()
            };
            if let Some(value) = self.midi.value(index, message, current) {
                self.apply_param(index, value, changes);
                let event = ParamValueEvent::new(
                    time,
                    ClapId::new(cell.desc().id),
                    Pckn::match_all(),
                    f64::from(value),
                )
                .with_flags(EventFlags::IS_LIVE);
                let _ = output.try_push(event);
            }
        }
        if !mapped && let Some((index, value)) = instruments_instrument::expression::<I>(message) {
            self.apply_param(index, value, changes);
            let id = ClapId::new(I::PARAMETERS.entries()[index].id);
            let event = ParamValueEvent::new(time, id, Pckn::match_all(), f64::from(value))
                .with_flags(EventFlags::IS_LIVE);
            let _ = output.try_push(event);
        }
    }

    fn handle_event(
        &mut self,
        event: &UnknownEvent,
        changes: &mut ParamChanges,
        output: &mut OutputEvents,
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
                    0x80 | 0x90 => {
                        let velocity = self.velocity_prefix.take(status & 0x0f, data2);
                        if status & 0xF0 == 0x90 && data2 > 0 {
                            self.strike(key, velocity, address);
                        } else {
                            self.end_notes(address, false);
                        }
                    }
                    0xB0 if data1 == 88 => self.velocity_prefix.set(status & 0x0f, data2),
                    0xB0 if let Some(pedal) = Pedal::from_cc(data1) => {
                        let position = self.pedals.set(pedal, 0, data2);
                        self.slot.event(pedal_event(pedal, position));
                    }
                    // reset all controllers: the pedals up and velocity prefix cleared (CA-031)
                    0xB0 if data1 == 121 => {
                        self.velocity_prefix.clear();
                        self.pedals.clear();
                        for pedal in Pedal::ALL {
                            self.slot.event(pedal_event(pedal, 0));
                        }
                    }
                    // all sound off: silence at once, the pedals up and velocity prefix cleared
                    0xB0 if data1 == 120 => {
                        self.velocity_prefix.clear();
                        self.pedals.clear();
                        self.slot.event(Event::AllNotesOff);
                        self.notes.clear();
                    }
                    // all notes off, also implied by the omni and mono/poly modes (T-119): the
                    // keys go up and ring on as the pedals let them
                    0xB0 if (123..=127).contains(&data1) => {
                        let slot = &mut self.slot;
                        self.notes
                            .release_all(|key| slot.event(Event::NoteOff { key }));
                    }
                    _ => {}
                }
                if let Some(message) = Message::from_bytes(e.data()) {
                    self.map_midi(message, e.time(), changes, output);
                }
            }
            Some(CoreEventSpace::ParamValue(e)) => {
                if let Some(index) = e.param_id().and_then(|id| I::PARAMETERS.index(id.get())) {
                    self.apply_param(index, e.value() as f32, changes);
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
    learned: bool,
}

impl<I: Editor> PluginAudioProcessorParams for InstrumentAudioProcessor<'_, I> {
    /// Parameter changes while active but not processing.
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        self.transpose = self
            .shared
            .transpose
            .load(std::sync::atomic::Ordering::Relaxed);
        self.sync_params(output);
        let mut changes = ParamChanges::default();
        for event in input {
            self.handle_event(event, &mut changes, output);
        }
        if changes.gain {
            self.shared.instrument.store().cells()[I::GAIN]
                .publish_from_audio(self.gain_db, self.epochs[I::GAIN]);
        }
        if changes.gain
            || changes.recompute
            || changes.learned
            || self.shared.instrument.store().needs_gui_flush()
        {
            self.host.request_callback();
        }
    }
}
