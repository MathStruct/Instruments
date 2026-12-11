//! Piano parameter descriptions and their CLAP and coefficient-worker adapters.

use std::ffi::{CStr, CString};
use std::io::{Read, Write as _};
use std::sync::atomic::Ordering;

use crate::PianoMainThread;
use clack_extensions::log::{HostLog, LogSeverity};
use clack_extensions::params::*;
use clack_extensions::state::PluginStateImpl;
use clack_plugin::events::event_types::{
    ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent,
};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use instruments_params::{Class, GuiEvent, ParamStore, Scale, Snapshot};
#[cfg(test)]
use instruments_piano::dsp::Settings;
pub use instruments_piano::params::*;
pub fn param_index(id: ClapId) -> Option<usize> {
    instruments_piano::params::param_index(id.get())
}

pub(crate) trait GuiChanges {
    fn emit_gui_changes(&self, output: &mut OutputEvents, apply_gain: impl FnMut(f32));
}
impl GuiChanges for SharedParams {
    fn emit_gui_changes(&self, output: &mut OutputEvents, mut apply_gain: impl FnMut(f32)) {
        self.store.emit_gui_changes(
            |index, event| {
                let id = ClapId::new(PARAMETERS.entries()[index].id);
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
                if index == GAIN {
                    apply_gain(value);
                } else {
                    self.update_recompute(index);
                }
            },
        );
    }
}

impl PluginMainThreadParams for PianoMainThread<'_> {
    fn count(&self) -> u32 {
        PARAM_COUNT as u32
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        if let Some(param) = PARAMETERS.entries().get(param_index as usize) {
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
        let index = param_index(param_id)?;
        Some(f64::from(self.shared.params.store.cells()[index].value()))
    }

    fn value_to_text(
        &self,
        param_id: ClapId,
        value: f64,
        writer: &mut ParamDisplayWriter,
    ) -> std::fmt::Result {
        let index = param_index(param_id).ok_or(std::fmt::Error)?;
        PARAMETERS.entries()[index].format(value, writer)
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        PARAMETERS.entries()[param_index(param_id)?].parse(text.to_str().ok()?)
    }

    /// Parameter changes while the audio processor is not active.
    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        let params = &self.shared.params;
        params.emit_gui_changes(output, |_| {});
        for event in input {
            if let Some(CoreEventSpace::ParamValue(event)) = event.as_core_event()
                && let Some(index) = event.param_id().and_then(param_index)
            {
                params.store.cells()[index].set_from_host(event.value() as f32);
                if PARAMETERS.entries()[index].class == Class::Recompute {
                    params.update_recompute(index);
                }
            }
        }
        self.warn_if_stretch_unavailable();
        if params.store.needs_gui_flush() {
            self.host.request_callback();
        }
    }
}

impl PluginStateImpl for PianoMainThread<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        let mut snapshot = crate::presets::export_snapshot(&self.shared.params, self.shared.model);
        snapshot.theme = self.shared.theme.load(Ordering::Relaxed).into();
        snapshot.editor_size = self.shared.editor_size.kept();
        let bytes = snapshot.to_state(EDIT_LIMITS).ok_or(PluginError::Message(
            "Instruments Piano state exceeds the format limits",
        ))?;
        output.write_all(&bytes)?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut bytes = Vec::new();
        input
            .take((ParamStore::MAX_STATE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        let snapshot = Snapshot::from_state(EDIT_LIMITS, &bytes, LEGACY_STATE).ok_or(
            PluginError::Message("Unknown or corrupt Instruments Piano state"),
        )?;
        self.apply_snapshot(&snapshot).map_err(|error| {
            eprintln!("{}: state not loaded: {error}", crate::PLUGIN_NAME);
            PluginError::Message("Invalid Scala tuning in the Instruments Piano state")
        })?;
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

impl PianoMainThread<'_> {
    /// One warning line in the host's log, or on stderr without one.
    fn log_warning(&self, message: String) {
        if message == STRETCH_WARNING && self.warned_missing_b.replace(true) {
            return;
        }
        let message = CString::new(message.replace('\0', " ")).unwrap();
        if let Some(log) = self.host.get_extension::<HostLog>() {
            log.log(self.host.as_shared(), LogSeverity::Warning, &message);
        } else {
            eprintln!("{}", message.to_string_lossy());
        }
    }

    pub(crate) fn warn_if_stretch_unavailable(&self) {
        if self.shared.params.stretch_unavailable(self.shared.model) {
            self.log_warning(STRETCH_WARNING.into());
        }
    }

    /// Apply either project state or a preset, with the same worker and host notifications.
    /// A Scala tuning that does not parse refuses the whole snapshot, before anything changes.
    pub(crate) fn apply_snapshot(
        &self,
        snapshot: &Snapshot,
    ) -> Result<crate::presets::ApplyReport, String> {
        let (report, warnings) =
            crate::presets::apply_snapshot(&self.shared.params, self.shared.model, snapshot)?;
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
#[cfg(test)]
mod tests {

    /// The editor's default egui fonts lack symbols such as ♯ and ♭ (shown as boxes in Reaper,
    /// T-018); names, units and labels stay within Latin-1, which they cover.
    #[test]
    fn parameter_text_uses_characters_the_editor_font_has() {
        for help in NOTE_HELP.into_iter().chain(STRING_HELP) {
            assert!(help.chars().all(|c| u32::from(c) <= 255));
        }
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

    #[test]
    fn sustain_and_a4_gui_edits_send_clap_gestures_and_reach_the_worker() {
        let params = SharedParams::default();
        for (index, id, value) in [(SUSTAIN, SUSTAIN_ID, 2.0), (A4, A4_ID, 450.0)] {
            let cell = &params.store.cells()[index];
            assert!(cell.set_gesture(true));
            cell.set_from_gui(value);
            let mut events = EventBuffer::new();
            params.emit_gui_changes(&mut events.as_output(), |_| panic!("unexpected Gain"));
            assert!(cell.set_gesture(false));
            params.emit_gui_changes(&mut events.as_output(), |_| panic!("unexpected Gain"));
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

        let params = SharedParams::default();
        params.store.cells()[A4].set_from_gui(450.0);
        let mut output = LoadDuringPush(&params);
        params.emit_gui_changes(&mut OutputEvents::from_buffer(&mut output), |_| {});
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
