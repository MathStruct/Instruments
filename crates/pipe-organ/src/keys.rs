//! The three keyboards and how one byte names a key of any of them (Spec 005).
//!
//! The front ends hand an instrument one opaque "sounding key" byte. The Great uses plain MIDI
//! key numbers, so a single keyboard on channel 1 plays it; the Swell and the Pedal use the
//! codes above 127, which no MIDI key can reach.

/// Keys of a manual: C2 to G6.
pub const MANUAL_KEYS: usize = 56;
/// Keys of the pedal: C2 to F4 as written (a 16′ stop sounds an octave lower).
pub const PEDAL_KEYS: usize = 30;
/// The lowest key of every keyboard, as a MIDI number.
pub const FIRST_MIDI: u8 = 36;

const SWELL_CODE: u8 = 128;
const PEDAL_CODE: u8 = 192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Division {
    Great = 0,
    Swell = 1,
    Pedal = 2,
}

impl Division {
    pub const ALL: [Self; 3] = [Self::Great, Self::Swell, Self::Pedal];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Great => "Great",
            Self::Swell => "Swell",
            Self::Pedal => "Pedal",
        }
    }

    pub const fn keys(self) -> usize {
        match self {
            Self::Great | Self::Swell => MANUAL_KEYS,
            Self::Pedal => PEDAL_KEYS,
        }
    }

    /// The keyboard a MIDI channel (0-based) plays: 1 Great, 2 Swell, 3 Pedal. Every other
    /// channel plays the Great.
    pub const fn of_channel(channel: u8) -> Self {
        match channel {
            1 => Self::Swell,
            2 => Self::Pedal,
            _ => Self::Great,
        }
    }

    /// The code of this keyboard's `key` (0-based from its lowest key).
    pub fn code(self, key: usize) -> Option<u8> {
        let first = match self {
            Self::Great => FIRST_MIDI,
            Self::Swell => SWELL_CODE,
            Self::Pedal => PEDAL_CODE,
        };
        (key < self.keys()).then(|| first + key as u8)
    }

    /// The code of the MIDI key `midi` on this keyboard.
    pub fn code_of_midi(self, midi: u8) -> Option<u8> {
        self.code(usize::from(midi.checked_sub(FIRST_MIDI)?))
    }
}

/// The keyboard and its 0-based key behind a code.
pub fn decode(code: u8) -> Option<(Division, usize)> {
    let (division, first) = match code {
        PEDAL_CODE.. => (Division::Pedal, PEDAL_CODE),
        SWELL_CODE.. => (Division::Swell, SWELL_CODE),
        _ => (Division::Great, FIRST_MIDI),
    };
    let key = usize::from(code.checked_sub(first)?);
    (key < division.keys()).then_some((division, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_decode_to_their_key() {
        let mut seen = [false; 256];
        for division in Division::ALL {
            for key in 0..division.keys() {
                let code = division.code(key).unwrap();
                assert!(!std::mem::replace(&mut seen[usize::from(code)], true));
                assert_eq!(decode(code), Some((division, key)));
            }
            assert_eq!(division.code(division.keys()), None);
        }
        for code in 0..=255u8 {
            assert_eq!(decode(code).is_some(), seen[usize::from(code)], "{code}");
        }
        assert!(!seen[255], "255 stays free: front ends use it for no key");
        assert_eq!(Division::Great.code_of_midi(60), Some(60));
        assert_eq!(Division::Great.code_of_midi(35), None);
        assert_eq!(Division::Pedal.code_of_midi(66), None);
    }
}
