//! T-043's counted atomic words, independently maintained for each parameter.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::ParamDesc;

/// Low word: f32 bits, or a reserved NaN encoding for an empty pending GUI slot.
const VALUE: u64 = 0xFFFF_FFFF;
const NO_GUI_VALUE: u32 = u32::MAX;
/// In the applied word: a host-side write the audio thread still needs to take.
const HOST_CHANGED: u64 = 1 << 32;
/// In the applied word: the main thread's write count. In the GUI word: the edit count.
const COUNT_SHIFT: u32 = 33;

fn count_of(word: u64) -> u32 {
    (word >> COUNT_SHIFT) as u32
}

fn with_count(count: u32, word: u64) -> u64 {
    (u64::from(count & (u32::MAX >> 1)) << COUNT_SHIFT) | (word & (HOST_CHANGED | VALUE))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GuiEvent {
    Begin,
    Value(f32),
    End,
}

/// One parameter's applied value, pending editor edit, and gesture state.
///
/// Audio-thread writes use a single compare-exchange. A newer main-thread write keeps its
/// value and flag, and a newer GUI edit stays pending even if it has the same value.
#[derive(Debug)]
pub struct ParamCell {
    desc: &'static ParamDesc,
    help: Option<&'static str>,
    applied: AtomicU64,
    pending: AtomicU64,
    gui_gesture: AtomicBool,
    gesture_reported: AtomicBool,
}

impl ParamCell {
    pub(crate) fn new(desc: &'static ParamDesc) -> Self {
        Self {
            desc,
            help: None,
            applied: AtomicU64::new(u64::from(desc.default.to_bits())),
            pending: AtomicU64::new(u64::from(NO_GUI_VALUE)),
            gui_gesture: AtomicBool::new(false),
            gesture_reported: AtomicBool::new(false),
        }
    }

    pub(crate) fn with_help(mut self, help: Option<&'static str>) -> Self {
        self.help = help;
        self
    }

    pub fn help(&self) -> Option<&'static str> {
        self.help
    }

    pub fn desc(&self) -> &'static ParamDesc {
        self.desc
    }

    /// The value visible to the editor, host queries, and state saves.
    pub fn value(&self) -> f32 {
        match self.pending.load(Ordering::Acquire) as u32 {
            NO_GUI_VALUE => self.applied_value(),
            pending => f32::from_bits(pending),
        }
    }

    pub fn applied_value(&self) -> f32 {
        f32::from_bits(self.applied.load(Ordering::Acquire) as u32)
    }

    /// Main-thread host write (inactive flush or state load). Does not notify the host.
    pub fn set_from_host(&self, value: f32) {
        let value = u64::from(self.desc.clamp(value).to_bits()) | HOST_CHANGED;
        let _ = self
            .applied
            .try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                Some(with_count(count_of(word).wrapping_add(1), value))
            });
    }

    pub fn host_epoch(&self) -> u32 {
        count_of(self.applied.load(Ordering::Acquire))
    }

    /// A state load also supersedes any pending GUI value. Call on the main thread.
    pub fn load_value(&self, value: f32) {
        self.set_gui_word(NO_GUI_VALUE);
        self.set_from_host(value);
    }

    /// Writes back what the audio thread applied, provided no main-thread write intervened.
    pub fn publish_from_audio(&self, value: f32, since: u32) {
        let word = self.applied.load(Ordering::Acquire);
        if count_of(word) != since {
            return;
        }
        let _ = self.applied.compare_exchange(
            word,
            (word & !VALUE) | u64::from(self.desc.clamp(value).to_bits()),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    /// Takes the host flag and snapshots the write count in one atomic step.
    pub fn take_host_change(&self) -> (bool, u32) {
        let word = self.applied.fetch_and(!HOST_CHANGED, Ordering::AcqRel);
        (word & HOST_CHANGED != 0, count_of(word))
    }

    /// Queues an editor value for the host. Call from the editor with a flush request.
    pub fn set_from_gui(&self, value: f32) {
        self.set_gui_word(self.desc.clamp(value).to_bits());
    }

    fn set_gui_word(&self, value: u32) {
        let _ = self
            .pending
            .try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                Some(with_count(count_of(word).wrapping_add(1), u64::from(value)))
            });
    }

    pub fn set_gesture(&self, active: bool) -> bool {
        self.gui_gesture.swap(active, Ordering::AcqRel) != active
    }

    pub fn needs_gui_flush(&self) -> bool {
        self.pending.load(Ordering::Acquire) as u32 != NO_GUI_VALUE
            || self.gui_gesture.load(Ordering::Acquire)
                != self.gesture_reported.load(Ordering::Relaxed)
    }

    pub(crate) fn emit_gui_change(&self, push: &mut impl FnMut(GuiEvent) -> bool) -> Option<f32> {
        // Read before the pending word: a state load clears it before changing the applied word.
        let since = self.host_epoch();
        let pending = self.pending.load(Ordering::Acquire);
        let pending_value = pending as u32;
        let gesture = self.gui_gesture.load(Ordering::Acquire);
        let mut reported = self.gesture_reported.load(Ordering::Relaxed);

        // A click or keyboard edit may have ended before the host schedules a callback.
        if (gesture || pending_value != NO_GUI_VALUE) && !reported {
            if !push(GuiEvent::Begin) {
                return None;
            }
            self.gesture_reported.store(true, Ordering::Relaxed);
            reported = true;
        }

        let mut applied = None;
        if pending_value != NO_GUI_VALUE {
            let value = f32::from_bits(pending_value);
            if !push(GuiEvent::Value(value)) {
                return None;
            }
            self.publish_from_audio(value, since);
            // Clears only the edit this event carried. A newer edit or load advanced the count.
            let _ = self.pending.compare_exchange(
                pending,
                (pending & !VALUE) | u64::from(NO_GUI_VALUE),
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            applied = Some(value);
        }

        if !gesture && reported && push(GuiEvent::End) {
            self.gesture_reported.store(false, Ordering::Relaxed);
        }
        applied
    }
}
