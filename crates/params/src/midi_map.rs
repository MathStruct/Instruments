//! Shared MIDI mapping and preallocated realtime dispatch.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU8, Ordering},
};

use crate::{ParamDesc, ParamTable, Scale};

const NONE: u16 = u16::MAX;
const ANY: usize = 16;
const SOURCES: usize = 130;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Cc(u8),
    PitchBend,
    ChannelPressure,
}

impl Source {
    pub(crate) fn from_index(index: u8) -> Option<Self> {
        match index {
            0..=119 => Some(Self::Cc(index)),
            128 => Some(Self::PitchBend),
            129 => Some(Self::ChannelPressure),
            _ => None,
        }
    }

    pub(crate) fn index(self) -> Option<usize> {
        match self {
            Self::Cc(number @ 0..=119) => Some(usize::from(number)),
            Self::Cc(_) => None,
            Self::PitchBend => Some(128),
            Self::ChannelPressure => Some(129),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchMode {
    Momentary,
    Toggle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    pub source: Source,
    /// MIDI channels are zero-based in memory. None accepts all channels.
    pub channel: Option<u8>,
    pub invert: bool,
    pub range: (f32, f32),
    pub mode: SwitchMode,
    pub pick_up: bool,
}

impl Mapping {
    pub fn new(source: Source, channel: u8) -> Self {
        Self {
            source,
            channel: Some(channel),
            invert: false,
            range: (0.0, 1.0),
            mode: SwitchMode::Momentary,
            pick_up: false,
        }
    }

    pub fn is_valid(self) -> bool {
        self.source.index().is_some()
            && self.channel.is_none_or(|channel| channel < 16)
            && self.range.0 >= 0.0
            && self.range.1 <= 1.0
            && self.range.0 < self.range.1
    }
}

pub type MidiMap = BTreeMap<u32, Mapping>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    pub source: Source,
    pub channel: u8,
    pub value: u16,
}

impl Message {
    pub fn from_bytes([status, first, second]: [u8; 3]) -> Option<Self> {
        if first >= 128 {
            return None;
        }
        let (source, value) = match status & 0xf0 {
            0xb0 if first < 120 && second < 128 => (Source::Cc(first), u16::from(second)),
            0xd0 => (Source::ChannelPressure, u16::from(first)),
            0xe0 if second < 128 => (Source::PitchBend, u16::from(first) | u16::from(second) << 7),
            _ => return None,
        };
        Some(Self {
            source,
            channel: status & 15,
            value,
        })
    }
}

/// One head per channel and source, with one chain link per parameter.
pub struct CcTable {
    heads: [[u16; SOURCES]; ANY + 1],
    entries: Box<[Option<(Mapping, u16)>]>,
}

impl CcTable {
    pub fn new(map: &MidiMap, params: ParamTable) -> Self {
        let mut heads = [[NONE; SOURCES]; ANY + 1];
        let mut entries = vec![None; params.entries().len()].into_boxed_slice();
        for (index, desc) in params.entries().iter().enumerate().rev() {
            if let Some(&mapping) = map.get(&desc.id).filter(|mapping| mapping.is_valid()) {
                let row = mapping.channel.map_or(ANY, usize::from);
                let head = &mut heads[row][mapping.source.index().unwrap()];
                entries[index] = Some((mapping, *head));
                *head = index as u16;
            }
        }
        Self { heads, entries }
    }

    pub fn targets(&self, message: Message) -> impl Iterator<Item = usize> + '_ {
        let mut cursor = self.cursor(message);
        std::iter::from_fn(move || self.next_target(&mut cursor))
    }

    /// The cursor does not borrow the table, so the caller can apply each value in place.
    pub fn cursor(&self, message: Message) -> TargetCursor {
        TargetCursor(
            message
                .source
                .index()
                .filter(|_| message.channel < 16)
                .map_or([NONE; 2], |source| {
                    [
                        self.heads[usize::from(message.channel)][source],
                        self.heads[ANY][source],
                    ]
                }),
        )
    }

    pub fn next_target(&self, cursor: &mut TargetCursor) -> Option<usize> {
        let head = cursor.0.iter_mut().find(|head| **head != NONE)?;
        let index = usize::from(*head);
        *head = self.entries[index].unwrap().1;
        Some(index)
    }

    fn mapping(&self, index: usize) -> Option<Mapping> {
        self.entries[index].map(|(mapping, _)| mapping)
    }
}

pub struct TargetCursor([u16; 2]);

#[derive(Default)]
struct ControlState {
    last_written: Option<f32>,
    previous_position: Option<f32>,
    caught: bool,
    high: Option<bool>,
}

pub struct Mapper {
    params: ParamTable,
    states: Box<[ControlState]>,
}

impl Mapper {
    pub fn new(params: ParamTable) -> Self {
        Self {
            params,
            states: (0..params.entries().len())
                .map(|_| ControlState::default())
                .collect(),
        }
    }

    /// Retain the position and edge history of controls whose mapping stayed the same.
    pub fn replace_table(&mut self, old: &CcTable, new: &CcTable) {
        for (index, state) in self.states.iter_mut().enumerate() {
            if old.mapping(index) != new.mapping(index) {
                *state = ControlState::default();
            }
        }
    }

    /// Called for each index yielded by the table for this message.
    pub fn apply(
        &mut self,
        table: &CcTable,
        index: usize,
        message: Message,
        current: f32,
    ) -> Option<f32> {
        let mapping = table.mapping(index)?;
        let desc = &self.params.entries()[index];
        let state = &mut self.states[index];
        let max = if message.source == Source::PitchBend {
            16383
        } else {
            127
        };
        let fraction = f32::from(message.value.min(max)) / f32::from(max);
        let x = if mapping.invert {
            1.0 - fraction
        } else {
            fraction
        };
        let switch = desc.labels.len() == 2;
        let high = x >= 0.5;
        if switch && mapping.mode == SwitchMode::Toggle {
            let previous = state.high.replace(high);
            return (high && previous == Some(false)).then_some(1.0 - current);
        }

        let (lo, hi) = if switch { (0.0, 1.0) } else { mapping.range };
        let position = lo + x * (hi - lo);
        let previous = state.previous_position.replace(position);
        if mapping.pick_up {
            if state.last_written != Some(current) {
                state.caught = false;
            }
            if !state.caught {
                let target = to_position(desc, current).clamp(lo, hi);
                let half_step = 0.5 / f32::from(max) * (hi - lo);
                let reached = (position - target).abs() <= half_step;
                let crossed = previous.is_some_and(|p| {
                    (p < target && position >= target) || (p > target && position <= target)
                });
                if !reached && !crossed {
                    return None;
                }
                state.caught = true;
            }
        }
        let value = if switch {
            f32::from(u8::from(high))
        } else {
            desc.clamp(from_position(desc, position))
        };
        state.last_written = Some(value);
        Some(value)
    }
}

/// The pedals, which their fixed controllers move past the map (T-082 D2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pedal {
    Sustain,
    Sostenuto,
    Soft,
}

impl Pedal {
    pub const ALL: [Self; 3] = [Self::Sustain, Self::Sostenuto, Self::Soft];

    pub fn from_cc(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|pedal| pedal.cc() == number)
    }

    pub fn cc(self) -> u8 {
        match self {
            Self::Sustain => 64,
            Self::Sostenuto => 66,
            Self::Soft => 67,
        }
    }
}

/// Which pedals have the opposite polarity, indexed by `Pedal as usize` (T-143).
pub type InvertedPedals = [bool; 3];

/// [`InvertedPedals`] shared with the audio thread.
#[derive(Debug, Default)]
pub struct PedalPolarity(AtomicU8);

impl PedalPolarity {
    pub fn new(inverted: InvertedPedals) -> Self {
        let polarity = Self::default();
        polarity.store(inverted);
        polarity
    }

    pub fn load(&self) -> InvertedPedals {
        let bits = self.0.load(Ordering::Relaxed);
        Pedal::ALL.map(|pedal| bits & (1 << pedal as u8) != 0)
    }

    pub fn store(&self, inverted: InvertedPedals) {
        let bits = Pedal::ALL
            .into_iter()
            .map(|pedal| u8::from(inverted[pedal as usize]) << pedal as u8)
            .sum();
        self.0.store(bits, Ordering::Relaxed);
    }

    pub fn set(&self, pedal: Pedal, inverted: bool) {
        let bit = 1 << pedal as u8;
        if inverted {
            self.0.fetch_or(bit, Ordering::Relaxed);
        } else {
            self.0.fetch_and(!bit, Ordering::Relaxed);
        }
    }
}

/// The audio thread's last controller value of each pedal on each port. A pedal that has sent
/// nothing since the start or the last reset is up, whatever its polarity (T-143 D1).
#[derive(Debug)]
pub struct PedalInputs<const PORTS: usize> {
    values: [[Option<u8>; PORTS]; 3],
    inverted: InvertedPedals,
}

impl<const PORTS: usize> PedalInputs<PORTS> {
    pub fn new(inverted: InvertedPedals) -> Self {
        Self {
            values: [[None; PORTS]; 3],
            inverted,
        }
    }

    /// The pedal's position, 0 (up) to 127: the port that holds it furthest down counts.
    pub fn position(&self, pedal: Pedal) -> u8 {
        let inverted = self.inverted[pedal as usize];
        self.values[pedal as usize]
            .into_iter()
            .flatten()
            .map(|value| if inverted { 127 - value } else { value })
            .max()
            .unwrap_or(0)
    }

    /// Records a controller message and returns the pedal's new position.
    pub fn set(&mut self, pedal: Pedal, port: usize, value: u8) -> u8 {
        self.values[pedal as usize][port] = Some(value.min(127));
        self.position(pedal)
    }

    /// Forgets a port that went away. Returns the new position if it changed.
    pub fn release(&mut self, pedal: Pedal, port: usize) -> Option<u8> {
        let before = self.position(pedal);
        self.values[pedal as usize][port] = None;
        let after = self.position(pedal);
        (after != before).then_some(after)
    }

    /// Takes the pedal's polarity from the user. Returns the new position if it changed, so a
    /// pedal that has reported its state follows at once.
    pub fn set_inverted(&mut self, pedal: Pedal, inverted: bool) -> Option<u8> {
        let before = self.position(pedal);
        self.inverted[pedal as usize] = inverted;
        let after = self.position(pedal);
        (after != before).then_some(after)
    }

    /// All pedals up until they move again.
    pub fn clear(&mut self) {
        self.values = [[None; PORTS]; 3];
    }
}

fn from_position(desc: &ParamDesc, position: f32) -> f32 {
    if position <= 0.0 {
        return desc.min;
    }
    if position >= 1.0 {
        return desc.max;
    }
    match desc.scale {
        Scale::Log => (desc.min.ln() + position * (desc.max.ln() - desc.min.ln())).exp(),
        _ => desc.min + position * (desc.max - desc.min),
    }
}

fn to_position(desc: &ParamDesc, value: f32) -> f32 {
    if desc.min == desc.max {
        return 0.0;
    }
    match desc.scale {
        Scale::Log => (value.ln() - desc.min.ln()) / (desc.max.ln() - desc.min.ln()),
        _ => (value - desc.min) / (desc.max - desc.min),
    }
}
