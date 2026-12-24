//! Lock-free transport from the editor to the audio thread (T-046 D1).
//! Each key has an atomic word `[strike count u16, velocity u8, held bit]` and a dirty bit
//! the audio thread swaps to zero each block. A release can never be lost, so no note sticks.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const HELD: u32 = 1;

/// The editor's held keys, written by the editor, read by the audio thread.
pub struct EditorNotes {
    /// By sounding key code: MIDI keys, and the codes above 127 of further keyboards (O-005).
    keys: [AtomicU32; 256],
    dirty: [AtomicU64; 4],
}

impl Default for EditorNotes {
    fn default() -> Self {
        Self {
            keys: std::array::from_fn(|_| AtomicU32::new(0)),
            dirty: Default::default(),
        }
    }
}

/// A change of one key the audio thread applies: a strike (if any) first, then a release if
/// the editor no longer holds the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorChange {
    pub key: u8,
    /// MIDI velocity 1..=127 of a new strike.
    pub strike: Option<u8>,
    pub held: bool,
}

/// The audio thread's view of the last strike counts it applied.
pub struct EditorCursor {
    counts: [u16; 256],
}

impl Default for EditorCursor {
    fn default() -> Self {
        Self { counts: [0; 256] }
    }
}

impl EditorNotes {
    /// Strikes `key` with a MIDI velocity, also when the editor already holds it.
    /// Not called on the audio thread (it may retry).
    pub fn press(&self, key: u8, velocity: u8) {
        let velocity = u32::from(velocity.clamp(1, 127)) << 8;
        let _ =
            self.keys[usize::from(key)].try_update(Ordering::Release, Ordering::Relaxed, |state| {
                let count = (state >> 16).wrapping_add(1) & 0xffff;
                Some(count << 16 | velocity | HELD)
            });
        self.mark(key);
    }

    /// Lets go of every key the editor holds; true if it held any.
    pub fn release_all(&self) -> bool {
        let mut any = false;
        for key in 0..=255 {
            any |= self.release(key);
        }
        any
    }

    /// Lets go of `key`; true if the editor held it.
    pub fn release(&self, key: u8) -> bool {
        let held = self.keys[usize::from(key)].fetch_and(!HELD, Ordering::Release) & HELD != 0;
        if held {
            self.mark(key);
        }
        held
    }

    fn mark(&self, key: u8) {
        self.dirty[usize::from(key / 64)].fetch_or(1 << (key % 64), Ordering::Release);
    }

    /// A cursor that treats every key as released and every strike so far as applied (on
    /// `activate`: the editor's keys start released, T-046 D3).
    pub fn cursor(&self) -> EditorCursor {
        for word in &self.dirty {
            word.store(0, Ordering::Relaxed);
        }
        EditorCursor {
            counts: std::array::from_fn(|key| {
                (self.keys[key].load(Ordering::Acquire) >> 16) as u16
            }),
        }
    }

    /// Calls `apply` for each key changed since the last call. Real-time safe.
    pub fn drain(&self, cursor: &mut EditorCursor, mut apply: impl FnMut(EditorChange)) {
        for (word_index, word) in self.dirty.iter().enumerate() {
            let mut bits = word.swap(0, Ordering::Acquire);
            while bits != 0 {
                let bit = bits.trailing_zeros();
                bits &= bits - 1;
                let key = (word_index * 64) as u8 + bit as u8;
                let state = self.keys[usize::from(key)].load(Ordering::Acquire);
                let count = (state >> 16) as u16;
                let strike =
                    (count != cursor.counts[usize::from(key)]).then_some((state >> 8) as u8);
                cursor.counts[usize::from(key)] = count;
                apply(EditorChange {
                    key,
                    strike,
                    held: state & HELD != 0,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(notes: &EditorNotes, cursor: &mut EditorCursor) -> Vec<EditorChange> {
        let mut out = Vec::new();
        notes.drain(cursor, |change| out.push(change));
        out
    }

    fn change(key: u8, strike: Option<u8>, held: bool) -> EditorChange {
        EditorChange { key, strike, held }
    }

    #[test]
    fn editor_strike_release_and_a_tap_within_one_block() {
        let notes = EditorNotes::default();
        let mut cursor = notes.cursor();
        assert!(changes(&notes, &mut cursor).is_empty());
        notes.press(60, 90);
        assert_eq!(changes(&notes, &mut cursor), [change(60, Some(90), true)]);
        assert!(
            changes(&notes, &mut cursor).is_empty(),
            "the dirty set is cleared"
        );
        notes.release(60);
        assert_eq!(changes(&notes, &mut cursor), [change(60, None, false)]);
        // A tap within one block: strike, then release.
        notes.press(100, 127);
        notes.release(100);
        assert_eq!(
            changes(&notes, &mut cursor),
            [change(100, Some(127), false)]
        );
        // Strikes on several keys, in key order; a repeated strike of a held key re-strikes.
        notes.press(64, 40);
        notes.press(1, 50);
        assert_eq!(
            changes(&notes, &mut cursor),
            [change(1, Some(50), true), change(64, Some(40), true)]
        );
        notes.press(64, 41);
        assert_eq!(changes(&notes, &mut cursor), [change(64, Some(41), true)]);
        // Releasing what is not held changes nothing.
        notes.release(2);
        assert!(changes(&notes, &mut cursor).is_empty());
    }

    #[test]
    fn a_new_cursor_starts_with_everything_released_and_applied() {
        let notes = EditorNotes::default();
        notes.press(60, 90);
        let mut cursor = notes.cursor();
        assert!(changes(&notes, &mut cursor).is_empty());
        notes.release(60);
        assert_eq!(changes(&notes, &mut cursor), [change(60, None, false)]);
    }

    #[test]
    fn velocity_is_kept_in_midi_range() {
        let notes = EditorNotes::default();
        let mut cursor = notes.cursor();
        notes.press(60, 0);
        notes.press(61, 200);
        assert_eq!(
            changes(&notes, &mut cursor),
            [change(60, Some(1), true), change(61, Some(127), true)]
        );
    }

    #[test]
    fn the_strike_count_wraps_without_losing_a_strike() {
        let notes = EditorNotes::default();
        let mut cursor = notes.cursor();
        for _ in 0..70_000 {
            notes.press(60, 90);
            assert_eq!(changes(&notes, &mut cursor), [change(60, Some(90), true)]);
        }
    }
}
