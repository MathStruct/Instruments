//! Strikes played while an engine fades out, to be played again on its successor (T-118).
//!
//! A swap (a new coefficient layout inside one engine, or a whole new engine after a model
//! switch) silences what sounds. The old engine still plays a strike that falls into the short
//! fade-out, but almost nothing of it is heard, so the successor strikes it again. A key
//! released before the successor takes over is struck and released again if its string rings on
//! without the key: held up by the sustain (partly, in the half-pedal zone) or the sostenuto
//! pedal, or without a damper at all. Only the engine knows that, so the owner passes it in.

use crate::Event;

/// Every key code: MIDI keys, and those of further keyboards above 127 (O-005).
const KEYS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Strike {
    velocity: f32,
    /// The soft pedal at the strike.
    soft: f32,
    released: bool,
}

/// The latest strike per key during a fade-out. Never allocates.
#[derive(Debug, Clone)]
pub struct FadeStrikes {
    strikes: [Option<Strike>; KEYS],
}

impl Default for FadeStrikes {
    fn default() -> Self {
        Self {
            strikes: [None; KEYS],
        }
    }
}

impl FadeStrikes {
    /// `key` was struck at `velocity` (finite and positive) with the soft pedal at `soft`.
    pub fn strike(&mut self, key: u8, velocity: f32, soft: f32) {
        if let Some(strike) = self.strikes.get_mut(usize::from(key)) {
            *strike = Some(Strike {
                velocity,
                soft,
                released: false,
            });
        }
    }

    /// `key` went up; `rings`: its string is not fully damped now.
    pub fn release(&mut self, key: u8, rings: bool) {
        if let Some(slot) = self.strikes.get_mut(usize::from(key)) {
            match slot {
                Some(strike) if rings => strike.released = true,
                _ => *slot = None,
            }
        }
    }

    /// A pedal moved: forgets the released strikes whose strings are fully damped now.
    pub fn pedal_moved(&mut self, rings: impl Fn(u8) -> bool) {
        for (key, slot) in self.strikes.iter_mut().enumerate() {
            if slot.is_some_and(|strike| strike.released) && !rings(key as u8) {
                *slot = None;
            }
        }
    }

    /// `key` was choked.
    pub fn forget(&mut self, key: u8) {
        if let Some(strike) = self.strikes.get_mut(usize::from(key)) {
            *strike = None;
        }
    }

    pub fn clear(&mut self) {
        self.strikes = [None; KEYS];
    }

    /// Plays the strikes through `send` and forgets them: each with the soft pedal as it was at
    /// its strike, then the releases. Leaves the soft pedal at `soft` and the sostenuto pedal
    /// at `sostenuto`, holding the dampers of the struck keys for which `caught` holds.
    pub fn replay(
        &mut self,
        soft: f32,
        sostenuto: bool,
        caught: impl Fn(u8) -> bool,
        mut send: impl FnMut(Event),
    ) {
        // The sostenuto catches the keys that are down when it goes down.
        for before_sostenuto in [true, false] {
            for (key, strike) in (0..=u8::MAX).zip(&self.strikes) {
                if let Some(strike) = strike
                    && (sostenuto && caught(key)) == before_sostenuto
                {
                    send(Event::Soft(strike.soft));
                    send(Event::NoteOn {
                        key,
                        velocity: strike.velocity,
                    });
                }
            }
            if before_sostenuto {
                send(Event::Sostenuto(sostenuto));
            }
        }
        send(Event::Soft(soft));
        for (key, strike) in (0..=u8::MAX).zip(&mut self.strikes) {
            if strike.take().is_some_and(|strike| strike.released) {
                send(Event::NoteOff { key });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(key: u8, velocity: f32) -> Event {
        Event::NoteOn { key, velocity }
    }

    #[test]
    fn replays_in_the_order_the_pedals_need() {
        let mut s = FadeStrikes::default();
        s.strike(60, 0.5, 1.0); // caught, released
        s.release(60, true);
        s.strike(50, 0.6, 0.0); // struck after the sostenuto went down, held
        s.strike(70, 0.7, 0.0); // damped at its release
        s.release(70, false);
        s.strike(200, 0.7, 0.0); // a further keyboard's key (O-005)
        let mut events = vec![];
        s.replay(0.25, true, |key| key == 60, |e| events.push(e));
        assert_eq!(
            events,
            [
                Event::Soft(1.0),
                on(60, 0.5),
                Event::Sostenuto(true),
                Event::Soft(0.0),
                on(50, 0.6),
                Event::Soft(0.0),
                on(200, 0.7),
                Event::Soft(0.25),
                Event::NoteOff { key: 60 },
            ]
        );
        events.clear();
        s.replay(0.0, false, |_| true, |e| events.push(e));
        assert_eq!(events, [Event::Sostenuto(false), Event::Soft(0.0)]);
    }

    #[test]
    fn a_pedal_going_up_forgets_only_released_strikes_it_damps() {
        let mut s = FadeStrikes::default();
        for key in [60, 61, 62, 63] {
            s.strike(key, 0.5, 0.0);
        }
        s.release(60, true);
        s.release(61, true);
        s.release(63, true);
        s.strike(63, 0.9, 0.0); // struck again: down
        s.pedal_moved(|key| key == 61);
        s.forget(62);
        let mut struck = vec![];
        s.replay(
            0.0,
            false,
            |_| false,
            |e| {
                if let Event::NoteOn { key, velocity } = e {
                    struck.push((key, velocity));
                }
            },
        );
        assert_eq!(struck, [(61, 0.5), (63, 0.9)]);
    }
}
