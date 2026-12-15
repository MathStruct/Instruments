//! BLE-MIDI 1.0 packet decoder (MIDI Manufacturers Association specification).
//!
//! A BLE-MIDI packet is `[header, event...]` where the header byte has bit 7 set
//! and bit 6 clear. Every event inside the packet starts with its own timestamp
//! byte (`>= 0x80`). Running status applies within a packet only; it never
//! carries over to the next packet. A System Common message keeps running
//! status, but after a System Common or System Real-Time message the next
//! running-status message needs a fresh timestamp byte (MMA BLE-MIDI 1.0 §7).
//! A SysEx message may span packets: the decoder keeps that state across
//! `decode` calls, and only that state.
//!
//! The decoder is platform-independent and never touches anything but its own
//! state and the `on_message` callback, so the caller decides which thread it
//! runs on. MIDI messages are delivered complete or not at all.

/// Longest SysEx collected before the message is discarded (guards memory on
/// a hostile or broken central). A SysEx that outgrows the cap is dropped
/// whole when it ends, never emitted truncated.
const SYSEX_MAX: usize = 512;

/// A channel-voice message being collected: status byte seen, data pending.
struct Pending {
    bytes: [u8; 3],
    have: usize,
    need: usize,
}
impl Pending {
    fn new(status: u8, need: usize) -> Self {
        Self {
            bytes: [status, 0, 0],
            have: 0,
            need,
        }
    }
    fn push(&mut self, byte: u8) -> bool {
        self.bytes[1 + self.have] = byte;
        self.have += 1;
        self.have == self.need
    }
    fn message(&self) -> &[u8] {
        &self.bytes[..1 + self.need]
    }
}

#[derive(Default)]
pub struct Decoder {
    running_status: Option<u8>,
    in_sysex: bool,
    sysex: Vec<u8>,
    /// The SysEx being collected outgrew `SYSEX_MAX`; discard it on end.
    sysex_overflow: bool,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops an in-progress SysEx so the next packet starts from a clean state.
    pub fn reset(&mut self) {
        self.running_status = None;
        self.in_sysex = false;
        self.sysex.clear();
        self.sysex_overflow = false;
    }

    fn sysex_byte(&mut self, byte: u8) {
        if self.sysex.len() < SYSEX_MAX {
            self.sysex.push(byte);
        } else {
            self.sysex_overflow = true;
        }
    }

    fn end_sysex(&mut self, on_message: &mut impl FnMut(&[u8])) {
        self.in_sysex = false;
        if self.sysex_overflow {
            // An oversized SysEx is discarded whole, not emitted truncated.
            self.sysex_overflow = false;
            self.sysex.clear();
            return;
        }
        self.sysex.push(0xF7);
        on_message(&self.sysex);
        self.sysex.clear();
    }

    /// Consumes the data bytes of a System Common status byte (they are not
    /// emitted; the audio pipeline only handles channel messages anyway).
    /// Per MMA BLE-MIDI 1.0 §7 a System Common message does not cancel
    /// packet-local running status.
    fn system_common(&mut self, status: u8, rest: &[u8], i: &mut usize) {
        let skip = match status {
            0xF1 | 0xF3 => 1,
            0xF2 => 2,
            _ => 0,
        };
        for _ in 0..skip {
            if rest.get(*i).is_some_and(|b| *b < 0x80) {
                *i += 1;
            } else {
                break;
            }
        }
    }

    /// Decodes one BLE-MIDI packet, invoking `on_message` for every complete
    /// MIDI message in it. Invalid packets and truncated messages at the end
    /// of a packet are ignored; nothing panics and no partial message is
    /// emitted.
    ///
    /// Per MMA BLE-MIDI 1.0 §7: a System Common message keeps packet-local
    /// running status, but after a System Common message, or after a System
    /// Real-Time message that did not interrupt one in progress, the next
    /// running-status message must be preceded by a fresh timestamp byte.
    /// Until then, bare data bytes are ignored.
    pub fn decode(&mut self, packet: &[u8], mut on_message: impl FnMut(&[u8])) {
        let Some((&header, rest)) = packet.split_first() else {
            return;
        };
        if header & 0xC0 != 0x80 {
            return; // not a BLE-MIDI header byte
        }
        // Running status never persists across packet boundaries.
        self.running_status = None;
        // Channel-voice collection never persists either: without running
        // status the next packet cannot complete it. Only SysEx does.
        let mut pending: Option<Pending> = None;
        let mut need_ts_for_running = false;
        let mut i = 0;
        while i < rest.len() {
            let byte = rest[i];
            if self.in_sysex {
                if byte < 0x80 {
                    // A continuation packet may start with SysEx data directly
                    // after the header byte, without a timestamp.
                    self.sysex_byte(byte);
                    i += 1;
                    continue;
                }
                // Inside SysEx a `>= 0x80` byte is a timestamp byte.
                let Some(&next) = rest.get(i + 1) else {
                    break; // truncated: the timestamp has no successor
                };
                i += 2;
                match next {
                    0xF7 => self.end_sysex(&mut on_message),
                    0xF8..=0xFF => on_message(&[next]), // Real-Time, SysEx continues
                    byte if byte < 0x80 => self.sysex_byte(byte),
                    _ => {
                        // Any other status byte aborts the unclosed SysEx
                        // (MIDI 1.0) and is processed normally.
                        self.in_sysex = false;
                        self.sysex.clear();
                        self.sysex_overflow = false;
                        pending = None;
                        self.status_byte(
                            next,
                            &mut pending,
                            rest,
                            &mut i,
                            &mut on_message,
                            &mut need_ts_for_running,
                        );
                    }
                }
                continue;
            }
            if byte >= 0x80 {
                // Timestamp byte; the event it starts is `rest[i + 1]`.
                let Some(&next) = rest.get(i + 1) else {
                    break; // truncated: lone timestamp at the end
                };
                i += 2;
                if (0xF8..=0xFF).contains(&next) {
                    // System Real-Time: 1-byte message; does not disturb an
                    // interrupted multi-byte message. When no message was in
                    // progress, running status needs a fresh timestamp (§7).
                    on_message(&[next]);
                    if pending.is_none() {
                        need_ts_for_running = true;
                    }
                    continue;
                }
                // A fresh timestamp byte permits running-status events again.
                need_ts_for_running = false;
                // A new event starts, so a message still being collected is
                // abandoned (never emitted partial).
                pending = None;
                if next >= 0x80 {
                    self.status_byte(
                        next,
                        &mut pending,
                        rest,
                        &mut i,
                        &mut on_message,
                        &mut need_ts_for_running,
                    );
                } else if let Some(status) = self.running_status {
                    // Data byte with a new timestamp, running status.
                    let mut message = Pending::new(status, data_bytes(status));
                    if message.push(next) {
                        on_message(message.message());
                    } else {
                        pending = Some(message);
                    }
                }
                // A data byte with no running status active is ignored.
                continue;
            }
            // A data byte reusing the previous event's timestamp.
            i += 1;
            if let Some(message) = pending.as_mut()
                && message.push(byte)
            {
                on_message(pending.take().expect("was Some").message());
            } else if let Some(status) = self.running_status
                && pending.is_none()
                && !need_ts_for_running
            {
                let mut message = Pending::new(status, data_bytes(status));
                if message.push(byte) {
                    on_message(message.message());
                } else {
                    pending = Some(message);
                }
            }
            // Without running status, or before the fresh timestamp required
            // after System Common / Real-Time, the byte is ignored.
        }
    }

    /// Handles a status byte that directly follows a timestamp byte.
    fn status_byte(
        &mut self,
        status: u8,
        pending: &mut Option<Pending>,
        rest: &[u8],
        i: &mut usize,
        on_message: &mut impl FnMut(&[u8]),
        need_ts_for_running: &mut bool,
    ) {
        match status {
            0x80..=0xEF => {
                self.running_status = Some(status);
                *pending = Some(Pending::new(status, data_bytes(status)));
            }
            0xF0 => {
                self.running_status = None;
                self.in_sysex = true;
                self.sysex.clear();
                self.sysex_overflow = false;
                self.sysex.push(0xF0);
            }
            0xF1..=0xF7 => {
                self.system_common(status, rest, i);
                // §7: running status survives System Common, but the next
                // running-status message needs a fresh timestamp byte.
                *need_ts_for_running = true;
            }
            0xF8..=0xFF => {
                on_message(&[status]);
                *need_ts_for_running = true;
            }
            _ => unreachable!("all byte values are covered"),
        }
    }
}

fn data_bytes(status: u8) -> usize {
    match status {
        0xC0..=0xDF => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(packets: &[&[u8]]) -> Vec<Vec<u8>> {
        let mut decoder = Decoder::new();
        let mut out = Vec::new();
        for packet in packets {
            decoder.decode(packet, |message| out.push(message.to_vec()));
        }
        out
    }

    #[test]
    fn empty_and_invalid_headers() {
        assert!(messages(&[&[]]).is_empty());
        for header in [0x00, 0x40, 0xC0, 0xFF] {
            // An invalid header ignores the whole packet, whatever it holds.
            assert!(messages(&[&[header, 0x81, 0x90, 60, 100]]).is_empty());
        }
        // A valid header alone is a legal empty packet.
        assert!(messages(&[&[0x80]]).is_empty());
        assert!(messages(&[&[0x80, 0x81]]).is_empty());
    }

    #[test]
    fn channel_voice_messages() {
        for (status, data, expected) in [
            (0x90u8, &[60u8, 100][..], vec![0x90u8, 60, 100]), // Note On
            (0x80, &[60, 0][..], vec![0x80, 60, 0]),           // Note Off
            (0xB1, &[11, 42][..], vec![0xB1, 11, 42]),         // CC
            (0xE0, &[0, 96][..], vec![0xE0, 0, 96]),           // Pitch Bend
            (0xC0, &[5][..], vec![0xC0, 5]),                   // Program Change
            (0xD1, &[70][..], vec![0xD1, 70]),                 // Channel Pressure
        ] {
            let mut packet = vec![0x80, 0x81, status];
            packet.extend_from_slice(data);
            assert_eq!(messages(&[&packet]), vec![expected]);
        }
    }

    #[test]
    fn multiple_messages_with_distinct_timestamps() {
        assert_eq!(
            messages(&[&[
                0x80, 0x81, 0x90, 60, 100, 0x85, 0xB1, 7, 42, 0x90, 0xE0, 40, 64
            ]]),
            vec![vec![0x90, 60, 100], vec![0xB1, 7, 42], vec![0xE0, 40, 64],]
        );
    }

    #[test]
    fn running_status_with_the_same_timestamp() {
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100, 64, 100, 67, 100]]),
            vec![
                vec![0x90, 60, 100],
                vec![0x90, 64, 100],
                vec![0x90, 67, 100],
            ]
        );
        // 2-byte messages run too, and a fresh status (with its own
        // timestamp, as BLE-MIDI always sends one per event) switches the
        // channel: the following data bytes run under it.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0xC1, 5, 6, 0x82, 0xB1, 11, 3]]),
            vec![vec![0xC1, 5], vec![0xC1, 6], vec![0xB1, 11, 3],]
        );
    }

    #[test]
    fn running_status_with_new_timestamps() {
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100, 0x82, 64, 90]]),
            vec![vec![0x90, 60, 100], vec![0x90, 64, 90],]
        );
    }

    #[test]
    fn running_status_never_crosses_packets() {
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100], &[0x80, 0x81, 60, 100]]),
            vec![vec![0x90, 60, 100]]
        );
    }

    #[test]
    fn realtime_interleaving() {
        // Between events.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0xF8, 0x81, 0x90, 60, 100, 0x85, 0xFF]]),
            vec![vec![0xF8], vec![0x90, 60, 100], vec![0xFF]]
        );
        // Inside a message: collection continues after the Real-Time byte.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 0x82, 0xF8, 100]]),
            vec![vec![0xF8], vec![0x90, 60, 100]]
        );
        // Real-Time does not disturb running status.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100, 0x82, 0xF8, 0x83, 64, 100]]),
            vec![vec![0x90, 60, 100], vec![0xF8], vec![0x90, 64, 100]]
        );
    }

    #[test]
    fn sysex_in_one_packet_then_note_on() {
        assert_eq!(
            messages(&[&[
                0x80, 0x81, 0xF0, 0x7E, 0x01, 0x81, 0xF7, 0x82, 0x90, 60, 100
            ]]),
            vec![vec![0xF0, 0x7E, 0x01, 0xF7], vec![0x90, 60, 100],]
        );
    }

    #[test]
    fn sysex_across_packets() {
        // Continuation packet data follows the header byte with no timestamp.
        assert_eq!(
            messages(&[
                &[0x80, 0x81, 0xF0, 0x7E],
                &[0x80, 0x01, 0x02],
                &[0x80, 0x81, 0x7D, 0x82, 0xF7, 0x83, 0xB2, 11, 100],
            ]),
            vec![
                vec![0xF0, 0x7E, 0x01, 0x02, 0x7D, 0xF7],
                vec![0xB2, 11, 100],
            ]
        );
    }

    #[test]
    fn realtime_inside_sysex() {
        assert_eq!(
            messages(&[&[0x80, 0x81, 0xF0, 0x7E, 0x82, 0xF8, 0x01, 0x83, 0xF7]]),
            vec![vec![0xF8], vec![0xF0, 0x7E, 0x01, 0xF7]]
        );
    }

    #[test]
    fn sysex_aborted_by_a_new_status() {
        // Unclosed SysEx in one packet, then a new status byte in the next.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0xF0, 0x7E], &[0x80, 0x81, 0x90, 60, 100],]),
            vec![vec![0x90, 60, 100]]
        );
        // A SysEx start inside SysEx also restarts cleanly.
        assert_eq!(
            messages(&[
                &[0x80, 0x81, 0xF0, 0x7E],
                &[0x80, 0x81, 0xF0, 0x7F, 0x82, 0xF7],
            ]),
            vec![vec![0xF0, 0x7F, 0xF7]]
        );
    }

    #[test]
    fn reset_clears_sysex() {
        let mut decoder = Decoder::new();
        decoder.decode(&[0x80, 0x81, 0xF0, 0x7E], |_| {});
        decoder.reset();
        // The continuation byte is now just a stray data byte: ignored.
        let mut out = Vec::new();
        decoder.decode(&[0x80, 0x01], |message| out.push(message.to_vec()));
        assert!(out.is_empty());
    }

    #[test]
    fn system_common_keeps_running_status_but_needs_a_fresh_timestamp() {
        // Nothing is emitted for System Common, and the exact data bytes
        // (1 for F1/F3, 2 for F2, 0 for F6) are consumed.
        assert!(
            messages(&[&[
                0x80, 0x81, 0xF1, 0x01, 0x82, 0xF2, 0x01, 0x02, 0x83, 0xF3, 0x04, 0x84, 0xF6
            ]])
            .is_empty()
        );
        // §7: a System Common message does NOT cancel packet-local running
        // status, so data bytes after a fresh timestamp still run under it.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100, 0x82, 0xF6, 0x83, 64, 100]]),
            vec![vec![0x90, 60, 100], vec![0x90, 64, 100]]
        );
        // Without a fresh timestamp after the System Common message the
        // trailing data bytes are ignored.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100, 0x82, 0xF6, 64, 100]]),
            vec![vec![0x90, 60, 100]]
        );
        // System Common data bytes missing at the packet end: no panic.
        assert!(messages(&[&[0x80, 0x81, 0xF2, 0x01]]).is_empty());
    }

    #[test]
    fn system_realtime_needs_a_fresh_timestamp_for_running_status() {
        // A Real-Time byte between events emits, but running-status data
        // bytes without a fresh timestamp afterwards are ignored (§7).
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100, 0x82, 0xF8, 64, 100]]),
            vec![vec![0x90, 60, 100], vec![0xF8]]
        );
        // With a fresh timestamp the note runs under the kept status.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60, 100, 0x82, 0xF8, 0x83, 64, 100]]),
            vec![vec![0x90, 60, 100], vec![0xF8], vec![0x90, 64, 100],]
        );
    }

    #[test]
    fn truncated_and_stray_packets() {
        // A message cut at the end of a packet is never emitted.
        assert!(messages(&[&[0x80, 0x81, 0x90, 60]]).is_empty());
        // A data byte with no running status is ignored.
        assert!(messages(&[&[0x80, 0x81, 60, 100]]).is_empty());
        assert!(messages(&[&[0x80, 0x81, 0x82, 60]]).is_empty());
        // A truncated message does not corrupt the next packet.
        assert_eq!(
            messages(&[&[0x80, 0x81, 0x90, 60], &[0x80, 0x81, 0xB1, 7, 42]]),
            vec![vec![0xB1, 7, 42]]
        );
        // A lone timestamp inside a packet starts nothing.
        assert!(messages(&[&[0x80, 0x81, 0x90, 60, 0x82]]).is_empty());
    }

    #[test]
    fn oversized_sysex_is_discarded_but_realtime_and_following_events_survive() {
        let mut decoder = Decoder::new();
        decoder.decode(&[0x80, 0x81, 0xF0], |_| unreachable!("no end yet"));
        for _ in 0..40 {
            // 16 data bytes, then a Real-Time byte inside the SysEx: it must
            // be emitted even though the SysEx itself outgrows the cap.
            let mut packet = vec![0x80, 0x01];
            packet.extend(std::iter::repeat_n(0x7D, 16));
            packet.extend([0x82, 0xF8]);
            decoder.decode(&packet, |message| assert_eq!(message, &[0xF8]));
        }
        // The oversized SysEx is discarded whole, never emitted truncated.
        let mut count = 0;
        decoder.decode(&[0x80, 0x81, 0xF7], |_| {
            count += 1;
        });
        assert_eq!(count, 0);
        // A normal message after the discarded SysEx still arrives.
        let mut out = Vec::new();
        decoder.decode(&[0x80, 0x82, 0x90, 60, 100], |message| {
            out.push(message.to_vec())
        });
        assert_eq!(out, vec![vec![0x90, 60, 100]]);
    }

    #[test]
    fn exact_max_length_sysex_still_succeeds() {
        let mut packet = vec![0x80, 0x81, 0xF0];
        // SYSEX_MAX counts the leading 0xF0, so one less data byte fits.
        packet.extend(std::iter::repeat_n(0x7D, SYSEX_MAX - 1));
        packet.extend([0x82, 0xF7]);
        let mut out = Vec::new();
        Decoder::new().decode(&packet, |message| out.push(message.to_vec()));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len(), SYSEX_MAX + 1);
        assert_eq!(out[0].last(), Some(&0xF7));
    }
}
