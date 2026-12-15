//! Shared parameter descriptions, value exchange, and state for instruments.

#![deny(unsafe_code)]

use std::fmt;

mod cell;
pub use cell::{GuiEvent, ParamCell};
pub mod midi_map;
mod note;
mod preset;
mod state;
pub use note::{EditLimits, NoteRecord, StringRecord, field_key, note_name, parse_note};
pub use preset::{PresetError, PresetFormat, PresetMetadata};
pub use state::{MAX_TRANSPOSE, ModelId, Snapshot, Theme, TuningFiles};

#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod tests;

/// Slider mapping. The value in the store and in the host is always in plain units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Linear,
    /// A linear range with whole-number steps and numeric text.
    Integer,
    Log,
}

/// When the engine applies a parameter change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Smoothed,
    AtStrike,
    Recompute,
}

#[derive(Clone, Copy, Debug)]
pub struct ParamDesc {
    pub id: u32,
    /// The stable host name used by CLAP and automation lanes.
    pub name: &'static str,
    pub key: &'static str,
    pub short: &'static str,
    pub description: &'static str,
    pub group: &'static str,
    pub unit: &'static str,
    /// Labels indexed by plain value. An empty slice describes a continuous control.
    pub labels: &'static [&'static str],
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub scale: Scale,
    pub class: Class,
    pub decimals: usize,
    pub automatable: bool,
}

impl ParamDesc {
    /// Editor catalogue entries in the given namespace.
    pub fn text_pairs(&self, namespace: &str) -> impl Iterator<Item = (String, &'static str)> {
        let key = self.key;
        [
            (format!("{namespace}.{key}.short"), self.short),
            (format!("{namespace}.{key}.description"), self.description),
        ]
        .into_iter()
        .chain(
            self.labels
                .iter()
                .enumerate()
                .map(move |(index, label)| (format!("{namespace}.{key}.value.{index}"), *label)),
        )
    }

    pub fn clamp(&self, value: f32) -> f32 {
        if value.is_nan() {
            self.default
        } else {
            let value = value.clamp(self.min, self.max);
            if self.labels.is_empty() && self.scale != Scale::Integer {
                value
            } else {
                value.round()
            }
        }
    }

    pub fn format(&self, value: f64, out: &mut impl fmt::Write) -> fmt::Result {
        if !self.labels.is_empty() {
            return out.write_str(self.labels[self.clamp(value as f32) as usize]);
        }
        write!(
            out,
            "{value:.decimals$} {}",
            self.unit,
            decimals = self.decimals
        )
    }

    pub fn parse(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        if !self.labels.is_empty() {
            return self
                .labels
                .iter()
                .position(|label| *label == text)
                .map(|index| index as f64);
        }
        let value = text
            .strip_suffix(self.unit)
            .unwrap_or(text)
            .trim()
            .parse::<f64>()
            .ok()?;
        value.is_finite().then(|| {
            let value = value.clamp(f64::from(self.min), f64::from(self.max));
            // Whole-number steps, as `clamp` stores them (review L3).
            if self.scale == Scale::Integer {
                value.round()
            } else {
                value
            }
        })
    }
}

/// A validated static parameter table. Indices address the store; ids address saved state.
#[derive(Clone, Copy, Debug)]
pub struct ParamTable {
    entries: &'static [ParamDesc],
}

impl ParamTable {
    /// Panics for invalid or duplicate ids, invalid ranges, or a table too large to save.
    pub const fn new(entries: &'static [ParamDesc]) -> Self {
        assert!(entries.len() <= state::MAX_PARAMETERS);
        let mut i = 0;
        while i < entries.len() {
            let desc = &entries[i];
            assert!(desc.id != 0, "parameter id must be nonzero");
            assert!(desc.min.is_finite() && desc.max.is_finite() && desc.default.is_finite());
            assert!(desc.min <= desc.default && desc.default <= desc.max);
            if desc.labels.is_empty() {
                assert!(desc.min < desc.max);
            } else {
                assert!(
                    desc.min == 0.0
                        && desc.max == (desc.labels.len() - 1) as f32
                        && desc.default == (desc.default as usize) as f32
                        && matches!(desc.scale, Scale::Linear),
                    "stepped parameters need a linear range of label indices and an integer default"
                );
            }
            assert!(
                !matches!(desc.scale, Scale::Log) || desc.min > 0.0,
                "a logarithmic parameter needs a positive range"
            );
            let mut j = 0;
            while j < i {
                assert!(entries[j].id != desc.id, "duplicate parameter id");
                j += 1;
            }
            i += 1;
        }
        Self { entries }
    }

    pub const fn entries(self) -> &'static [ParamDesc] {
        self.entries
    }

    pub fn index(self, id: u32) -> Option<usize> {
        self.entries.iter().position(|desc| desc.id == id)
    }
}

/// One atomic cell per table entry, allocated when the store is constructed.
#[derive(Debug)]
pub struct ParamStore {
    table: ParamTable,
    cells: Box<[ParamCell]>,
}

impl ParamStore {
    pub fn table(&self) -> ParamTable {
        self.table
    }
    pub fn new(table: ParamTable) -> Self {
        Self {
            table,
            cells: table.entries().iter().map(ParamCell::new).collect(),
        }
    }

    pub fn cells(&self) -> &[ParamCell] {
        &self.cells
    }

    pub fn cell(&self, index: usize) -> Option<&ParamCell> {
        self.cells.get(index)
    }

    pub fn needs_gui_flush(&self) -> bool {
        self.cells.iter().any(ParamCell::needs_gui_flush)
    }

    /// Calls `push` for pending events and `accepted` once for each value the host accepted.
    /// The caller serializes consumers, as CLAP does for process and flush.
    pub fn emit_gui_changes(
        &self,
        mut push: impl FnMut(usize, GuiEvent) -> bool,
        mut accepted: impl FnMut(usize, f32),
    ) {
        for (index, cell) in self.cells.iter().enumerate() {
            if let Some(value) = cell.emit_gui_change(&mut |event| push(index, event)) {
                accepted(index, value);
            }
        }
    }
}
