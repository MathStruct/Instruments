//! Shared egui widgets and the interface between the editor shell and instrument panels.

#![deny(unsafe_code)]

mod controls;
pub mod drawbars;
mod midi;
pub use midi::{MidiMapping, cancel_midi_menu, finish_midi_frame, pedal_menu};
pub mod i18n;
pub mod keyboards;
pub mod texts;

pub use texts::{UiString, UiText, describe, describe_param, describe_template};
pub mod meter;
pub mod models;
mod outline;
pub mod palette;
pub mod panels;
pub mod size;
pub mod slider;
#[doc(hidden)]
pub mod testing;
pub mod tunings;
pub mod wordmark;

use std::time::Duration;

use egui::Ui;
use instruments_params::midi_map::{InvertedPedals, Pedal};
use instruments_params::{ParamStore, ParamTable};
/// Parameter values and gesture notifications served by a local store or a WebSocket mirror.
pub trait ParamAccess {
    fn param_disabled_reason(&self, _index: usize) -> Option<String> {
        None
    }
    fn table(&self) -> ParamTable;
    fn value(&self, index: usize) -> f32;
    fn set(&self, index: usize, value: f32);
    /// Returns true when the active gesture state changes.
    fn set_gesture(&self, index: usize, active: bool) -> bool;
    fn finish_gestures(&self) -> bool {
        let mut changed = false;
        for index in 0..self.table().entries().len() {
            changed |= self.set_gesture(index, false);
        }
        changed
    }
}

impl ParamAccess for ParamStore {
    fn table(&self) -> ParamTable {
        self.table()
    }
    fn value(&self, index: usize) -> f32 {
        self.cells()[index].value()
    }
    fn set(&self, index: usize, value: f32) {
        self.cells()[index].set_from_gui(value);
    }
    fn set_gesture(&self, index: usize, active: bool) -> bool {
        self.cells()[index].set_gesture(active)
    }
}

pub use controls::{
    configure, control, control_section, control_sections, control_with_detail, eyebrow,
    finish_gestures, pill, switch_pill, theme_toggle,
};
use meter::Meter;
use palette::Palette;
use size::WidthClass;

/// Host notifications from the editor thread.
pub trait EditorHost: Send + Sync {
    fn request_flush(&self);
    fn request_process(&self);
    fn request_callback(&self);
    /// Schedules a dirty notification on the host's main thread.
    fn mark_dirty(&self);
    fn midi(&self) -> Option<&dyn MidiMapping> {
        None
    }
    /// The pedals whose polarity the player inverted (T-143), `None` where they cannot be.
    fn inverted_pedals(&self) -> Option<InvertedPedals> {
        None
    }
    fn set_pedal_inverted(&self, _pedal: Pedal, _inverted: bool) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Play,
    Edit,
}

/// Shared state for drawing an instrument panel.
pub struct Frame<'a> {
    pub host: &'a dyn EditorHost,
    pub palette: Palette,
    pub class: WidthClass,
    pub tab: Tab,
    pub meters: &'a mut [Meter; 2],
    pub params: &'a dyn ParamAccess,
}

/// The instrument's part of an open editor.
pub trait InstrumentEditor: Send {
    fn title(&self) -> &str;
    fn details(&self) -> &str;
    /// Reads the latest telemetry and reports whether it needs a faster repaint.
    fn update(&mut self) -> bool;
    fn dock_height(&self) -> f32;
    fn dock(&mut self, ui: &mut Ui, frame: Frame<'_>);
    fn play(&mut self, ui: &mut Ui, frame: Frame<'_>);
    fn edit(&mut self, ui: &mut Ui, frame: Frame<'_>);
    /// Takes a tab switch requested while drawing the instrument's panels.
    fn take_tab_request(&mut self) -> Option<Tab> {
        None
    }
    /// The editor switched tab or opened or closed Details or Presets: close popups that belong
    /// to the old view.
    fn view_changed(&mut self) {}
    fn release_notes(&mut self);
}

pub const FRAME_INTERVAL: Duration = Duration::from_millis(33);
const IDLE_INTERVAL: Duration = Duration::from_millis(250);

pub fn repaint_interval(
    meters_active: [bool; 2],
    instrument_active: bool,
    pointer_over: bool,
) -> Duration {
    if meters_active.into_iter().any(|active| active) || instrument_active || pointer_over {
        FRAME_INTERVAL
    } else {
        IDLE_INTERVAL
    }
}

#[cfg(test)]
mod texts_tests;
