//! CLAP adapters for parameter changes and project state.

use std::ffi::{CStr, CString};
use std::io::{Read, Write as _};
use std::sync::atomic::Ordering;

use crate::{InstrumentMainThread, gui::Editor, plugin_name};
use clack_extensions::log::{HostLog, LogSeverity};
use clack_extensions::params::*;
use clack_extensions::state::PluginStateImpl;
use clack_plugin::events::event_types::{
    ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent,
};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use instruments_instrument::{
    Instrument,
    presets::ApplyReport,
    state::{self, State},
};
use instruments_params::{Class, GuiEvent, ParamStore, Scale, Snapshot};
pub(crate) fn emit_gui_changes<I: Instrument>(
    instrument: &I,
    output: &mut OutputEvents,
    mut accepted: impl FnMut(usize, f32),
) {
    instrument.store().emit_gui_changes(
        |index, event| {
            let id = ClapId::new(I::PARAMETERS.entries()[index].id);
            match event {
                GuiEvent::Begin => output.try_push(ParamGestureBeginEvent::new(0, id)),
                GuiEvent::Value(value) => output.try_push(ParamValueEvent::new(
                    0,
                    id,
                    Pckn::match_all(),
                    f64::from(value),
                )),
                GuiEvent::End => output.try_push(ParamGestureEndEvent::new(0, id)),
            }
            .is_ok()
        },
        |index, value| {
            if index != I::GAIN {
                instrument.param_changed(index);
            }
            accepted(index, value);
        },
    );
}

impl<I: Editor> PluginMainThreadParams for InstrumentMainThread<'_, I> {
    fn count(&self) -> u32 {
        I::PARAMETERS.entries().len() as u32
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        if let Some(param) = I::PARAMETERS.entries().get(param_index as usize) {
            let mut flags = ParamInfoFlags::empty();
            if param.automatable {
                flags |= ParamInfoFlags::IS_AUTOMATABLE;
            }
            if param.scale == Scale::Integer {
                flags |= ParamInfoFlags::IS_STEPPED;
            }
            if !param.labels.is_empty() {
                flags |= ParamInfoFlags::IS_STEPPED | ParamInfoFlags::IS_ENUM;
            }
            info.set(&ParamInfo {
                id: ClapId::new(param.id),
                flags,
                cookie: Default::default(),
                name: param.name.as_bytes(),
                module: param.group.as_bytes(),
                min_value: f64::from(param.min),
                max_value: f64::from(param.max),
                default_value: f64::from(param.default),
            });
        }
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        let index = I::PARAMETERS.index(param_id.get())?;
        Some(f64::from(
            self.shared.instrument.store().cells()[index].value(),
        ))
    }

    fn value_to_text(
        &self,
        param_id: ClapId,
        value: f64,
        writer: &mut ParamDisplayWriter,
    ) -> std::fmt::Result {
        let index = I::PARAMETERS.index(param_id.get()).ok_or(std::fmt::Error)?;
        I::PARAMETERS.entries()[index].format(value, writer)
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        I::PARAMETERS.entries()[I::PARAMETERS.index(param_id.get())?].parse(text.to_str().ok()?)
    }

    /// Parameter changes while the audio processor is not active.
    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        let instrument = self.shared.instrument.as_ref();
        emit_gui_changes(instrument, output, |_, _| {});
        for event in input {
            if let Some(CoreEventSpace::ParamValue(event)) = event.as_core_event()
                && let Some(index) = event
                    .param_id()
                    .and_then(|id| I::PARAMETERS.index(id.get()))
            {
                instrument.store().cells()[index].set_from_host(event.value() as f32);
                if I::PARAMETERS.entries()[index].class == Class::Recompute {
                    instrument.param_changed(index);
                }
            }
        }
        self.warn_if_needed();
        if instrument.store().needs_gui_flush() {
            self.host.request_callback();
        }
    }
}

impl<I: Editor> PluginStateImpl for InstrumentMainThread<'_, I> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        let mut snapshot = self.shared.model_manager.snapshot();
        snapshot.theme = self.shared.theme.load(Ordering::Relaxed).into();
        snapshot.editor_size = self.shared.editor_size.kept();
        snapshot.transpose = self.shared.transpose.load(Ordering::Relaxed);
        snapshot.midi = self.shared.midi.project();
        let bytes = snapshot.to_state(I::EDIT_LIMITS).ok_or_else(|| {
            std::io::Error::other(format!(
                "{} state exceeds the format limits",
                plugin_name::<I>()
            ))
        })?;
        output.write_all(&state::wrap(I::INFO.id, &bytes)?)?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut bytes = Vec::new();
        const MAX_BYTES: usize = ParamStore::MAX_STATE_BYTES + state::MAX_HEADER_BYTES;
        input
            .take((MAX_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(state_error::<I>)?;
        if bytes.len() > MAX_BYTES {
            return Err(state_error::<I>("state exceeds the format limits"));
        }
        let payload = match state::unwrap(&bytes).map_err(state_error::<I>)? {
            State::Wrapped(id, payload) if id == I::INFO.id => payload,
            State::Wrapped(id, _) => {
                return Err(state_error::<I>(format!("state belongs to {id:?}")));
            }
            State::Bare(payload) if I::BARE_STATE => payload,
            State::Bare(_) => return Err(state_error::<I>("missing instrument state envelope")),
        };
        let snapshot = Snapshot::from_state(I::EDIT_LIMITS, payload, I::LEGACY_STATE)
            .ok_or_else(|| state_error::<I>("unknown or corrupt state payload"))?;
        self.apply_snapshot(&snapshot, true)
            .map_err(state_error::<I>)?;
        self.shared
            .transpose
            .store(snapshot.transpose, Ordering::Relaxed);
        self.shared.midi.restore(snapshot.midi);
        if self.shared.midi.service() {
            self.host.as_shared().request_process();
        }
        // This project load is newer than anything the editor queued earlier: the stale GUI
        // import must not clobber it from `on_main_thread`.
        self.shared.pending_import.lock().unwrap().take();
        self.shared.import_feedback.lock().unwrap().take();
        self.shared
            .theme
            .store(snapshot.theme as u8, Ordering::Relaxed);
        self.shared.editor_size.restore(snapshot.editor_size);
        if self.gui.borrow().is_none() {
            self.gui_host_size.set(None);
        }
        Ok(())
    }
}

impl<I: Editor> InstrumentMainThread<'_, I> {
    /// One warning line in the host's log, or on stderr without one.
    fn log_warning(&self, message: String) {
        if self
            .shared
            .instrument
            .notice()
            .is_some_and(|notice| notice == message)
            && self.warned_notice.replace(true)
        {
            return;
        }
        let message = CString::new(message.replace('\0', " ")).unwrap();
        if let Some(log) = self.host.get_extension::<HostLog>() {
            log.log(self.host.as_shared(), LogSeverity::Warning, &message);
        } else {
            eprintln!("{}", message.to_string_lossy());
        }
    }

    pub(crate) fn warn_if_needed(&self) {
        if let Some(notice) = self.shared.instrument.notice() {
            self.log_warning(notice.into());
        }
    }

    /// Apply either project state or a preset, with the same worker and host notifications.
    /// A Scala tuning that does not parse refuses the whole snapshot, before anything changes.
    pub(crate) fn apply_snapshot(
        &self,
        snapshot: &Snapshot,
        preserve_missing: bool,
    ) -> Result<ApplyReport, String> {
        I::validate_preset(snapshot)?;
        let manager = &self.shared.model_manager;
        let (report, warnings) = if preserve_missing {
            manager.apply_snapshot(snapshot)?
        } else {
            manager.apply_preset_snapshot(snapshot)?
        };
        if manager.loading() && self.shared.active.load(Ordering::Acquire) {
            self.host.as_shared().request_process();
        }
        for warning in warnings {
            self.log_warning(warning);
        }
        if let Some(host_params) = self.host.get_extension::<HostParams>() {
            host_params.rescan(&self.host, ParamRescanFlags::VALUES);
        }
        if let Some(gui) = self.gui.borrow().as_ref() {
            gui.request_repaint();
        }
        Ok(report)
    }
}
fn state_error<I: Instrument>(error: impl std::fmt::Display) -> PluginError {
    let message = format!("{}: state not loaded: {error}", plugin_name::<I>());
    eprintln!("{message}");
    std::io::Error::new(std::io::ErrorKind::InvalidData, message).into()
}
#[cfg(test)]
mod tests {

    /// The editor's default egui fonts lack symbols such as ♯ and ♭ (shown as boxes in Reaper,
    /// T-018); names, units and labels stay within Latin-1, which they cover.
    #[test]
    fn parameter_text_uses_characters_the_editor_font_has() {
        for desc in PARAMETERS
            .entries()
            .iter()
            .chain(NOTE_FIELDS.entries())
            .chain(STRING_FIELDS.entries())
        {
            for text in [desc.name, desc.group, desc.unit]
                .into_iter()
                .chain(desc.labels.iter().copied())
            {
                assert!(
                    text.chars().all(|c| u32::from(c) <= 0xFF),
                    "{text:?} of parameter {} has a character outside Latin-1",
                    desc.id
                );
            }
        }
    }
    use super::*;
    use clack_plugin::events::io::{EventBuffer, OutputEventBuffer, TryPushError};
    use instruments_piano::{Piano, dsp::Settings, params::*};

    #[test]
    fn sustain_and_a4_gui_edits_send_clap_gestures_and_reach_the_worker() {
        let piano = Piano::new().unwrap();
        let params = piano.params();
        for (index, id, value) in [(SUSTAIN, SUSTAIN_ID, 2.0), (A4, A4_ID, 450.0)] {
            let cell = &params.store.cells()[index];
            assert!(cell.set_gesture(true));
            cell.set_from_gui(value);
            let mut events = EventBuffer::new();
            let mut accepted = Vec::new();
            emit_gui_changes(&piano, &mut events.as_output(), |i, x| {
                accepted.push((i, x))
            });
            assert!(cell.set_gesture(false));
            emit_gui_changes(&piano, &mut events.as_output(), |i, x| {
                accepted.push((i, x))
            });
            assert_eq!(accepted, [(index, value)]);
            let id = ClapId::new(id);
            let mut events = events.iter();
            assert_eq!(
                events
                    .next()
                    .unwrap()
                    .as_event::<ParamGestureBeginEvent>()
                    .unwrap()
                    .param_id(),
                Some(id)
            );
            let event = events
                .next()
                .unwrap()
                .as_event::<ParamValueEvent>()
                .unwrap();
            assert_eq!(event.param_id(), Some(id));
            assert_eq!(event.value(), f64::from(value));
            assert_eq!(
                events
                    .next()
                    .unwrap()
                    .as_event::<ParamGestureEndEvent>()
                    .unwrap()
                    .param_id(),
                Some(id)
            );
            assert!(events.next().is_none());
        }
        assert_eq!(
            params.recompute.settings(),
            Settings {
                sustain: 2.0,
                a4_hz: 450.0,
                ..Settings::default()
            }
        );
    }

    /// A command to a switch counts also where it already stands (the pedal may have turned it).
    #[test]
    fn a_gui_edit_to_the_same_value_reaches_the_engine() {
        use instruments_tonewheel_organ::{Tonewheel, params::ROTARY_SPEED};
        let organ = Tonewheel::new().unwrap();
        let cell = &organ.store().cells()[ROTARY_SPEED];
        let value = cell.value();
        cell.set_from_gui(value);
        let mut events = EventBuffer::new();
        let mut accepted = Vec::new();
        emit_gui_changes(&organ, &mut events.as_output(), |i, x| {
            accepted.push((i, x))
        });
        assert_eq!(accepted, [(ROTARY_SPEED, value)]);
    }

    #[test]
    fn state_load_during_a4_emit_keeps_the_loaded_worker_setting() {
        struct LoadDuringPush<'a>(&'a SharedParams);

        impl OutputEventBuffer for LoadDuringPush<'_> {
            fn try_push(&mut self, event: &UnknownEvent) -> Result<(), TryPushError> {
                if event.as_event::<ParamValueEvent>().is_some() {
                    let mut state = vec![2];
                    for value in [-3.0f32, 1.0, 435.0] {
                        state.extend(value.to_le_bytes());
                    }
                    assert!(self.0.store.load_state(EDIT_LIMITS, &state, LEGACY_STATE));
                    self.0.sync_recompute();
                }
                Ok(())
            }
        }

        let piano = Piano::new().unwrap();
        let params = piano.params();
        params.store.cells()[A4].set_from_gui(450.0);
        let mut output = LoadDuringPush(params);
        emit_gui_changes(
            &piano,
            &mut OutputEvents::from_buffer(&mut output),
            |_, _| {},
        );
        assert_eq!(params.store.cells()[A4].applied_value(), 435.0);
        assert_eq!(params.recompute.settings().a4_hz, 435.0);
    }

    /// T-049 D4, D5: what a followed master, a Scala scale and its mapping leave without effect.
    #[test]
    fn inactive_tuning_controls_follow_the_active_source() {
        let params = SharedParams::default();
        let cells = params.store.cells();
        assert!((PARTIAL_FMAX_HZ..=ADAPTIVE_QUALITY).all(|i| is_inactive(i, cells, false, false)));
        cells[QUALITY_LEVEL].set_from_gui(4.);
        cells[SYMPATHETIC_PARTIALS].set_from_gui(0.);
        assert!(is_inactive(SYMPATHETIC_RATE, cells, false, false));
        assert!(is_inactive(SYMPATHETIC_FMAX_HZ, cells, false, false));
        cells[SYMPATHETIC_PARTIALS].set_from_gui(16.);
        let inactive = |mts, mapping| {
            (0..PARAM_COUNT)
                .filter(|&index| is_inactive(index, cells, mts, mapping))
                .collect::<Vec<_>>()
        };
        assert_eq!(inactive(false, false), [] as [usize; 0]);
        assert_eq!(inactive(false, true), [] as [usize; 0]);
        assert_eq!(
            inactive(true, false),
            [A4, TUNING, STRETCH, TEMPERAMENT, ROOT]
        );
        cells[TUNING].set_from_gui(Settings::TUNING_SCALA as f32);
        assert_eq!(inactive(false, false), [STRETCH, TEMPERAMENT, ROOT]);
        assert_eq!(inactive(false, true), [A4, STRETCH, TEMPERAMENT, ROOT]);
        assert_eq!(
            inactive(true, true),
            [A4, TUNING, STRETCH, TEMPERAMENT, ROOT]
        );
    }
}
