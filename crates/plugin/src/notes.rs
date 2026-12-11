//! Who holds which key (T-043, T-046): the host's note addresses and the editor's notes.
//!
//! [`NoteTable`] is the audio thread's bookkeeping: up to [`ADDRESSES_PER_KEY`] distinct host
//! addresses per physical key, plus one editor slot (T-046 D2). A key is released in the engine
//! when the last holder of either source lets go. Host note-offs and chokes never end an editor
//! note, and the editor never ends a host note; [`NoteTable::clear`] (all notes off, stop,
//! reset) ends both.
//!
//! [`EditorNotes`] carries the editor's held keys to the audio thread (T-046 D1): per key an
//! atomic word `[strike count u16, velocity u8, held bit]` and a dirty set of keys the audio
//! thread swaps to zero each block. A release can never be lost, so no note sticks.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use clack_plugin::events::{Match, Pckn};

/// Bounded storage for distinct host note addresses sharing a physical key.
pub(crate) const ADDRESSES_PER_KEY: usize = 32;

#[derive(Clone, Copy)]
struct NoteAddress {
    address: Pckn,
    held: bool,
}

/// What the engine must do for a key after a host note ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Release,
    Choke,
}

/// Per-key note ownership on the audio thread.
pub(crate) struct NoteTable {
    /// Released addresses stay for chokes while their shared resonator may still ring.
    host: [[Option<NoteAddress>; ADDRESSES_PER_KEY]; 128],
    editor: [bool; 128],
}

impl Default for NoteTable {
    fn default() -> Self {
        Self {
            host: [[None; ADDRESSES_PER_KEY]; 128],
            editor: [false; 128],
        }
    }
}

impl NoteTable {
    /// Records a host strike; false if the key is full of distinct held addresses (ignored).
    pub(crate) fn strike_host(&mut self, key: u8, address: Pckn) -> bool {
        let notes = &mut self.host[usize::from(key & 127)];
        let slot = notes
            .iter()
            .position(|note| note.is_some_and(|note| note.address == address))
            .or_else(|| notes.iter().position(Option::is_none))
            .or_else(|| {
                notes
                    .iter()
                    .position(|note| note.is_some_and(|note| !note.held))
            });
        if let Some(slot) = slot {
            notes[slot] = Some(NoteAddress {
                address,
                held: true,
            });
        }
        slot.is_some()
    }

    /// Ends the host notes matching `target`; `end` is called for each key the engine must
    /// release or choke (none while another holder, host or editor, still holds it).
    pub(crate) fn end_host(&mut self, target: Pckn, choke: bool, mut end: impl FnMut(u8, End)) {
        let keys = match target.key {
            Match::Specific(key @ 0..=127) => usize::from(key)..usize::from(key) + 1,
            Match::Specific(_) => return,
            Match::All => 0..self.host.len(),
        };
        for key in keys {
            let notes = &mut self.host[key];
            let mut matched = false;
            for slot in notes.iter_mut() {
                if let Some(note) = slot
                    && (note.held || choke)
                    && target.matches(&note.address)
                    && (target.note_id.is_all() || target.note_id == note.address.note_id)
                {
                    matched = true;
                    if choke {
                        *slot = None;
                    } else {
                        note.held = false;
                    }
                }
            }
            if matched && !self.editor[key] && !notes.iter().flatten().any(|note| note.held) {
                if choke {
                    notes.fill(None);
                    end(key as u8, End::Choke);
                } else {
                    end(key as u8, End::Release);
                }
            }
        }
    }

    /// Records that the editor holds `key` (a strike follows in the engine).
    pub(crate) fn strike_editor(&mut self, key: u8) {
        self.editor[usize::from(key & 127)] = true;
    }

    /// The editor lets go of `key`; true if the engine must release it (no host address holds
    /// it, and the editor held it).
    pub(crate) fn release_editor(&mut self, key: u8) -> bool {
        let key = usize::from(key & 127);
        let was_held = std::mem::replace(&mut self.editor[key], false);
        was_held && !self.host[key].iter().flatten().any(|note| note.held)
    }

    /// Forgets every holder (all notes off, stop processing, reset).
    pub(crate) fn clear(&mut self) {
        self.host.fill([None; ADDRESSES_PER_KEY]);
        self.editor.fill(false);
    }
}

const HELD: u32 = 1;

/// The editor's held keys, written by the editor (main thread), read by the audio thread.
pub(crate) struct EditorNotes {
    keys: [AtomicU32; 128],
    dirty: [AtomicU64; 2],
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
pub(crate) struct EditorChange {
    pub(crate) key: u8,
    /// MIDI velocity 1..=127 of a new strike.
    pub(crate) strike: Option<u8>,
    pub(crate) held: bool,
}

/// The audio thread's view of the last strike counts it applied.
pub(crate) struct EditorCursor {
    counts: [u16; 128],
}

impl Default for EditorCursor {
    fn default() -> Self {
        Self { counts: [0; 128] }
    }
}

impl EditorNotes {
    /// Strikes `key` (MIDI) with a MIDI velocity, also when the editor already holds it.
    /// Not called on the audio thread (it may retry).
    pub(crate) fn press(&self, key: u8, velocity: u8) {
        let key = key & 127;
        let velocity = u32::from(velocity.clamp(1, 127)) << 8;
        let _ =
            self.keys[usize::from(key)].try_update(Ordering::Release, Ordering::Relaxed, |state| {
                let count = (state >> 16).wrapping_add(1) & 0xffff;
                Some(count << 16 | velocity | HELD)
            });
        self.mark(key);
    }

    /// Lets go of every key the editor holds; true if it held any.
    pub(crate) fn release_all(&self) -> bool {
        let mut any = false;
        for key in 0..128 {
            any |= self.release(key);
        }
        any
    }

    /// Lets go of `key` (MIDI); true if the editor held it.
    pub(crate) fn release(&self, key: u8) -> bool {
        let key = key & 127;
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
    pub(crate) fn cursor(&self) -> EditorCursor {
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
    pub(crate) fn drain(&self, cursor: &mut EditorCursor, mut apply: impl FnMut(EditorChange)) {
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

    fn address(key: u16, id: u32) -> Pckn {
        Pckn::new(0u16, 0u16, key, id)
    }

    fn ends(table: &mut NoteTable, target: Pckn, choke: bool) -> Vec<(u8, End)> {
        let mut out = Vec::new();
        table.end_host(target, choke, |key, end| out.push((key, end)));
        out
    }

    #[test]
    fn editor_and_host_on_one_key_release_once_when_both_let_go() {
        for host_first in [false, true] {
            let mut table = NoteTable::default();
            assert!(table.strike_host(60, address(60, 1)));
            table.strike_editor(60);
            if host_first {
                assert!(ends(&mut table, address(60, 1), false).is_empty());
                assert!(table.release_editor(60));
            } else {
                assert!(!table.release_editor(60));
                assert_eq!(
                    ends(&mut table, address(60, 1), false),
                    [(60, End::Release)]
                );
            }
        }
    }

    #[test]
    fn wildcard_host_note_off_and_choke_leave_an_editor_note_held() {
        let mut table = NoteTable::default();
        table.strike_editor(60);
        assert!(table.strike_host(62, address(62, 7)));
        assert!(ends(&mut table, Pckn::match_all(), false) == [(62, End::Release)]);
        assert!(ends(&mut table, Pckn::match_all(), true) == [(62, End::Choke)]);
        assert!(table.release_editor(60), "the editor note was still held");
    }

    #[test]
    fn host_note_off_without_editor_releases_as_before_and_clear_ends_both() {
        let mut table = NoteTable::default();
        assert!(table.strike_host(60, address(60, 1)));
        assert_eq!(
            ends(&mut table, Pckn::match_all(), false),
            [(60, End::Release)]
        );
        table.strike_editor(64);
        assert!(table.strike_host(64, address(64, 2)));
        table.clear();
        assert!(!table.release_editor(64), "cleared: nothing to release");
        assert!(ends(&mut table, Pckn::match_all(), false).is_empty());
    }

    #[test]
    fn editor_release_of_a_key_it_does_not_hold_does_nothing() {
        let mut table = NoteTable::default();
        assert!(!table.release_editor(60));
        assert!(table.strike_host(60, address(60, 1)));
        assert!(!table.release_editor(60));
    }

    #[test]
    fn thirty_two_host_addresses_and_the_editor_fit_on_one_key() {
        let mut table = NoteTable::default();
        table.strike_editor(60);
        for id in 0..32 {
            assert!(table.strike_host(60, address(60, id)), "address {id}");
        }
        assert!(
            !table.strike_host(60, address(60, 1000)),
            "the 33rd is ignored"
        );
    }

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
