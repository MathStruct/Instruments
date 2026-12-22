//! Standard MIDI files to engine events at sample offsets.
//!
//! All tracks and channels are merged into one keyboard, as one pianist plays them. The tempo map
//! may sit in any track (format 1 files keep it in the first). What the piano reacts to:
//!
//! * note on / note off (a note-on with velocity 0 is a note-off). Two voices of a file can hold
//!   the same key; the key goes up only when the last of them lets go, as on a real keyboard.
//!   A note-on while the key is held strikes it again.
//! * CC 64 (sustain pedal travel, value / 127), CC 66 (sostenuto, value ≥ 64 down) and CC 67
//!   (soft pedal, value / 127) as the plugin maps them (T-010), each emitted only when it changes;
//! * CC 120 (all sound off), CC 121 (reset all controllers: lifts the pedals) and CC 123 to 127
//!   (all notes off: the keys go up, the pedals stay), as the plugin maps them (T-009 D3, T-119).
//!
//! Everything else (program changes, volume, pitch bend, …) is ignored.

use std::fmt;

use instruments_dsp::Event;
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

/// An engine event at an absolute sample offset from the start of the piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timed {
    pub sample: u64,
    pub event: Event,
}

/// A MIDI file read into engine events.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    /// Events sorted by `sample`.
    pub events: Vec<Timed>,
    /// Where the file ends: its last event of any kind (end-of-track included), in samples.
    pub end: u64,
}

/// Why a MIDI file could not be read.
#[derive(Debug)]
pub enum MidiError {
    Parse(midly::Error),
    /// Format 2 files hold independent sequences; a demo is one piece.
    Sequential,
}

impl fmt::Display for MidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MidiError::Parse(e) => write!(f, "not a valid MIDI file: {e}"),
            MidiError::Sequential => {
                write!(f, "format 2 (sequential) MIDI files are not supported")
            }
        }
    }
}

impl std::error::Error for MidiError {}

/// The default tempo of a MIDI file without a tempo event: 120 beats per minute.
const DEFAULT_TEMPO_US: u32 = 500_000;

/// A raw event from any track at its absolute tick, before tempo conversion.
#[derive(Debug, Clone, Copy)]
enum Raw {
    Tempo(u32),
    /// A key goes up (note off, or note on with velocity 0).
    Up(u8),
    Down(u8, u8),
    Controller(u8, u8),
    /// Anything else: only marks where the file ends.
    Other,
}

impl Raw {
    /// Order of events at the same tick: the tempo first, then keys going up, then the rest
    /// (file order). A note ending exactly where the same key is struck again is released first.
    fn rank(&self) -> u8 {
        match self {
            Raw::Tempo(_) => 0,
            Raw::Up(_) => 1,
            _ => 2,
        }
    }
}

/// Reads a standard MIDI file into engine events at `sample_rate`.
pub fn read(bytes: &[u8], sample_rate: f64) -> Result<Score, MidiError> {
    let smf = Smf::parse(bytes).map_err(MidiError::Parse)?;
    if smf.header.format == midly::Format::Sequential {
        return Err(MidiError::Sequential);
    }

    // (tick, rank, track, index) gives a total order that keeps file order within a track.
    let mut raw: Vec<(u64, u8, usize, usize, Raw)> = Vec::new();
    for (t, track) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        for (i, ev) in track.iter().enumerate() {
            tick += u64::from(ev.delta.as_int());
            let r = match ev.kind {
                TrackEventKind::Midi { message, .. } => match message {
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        Raw::Down(key.as_int(), vel.as_int())
                    }
                    MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                        Raw::Up(key.as_int())
                    }
                    MidiMessage::Controller { controller, value } => {
                        Raw::Controller(controller.as_int(), value.as_int())
                    }
                    _ => Raw::Other,
                },
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => Raw::Tempo(us.as_int()),
                _ => Raw::Other,
            };
            raw.push((tick, r.rank(), t, i, r));
        }
    }
    raw.sort_by_key(|&(tick, rank, t, i, _)| (tick, rank, t, i));

    // Seconds per tick: fixed for timecode, from the tempo map for metrical timing.
    let (per_beat, timecode_tick_s) = match smf.header.timing {
        Timing::Metrical(tpb) => (f64::from(tpb.as_int().max(1)), None),
        Timing::Timecode(fps, sub) => (
            1.0,
            Some(1.0 / (f64::from(f32::from(fps)) * f64::from(sub.max(1)))),
        ),
    };
    let mut tempo_us = DEFAULT_TEMPO_US;
    let mut last_tick = 0u64;
    let mut seconds = 0.0f64;

    let mut held = [0u32; 128];
    // T-010: the pedals as last sent (sustain and soft continuous, sostenuto on/off)
    let mut pedal = 0u8;
    let mut sostenuto = false;
    let mut soft = 0u8;
    let mut events = Vec::new();
    let mut end = 0u64;
    for &(tick, _, _, _, r) in &raw {
        let dt = (tick - last_tick) as f64;
        seconds += match timecode_tick_s {
            Some(s) => dt * s,
            None => dt * f64::from(tempo_us) * 1e-6 / per_beat,
        };
        last_tick = tick;
        let sample = (seconds * sample_rate).round() as u64;
        end = end.max(sample);
        let mut push = |event| events.push(Timed { sample, event });
        match r {
            Raw::Tempo(us) => tempo_us = us.max(1),
            Raw::Down(key, vel) => {
                held[usize::from(key)] += 1;
                push(Event::NoteOn {
                    key,
                    velocity: f32::from(vel) / 127.0,
                });
            }
            Raw::Up(key) => {
                let h = &mut held[usize::from(key)];
                if *h > 0 {
                    *h -= 1;
                    if *h == 0 {
                        push(Event::NoteOff { key });
                    }
                }
            }
            Raw::Controller(64, value) if value != pedal => {
                pedal = value;
                push(Event::Sustain(f32::from(value) / 127.0));
            }
            Raw::Controller(66, value) if (value >= 64) != sostenuto => {
                sostenuto = value >= 64;
                push(Event::Sostenuto(sostenuto));
            }
            Raw::Controller(67, value) if value != soft => {
                soft = value;
                push(Event::Soft(f32::from(value) / 127.0));
            }
            Raw::Controller(120, _) => {
                held = [0; 128];
                (pedal, sostenuto, soft) = (0, false, 0);
                push(Event::AllNotesOff);
            }
            Raw::Controller(121, _) => {
                if pedal != 0 {
                    pedal = 0;
                    push(Event::Sustain(0.0));
                }
                if sostenuto {
                    sostenuto = false;
                    push(Event::Sostenuto(false));
                }
                if soft != 0 {
                    soft = 0;
                    push(Event::Soft(0.0));
                }
            }
            Raw::Controller(123..=127, _) => {
                for (key, h) in held.iter_mut().enumerate() {
                    if std::mem::take(h) > 0 {
                        push(Event::NoteOff { key: key as u8 });
                    }
                }
            }
            Raw::Controller(..) | Raw::Other => {}
        }
    }
    Ok(Score { events, end })
}

/// Turns a score into what is rendered: the events up to `cut` seconds (all of them if `None`),
/// then every key and the pedal let go where the piece (or the cut) ends, so it dies away through
/// the dampers. Returns the events and that end, in samples.
pub fn arrange(score: &Score, cut: Option<f64>, sample_rate: f64) -> (Vec<Timed>, u64) {
    let stop = match cut {
        Some(s) => score.end.min((s * sample_rate).round() as u64),
        None => score.end,
    };
    let mut events: Vec<Timed> = score
        .events
        .iter()
        .copied()
        .filter(|e| e.sample < stop)
        .collect();
    for event in [
        Event::Sustain(0.0),
        Event::Sostenuto(false),
        Event::Soft(0.0),
    ] {
        events.push(Timed {
            sample: stop,
            event,
        });
    }
    events.extend((0..128u8).map(|key| Timed {
        sample: stop,
        event: Event::NoteOff { key },
    }));
    (events, stop)
}
