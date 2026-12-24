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

    /// The first MIDI channel (0-based) that plays this keyboard.
    pub const fn channel(self) -> u8 {
        self as u8
    }

    /// The set of key codes (a bit per code) of the keys `held` gives for each keyboard, bit 0
    /// being its lowest key. Real-time safe.
    pub fn codes(held: impl Fn(Self) -> u64) -> [u64; 4] {
        let mut codes = [0; 4];
        for division in Self::ALL {
            let first = division.first_code();
            let keys = u128::from(held(division)) << (first % 64);
            codes[usize::from(first / 64)] |= keys as u64;
            if let Some(next) = codes.get_mut(usize::from(first / 64) + 1) {
                *next |= (keys >> 64) as u64;
            }
        }
        codes
    }

    /// This keyboard's keys in a set of key codes (a bit per code): bit 0 is its lowest key.
    pub fn held_in(self, codes: &[u64; 4]) -> u64 {
        (0..self.keys())
            .filter(|&key| {
                self.code(key)
                    .is_some_and(|code| codes[usize::from(code / 64)] >> (code % 64) & 1 != 0)
            })
            .fold(0, |keys, key| keys | 1 << key)
    }

    /// The code of this keyboard's `key` (0-based from its lowest key).
    pub fn code(self, key: usize) -> Option<u8> {
        (key < self.keys()).then(|| self.first_code() + key as u8)
    }

    const fn first_code(self) -> u8 {
        match self {
            Self::Great => FIRST_MIDI,
            Self::Swell => SWELL_CODE,
            Self::Pedal => PEDAL_CODE,
        }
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
        for division in Division::ALL {
            assert_eq!(Division::of_channel(division.channel()), division);
            let key = division.keys() - 1;
            let code = division.code(key).unwrap();
            let mut codes = [0; 4];
            codes[usize::from(code / 64)] = 1 << (code % 64);
            for other in Division::ALL {
                let expected = if other == division { 1 << key } else { 0 };
                assert_eq!(other.held_in(&codes), expected);
            }
            assert_eq!(Division::codes(|other| other.held_in(&codes)), codes);
        }
        assert!(!seen[255], "255 stays free: front ends use it for no key");
        assert_eq!(Division::Great.code_of_midi(60), Some(60));
        assert_eq!(Division::Great.code_of_midi(35), None);
        assert_eq!(Division::Pedal.code_of_midi(66), None);
    }
}
