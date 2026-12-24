//! Who holds which key (T-043, T-046): the host's note addresses and the editor's notes.
//!
//! [`NoteTable`] is the audio thread's bookkeeping: up to [`ADDRESSES_PER_KEY`] distinct host
//! addresses per physical key, plus one editor slot (T-046 D2). A key is released in the engine
//! when the last holder of either source lets go. Host note-offs and chokes never end an editor
//! note, and the editor never ends a host note; [`NoteTable::release_all`] (all notes off) and
//! [`NoteTable::clear`] (all sound off, stop, reset) end both.
//!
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
    host: [[Option<NoteAddress>; ADDRESSES_PER_KEY]; KEYS],
    editor: [bool; KEYS],
    /// The rows above 127 that have held an address since `clear`, as bits.
    high: u128,
}

/// Rows by sounding key code: 0–127 MIDI keys, above them the further keyboards of an
/// instrument that has any (O-005).
const KEYS: usize = 256;

impl Default for NoteTable {
    fn default() -> Self {
        Self {
            host: [[None; ADDRESSES_PER_KEY]; KEYS],
            editor: [false; KEYS],
            high: 0,
        }
    }
}

/// The rows a played key can sound on: near it (transposed), and those in use above 127, whose
/// relation to the played key only the instrument knows. A piano never has any of these.
fn sounding_rows(key: Match<u16>, high: u128) -> impl Iterator<Item = usize> {
    let limit = instruments_params::MAX_TRANSPOSE as usize;
    let (low, high) = match key {
        Match::Specific(key @ 0..=127) => {
            let key = usize::from(key);
            (key.saturating_sub(limit)..(key + limit + 1).min(128), high)
        }
        Match::Specific(_) => (0..0, 0),
        Match::All => (0..128, high),
    };
    low.chain(
        (0..128)
            .filter(move |bit| high >> bit & 1 != 0)
            .map(|bit| 128 + bit),
    )
}

impl NoteTable {
    /// A re-strike starts a new lifetime for this exact address, even if filtered.
    pub(crate) fn release_moved(
        &mut self,
        address: Pckn,
        next: Option<u8>,
        mut release: impl FnMut(u8),
    ) {
        for key in sounding_rows(address.key, self.high) {
            if Some(key as u8) == next {
                continue;
            }
            let notes = &mut self.host[key];
            if let Some(note) = notes
                .iter_mut()
                .flatten()
                .find(|note| note.held && note.address == address)
            {
                note.held = false;
                if !self.editor[key] && !notes.iter().flatten().any(|note| note.held) {
                    release(key as u8);
                }
                break;
            }
        }
    }

    /// Records a host strike; false if the key is full of distinct held addresses (ignored).
    pub(crate) fn strike_host(&mut self, key: u8, address: Pckn) -> bool {
        if key >= 128 {
            self.high |= 1 << (key - 128);
        }
        let notes = &mut self.host[usize::from(key)];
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
        for key in sounding_rows(target.key, self.high) {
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
        self.editor[usize::from(key)] = true;
    }

    /// The editor lets go of `key`; true if the engine must release it (no host address holds
    /// it, and the editor held it).
    pub(crate) fn release_editor(&mut self, key: u8) -> bool {
        let key = usize::from(key);
        let was_held = std::mem::replace(&mut self.editor[key], false);
        was_held && !self.host[key].iter().flatten().any(|note| note.held)
    }

    /// Every holder lets go (all notes off, T-119); `release` is called for each key that was
    /// held. The addresses stay for chokes, as after note-offs.
    pub(crate) fn release_all(&mut self, mut release: impl FnMut(u8)) {
        for (key, (notes, editor)) in self.host.iter_mut().zip(&mut self.editor).enumerate() {
            let mut held = std::mem::take(editor);
            for note in notes.iter_mut().flatten() {
                held |= std::mem::take(&mut note.held);
            }
            if held {
                release(key as u8);
            }
        }
    }

    /// Forgets every holder (all sound off, stop processing, reset).
    pub(crate) fn clear(&mut self) {
        self.host.fill([None; ADDRESSES_PER_KEY]);
        self.editor.fill(false);
        self.high = 0;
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
    fn shifted_addresses_release_their_sounding_key() {
        for id in [Match::Specific(7), Match::All] {
            let a = Pckn::new(0u16, 1u16, 60u16, id);
            let mut notes = NoteTable::default();
            assert!(notes.strike_host(60, a));
            assert_eq!(ends(&mut notes, a, false), [(60, End::Release)]);
            assert!(notes.strike_host(62, a));
            assert_eq!(ends(&mut notes, a, false), [(62, End::Release)]);
            assert!(notes.strike_host(60, a));
            let mut released = Vec::new();
            notes.release_moved(a, Some(62), |k| released.push(k));
            assert_eq!(released, [60]);
            assert!(notes.strike_host(62, a));
            assert_eq!(
                ends(&mut notes, Pckn::match_all(), false),
                [(62, End::Release)]
            );
            assert_eq!(
                ends(&mut notes, Pckn::match_all(), true),
                [(60, End::Choke), (62, End::Choke)]
            );
        }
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
    fn release_all_releases_each_held_key_once_and_keeps_addresses_for_chokes() {
        let mut table = NoteTable::default();
        assert!(table.strike_host(60, address(60, 1)));
        assert!(table.strike_host(60, address(60, 2)));
        table.strike_editor(60);
        table.strike_editor(64);
        assert!(table.strike_host(67, address(67, 3)));
        ends(&mut table, address(67, 3), false);
        let mut released = Vec::new();
        table.release_all(|key| released.push(key));
        assert_eq!(released, [60, 64], "67 was already up");
        table.release_all(|key| released.push(key));
        assert_eq!(released.len(), 2);
        assert!(!table.release_editor(60));
        assert_eq!(
            ends(&mut table, Pckn::match_all(), true),
            [(60, End::Choke), (67, End::Choke)]
        );
    }

    #[test]
    fn editor_release_of_a_key_it_does_not_hold_does_nothing() {
        let mut table = NoteTable::default();
        assert!(!table.release_editor(60));
        assert!(table.strike_host(60, address(60, 1)));
        assert!(!table.release_editor(60));
    }

    /// O-005: one MIDI key on three channels plays three keyboards, each with its own code.
    #[test]
    fn channels_that_sound_on_codes_above_127_end_separately() {
        let mut table = NoteTable::default();
        let on = |channel: u16| Pckn::new(0u16, channel, 60u16, Match::All);
        for (channel, code) in [(0, 60), (1, 152), (2, 216)] {
            assert!(table.strike_host(code, on(channel)));
        }
        assert_eq!(ends(&mut table, on(1), false), [(152, End::Release)]);
        assert_eq!(ends(&mut table, on(0), false), [(60, End::Release)]);
        // Struck again after a transpose: the old code goes up.
        let mut released = Vec::new();
        table.release_moved(on(2), Some(218), |key| released.push(key));
        assert_eq!(released, [216]);
        assert!(table.strike_host(218, on(2)));
        table.strike_editor(255);
        assert_eq!(
            ends(&mut table, Pckn::match_all(), false),
            [(218, End::Release)]
        );
        assert!(table.release_editor(255));
        table.clear();
        assert!(ends(&mut table, Pckn::match_all(), true).is_empty());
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
}
