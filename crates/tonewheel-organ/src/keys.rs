//! The three keyboards, and how one byte names a key of any of them.
//!
//! The front ends hand an instrument one opaque code per key. The upper manual uses plain MIDI key
//! numbers, so that a single keyboard on channel 1 plays it; the lower manual and the pedals use
//! codes above 127, which no MIDI key can reach.

use crate::Manual;
use crate::engine::Event;

/// Lowest key of all three keyboards as a MIDI number, at 8′.
pub const FIRST_MIDI: u8 = 36;

const LOWER_CODE: u8 = 128;
const PEDAL_CODE: u8 = 192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Keyboard {
    Upper = 0,
    Lower = 1,
    Pedals = 2,
}

impl Keyboard {
    pub const ALL: [Self; 3] = [Self::Upper, Self::Lower, Self::Pedals];

    pub const fn keys(self) -> usize {
        match self {
            Self::Upper | Self::Lower => 61,
            Self::Pedals => 25,
        }
    }

    /// The keyboard of a MIDI channel (0-based): 1 upper, 2 lower, 3 pedals, all others upper.
    pub const fn of_channel(channel: u8) -> Self {
        match channel {
            1 => Self::Lower,
            2 => Self::Pedals,
            _ => Self::Upper,
        }
    }

    const fn first_code(self) -> u8 {
        match self {
            Self::Upper => FIRST_MIDI,
            Self::Lower => LOWER_CODE,
            Self::Pedals => PEDAL_CODE,
        }
    }

    /// The code of `key`, counted from 0.
    pub fn code(self, key: usize) -> Option<u8> {
        (key < self.keys()).then(|| self.first_code() + key as u8)
    }

    /// The code of the MIDI key `midi` on this keyboard.
    pub fn code_of_midi(self, midi: u8) -> Option<u8> {
        self.code(usize::from(midi.checked_sub(FIRST_MIDI)?))
    }

    /// The engine's event for `key` going down.
    pub(crate) fn press(self, key: u8, speed: f32) -> Event {
        match self {
            Self::Upper => Event::KeyDown {
                manual: Manual::Upper,
                key,
                speed,
            },
            Self::Lower => Event::KeyDown {
                manual: Manual::Lower,
                key,
                speed,
            },
            Self::Pedals => Event::PedalDown { key },
        }
    }

    /// The engine's event for `key` going up.
    pub(crate) fn release(self, key: u8) -> Event {
        match self {
            Self::Upper => Event::KeyUp {
                manual: Manual::Upper,
                key,
            },
            Self::Lower => Event::KeyUp {
                manual: Manual::Lower,
                key,
            },
            Self::Pedals => Event::PedalUp { key },
        }
    }
}

/// The keyboard and its key, counted from 0, behind a code.
pub fn decode(code: u8) -> Option<(Keyboard, u8)> {
    let keyboard = match code {
        PEDAL_CODE.. => Keyboard::Pedals,
        LOWER_CODE.. => Keyboard::Lower,
        _ => Keyboard::Upper,
    };
    let key = code.checked_sub(keyboard.first_code())?;
    (usize::from(key) < keyboard.keys()).then_some((keyboard, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_lead_back_to_their_key() {
        let mut seen = [false; 256];
        for keyboard in Keyboard::ALL {
            for key in 0..keyboard.keys() {
                let code = keyboard.code(key).unwrap();
                assert!(!std::mem::replace(&mut seen[usize::from(code)], true));
                assert_eq!(decode(code), Some((keyboard, key as u8)));
            }
            assert_eq!(keyboard.code(keyboard.keys()), None);
        }
        for code in 0..=255u8 {
            assert_eq!(decode(code).is_some(), seen[usize::from(code)], "{code}");
        }
        assert!(!seen[255], "255 means no key");
        assert_eq!(Keyboard::Upper.code_of_midi(96), Some(96));
        assert_eq!(Keyboard::Upper.code_of_midi(97), None);
        assert_eq!(Keyboard::Lower.code_of_midi(35), None);
        assert_eq!(Keyboard::Pedals.code_of_midi(61), None);
    }
}
