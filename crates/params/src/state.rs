use std::collections::BTreeSet;

use crate::midi_map::{Mapping, MidiMap, Source, SwitchMode};
use crate::{EditLimits, NoteRecord, ParamStore, StringRecord};

/// Maximum performance transpose in semitones, in either direction.
pub const MAX_TRANSPOSE: i8 = 48;

const VERSION: u8 = 4;
pub(crate) const MAX_PARAMETERS: usize = 1024;
const MAX_STATE_BYTES: usize = 64 * 1024;
const RECORD: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct ModelId {
    pub name: String,
    pub version: String,
}

/// The editor appearance preference stored in the project's EDIT section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Theme {
    #[default]
    System = 0,
    Light = 1,
    Dark = 2,
}

impl From<u8> for Theme {
    fn from(value: u8) -> Self {
        match value {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::System,
        }
    }
}

/// `EDIT` v1 is `[1, theme]`; v2 (T-045) adds the editor size, `[2, theme, width u16,
/// height u16]` in logical points. v1 is still written while no size is kept, so older builds
/// keep reading the theme.
const EDIT_V1: u8 = 1;
const EDIT_V2: u8 = 2;
const SCAL_VERSION: u8 = 1;
/// `NOTE` v1 (T-047 D5): `[1, count u16, count × (midi u8, field u16, value f32)]`.
const STRG_VERSION: u8 = 1;
const STRG_RECORD: usize = 8;
const NOTE_VERSION: u8 = 1;
const NOTE_RECORD: usize = 7;
// MIDI v1: version, count u16, then id u32, source, channel, flags, lo f32, hi f32.
const MIDI_VERSION: u8 = 1;
const MIDI_RECORD: usize = 15;

/// A loaded Scala tuning (T-049 D6): the files' names and their text, so that a project or a
/// preset plays the same on a machine without the files. An empty `kbm` means no mapping.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct TuningFiles {
    pub scl_name: String,
    pub scl: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kbm_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kbm: String,
}

impl TuningFiles {
    /// Largest accepted `.scl` or `.kbm` text, in bytes.
    pub const MAX_FILE_BYTES: usize = 16 * 1024;
    /// Largest accepted file name, in bytes.
    pub const MAX_NAME_BYTES: usize = 255;

    /// Whether every field is within its limit.
    pub fn is_within_limits(&self) -> bool {
        self.scl.len() <= Self::MAX_FILE_BYTES
            && self.kbm.len() <= Self::MAX_FILE_BYTES
            && self.scl_name.len() <= Self::MAX_NAME_BYTES
            && self.kbm_name.len() <= Self::MAX_NAME_BYTES
    }
}

/// A main-thread copy of instrument values and editor preferences, with an optional model
/// identity and Scala tuning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub params: Vec<(u32, f32)>,
    pub model: Option<ModelId>,
    pub theme: Theme,
    /// The editor's last size in logical points (T-045), `None` for the default size.
    pub editor_size: Option<[u16; 2]>,
    pub tuning: Option<TuningFiles>,
    /// Per-note edits (T-047), in the `NOTE` section; empty writes no section.
    pub notes: Vec<NoteRecord>,
    pub strings: Vec<StringRecord>,
    pub transpose: i8,
    pub midi: Option<MidiMap>,
}

impl Snapshot {
    /// Encodes v4. Returns `None` if the record count or encoded size exceeds the format limits.
    pub fn to_state(&self, limits: EditLimits) -> Option<Vec<u8>> {
        if self.params.len() > MAX_PARAMETERS
            || self
                .midi
                .as_ref()
                .is_some_and(|map| map.len() > MAX_PARAMETERS)
        {
            return None;
        }
        if self.notes.len() > usize::from(limits.note_records)
            || self.strings.len() > usize::from(limits.string_records)
        {
            return None;
        }
        let count = 2
            + u16::from(self.model.is_some())
            + u16::from(self.tuning.is_some())
            + u16::from(!self.notes.is_empty())
            + u16::from(!self.strings.is_empty())
            + u16::from(self.midi.is_some())
            + u16::from(self.transpose != 0);
        let mut bytes = vec![VERSION];
        bytes.extend(count.to_le_bytes());
        bytes.extend(b"PARM");
        bytes.extend(((2 + self.params.len() * RECORD) as u32).to_le_bytes());
        bytes.extend((self.params.len() as u16).to_le_bytes());
        for (id, value) in &self.params {
            bytes.extend(id.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        if let Some(model) = &self.model {
            let name_len = u16::try_from(model.name.len()).ok()?;
            let version_len = u16::try_from(model.version.len()).ok()?;
            let len = 4 + usize::from(name_len) + usize::from(version_len);
            bytes.extend(b"MODL");
            bytes.extend((len as u32).to_le_bytes());
            bytes.extend(name_len.to_le_bytes());
            bytes.extend(model.name.as_bytes());
            bytes.extend(version_len.to_le_bytes());
            bytes.extend(model.version.as_bytes());
        }
        if let Some(tuning) = &self.tuning {
            if !tuning.is_within_limits() {
                return None;
            }
            let fields = [&tuning.scl_name, &tuning.scl, &tuning.kbm_name, &tuning.kbm];
            let len = 1 + fields.iter().map(|f| 2 + f.len()).sum::<usize>();
            bytes.extend(b"SCAL");
            bytes.extend((len as u32).to_le_bytes());
            bytes.push(SCAL_VERSION);
            for field in fields {
                bytes.extend((field.len() as u16).to_le_bytes());
                bytes.extend(field.as_bytes());
            }
        }
        if !self.notes.is_empty() {
            bytes.extend(b"NOTE");
            bytes.extend(((3 + self.notes.len() * NOTE_RECORD) as u32).to_le_bytes());
            bytes.push(NOTE_VERSION);
            bytes.extend((self.notes.len() as u16).to_le_bytes());
            for note in &self.notes {
                bytes.push(note.midi);
                bytes.extend(note.field.to_le_bytes());
                bytes.extend(note.value.to_le_bytes());
            }
        }
        if !self.strings.is_empty() {
            bytes.extend(b"STRG");
            bytes.extend(((3 + self.strings.len() * STRG_RECORD) as u32).to_le_bytes());
            bytes.push(STRG_VERSION);
            bytes.extend((self.strings.len() as u16).to_le_bytes());
            for note in &self.strings {
                bytes.extend([note.midi, note.string]);
                bytes.extend(note.field.to_le_bytes());
                bytes.extend(note.value.to_le_bytes());
            }
        }
        if self.transpose != 0 {
            bytes.extend(b"TRNS");
            bytes.extend(2u32.to_le_bytes());
            bytes.extend([1, self.transpose as u8]);
        }
        if let Some(map) = &self.midi {
            let count = map.values().filter(|mapping| mapping.is_valid()).count();
            bytes.extend(b"MIDI");
            bytes.extend(((3 + count * MIDI_RECORD) as u32).to_le_bytes());
            bytes.push(MIDI_VERSION);
            bytes.extend((count as u16).to_le_bytes());
            for (&id, mapping) in map.iter().filter(|(_, mapping)| mapping.is_valid()) {
                let flags = u8::from(mapping.invert)
                    | (u8::from(mapping.mode == SwitchMode::Toggle) << 1)
                    | (u8::from(mapping.pick_up) << 2);
                bytes.extend(id.to_le_bytes());
                bytes.extend([
                    mapping.source.index().unwrap() as u8,
                    mapping.channel.unwrap_or(255),
                    flags,
                ]);
                bytes.extend(mapping.range.0.to_le_bytes());
                bytes.extend(mapping.range.1.to_le_bytes());
            }
        }
        bytes.extend(b"EDIT");
        match self.editor_size {
            None => {
                bytes.extend(2u32.to_le_bytes());
                bytes.extend([EDIT_V1, self.theme as u8]);
            }
            Some([width, height]) => {
                bytes.extend(6u32.to_le_bytes());
                bytes.extend([EDIT_V2, self.theme as u8]);
                bytes.extend(width.to_le_bytes());
                bytes.extend(height.to_le_bytes());
            }
        }
        (bytes.len() <= MAX_STATE_BYTES).then_some(bytes)
    }

    /// Decodes v1–v4. Legacy layouts supply the positional ids for v1 and v2.
    pub fn from_state(limits: EditLimits, bytes: &[u8], legacy: &[&[u32]]) -> Option<Self> {
        if bytes.len() > MAX_STATE_BYTES {
            return None;
        }
        let (&version, data) = bytes.split_first()?;
        let params = match version {
            VERSION => return Self::from_sections(data, limits),
            3 => decode_records(data)?,
            1 | 2 => {
                let ids = legacy.get(usize::from(version - 1))?;
                if ids.len() > MAX_PARAMETERS || data.len() != ids.len() * 4 {
                    return None;
                }
                let (values, _) = data.as_chunks::<4>();
                ids.iter()
                    .copied()
                    .zip(values.iter().copied().map(f32::from_le_bytes))
                    .collect()
            }
            _ => return None,
        };
        Some(Self {
            params,
            ..Self::default()
        })
    }

    fn from_sections(data: &[u8], limits: EditLimits) -> Option<Self> {
        let (count, mut sections) = data.split_first_chunk::<2>()?;
        let mut tags = BTreeSet::new();
        let mut params = None;
        let mut model = None;
        let mut theme = Theme::System;
        let mut editor_size = None;
        let mut tuning = None;
        let mut notes = Vec::new();
        let mut strings = Vec::new();
        let mut transpose = 0;
        let mut midi = None;
        for _ in 0..u16::from_le_bytes(*count) {
            let (tag, rest) = sections.split_first_chunk::<4>()?;
            let (len, rest) = rest.split_first_chunk::<4>()?;
            let len = usize::try_from(u32::from_le_bytes(*len)).ok()?;
            let (section, rest) = rest.split_at_checked(len)?;
            sections = rest;
            if !tags.insert(*tag) {
                return None;
            }
            match tag {
                b"PARM" => params = Some(decode_records(section)?),
                b"MODL" => {
                    let (name, rest) = decode_string(section)?;
                    let (version, rest) = decode_string(rest)?;
                    if !rest.is_empty() {
                        return None;
                    }
                    model = Some(ModelId {
                        name: name.into(),
                        version: version.into(),
                    });
                }
                b"EDIT" => match section {
                    [EDIT_V1, value] => theme = Theme::from(*value),
                    [EDIT_V2, value, w0, w1, h0, h1] => {
                        theme = Theme::from(*value);
                        editor_size = Some([
                            u16::from_le_bytes([*w0, *w1]),
                            u16::from_le_bytes([*h0, *h1]),
                        ]);
                    }
                    _ => {}
                },
                b"SCAL" => tuning = Some(decode_tuning(section)?),
                b"STRG" => strings = decode_strings(section, limits.string_records)?,
                b"TRNS" => {
                    if let [1, value] = section {
                        let shift = *value as i8;
                        if (-MAX_TRANSPOSE..=MAX_TRANSPOSE).contains(&shift) {
                            transpose = shift;
                        }
                    }
                }
                b"MIDI" => midi = decode_midi(section),
                b"NOTE" => notes = decode_notes(section, limits.note_records)?,
                _ => {}
            }
        }
        if !sections.is_empty() {
            return None;
        }
        Some(Self {
            params: params?,
            model,
            theme,
            editor_size,
            tuning,
            notes,
            strings,
            transpose,
            midi,
        })
    }
}

/// Ignore a malformed or later MIDI section while keeping the other project data.
fn decode_midi(section: &[u8]) -> Option<MidiMap> {
    let (&MIDI_VERSION, rest) = section.split_first()? else {
        return None;
    };
    let (count, records) = rest.split_first_chunk::<2>()?;
    let count = usize::from(u16::from_le_bytes(*count));
    if count > MAX_PARAMETERS || records.len() != count * MIDI_RECORD {
        return None;
    }
    let mut map = MidiMap::new();
    for &[
        a,
        b,
        c,
        d,
        source,
        channel,
        flags,
        l0,
        l1,
        l2,
        l3,
        h0,
        h1,
        h2,
        h3,
    ] in records.as_chunks::<MIDI_RECORD>().0
    {
        let Some(source) = Source::from_index(source) else {
            continue;
        };
        let mapping = Mapping {
            source,
            channel: (channel != 255).then_some(channel),
            invert: flags & 1 != 0,
            mode: if flags & 2 != 0 {
                SwitchMode::Toggle
            } else {
                SwitchMode::Momentary
            },
            pick_up: flags & 4 != 0,
            range: (
                f32::from_le_bytes([l0, l1, l2, l3]),
                f32::from_le_bytes([h0, h1, h2, h3]),
            ),
        };
        if flags & !7 == 0 && mapping.is_valid() {
            map.insert(u32::from_le_bytes([a, b, c, d]), mapping);
        }
    }
    Some(map)
}

/// A `NOTE` section. A later version is skipped (an older build keeps the rest of the state);
/// a malformed v1 section refuses the state, like a malformed `SCAL`.
fn decode_notes(section: &[u8], max_records: u16) -> Option<Vec<NoteRecord>> {
    let (&version, rest) = section.split_first()?;
    if version != NOTE_VERSION {
        return Some(Vec::new());
    }
    let (count, records) = rest.split_first_chunk::<2>()?;
    let count = usize::from(u16::from_le_bytes(*count));
    if count > usize::from(max_records) || records.len() != count * NOTE_RECORD {
        return None;
    }
    let (records, _) = records.as_chunks::<NOTE_RECORD>();
    Some(
        records
            .iter()
            .map(|&[midi, f0, f1, v0, v1, v2, v3]| NoteRecord {
                midi,
                field: u16::from_le_bytes([f0, f1]),
                value: f32::from_le_bytes([v0, v1, v2, v3]),
            })
            .collect(),
    )
}

fn decode_strings(section: &[u8], max_records: u16) -> Option<Vec<StringRecord>> {
    let (&version, rest) = section.split_first()?;
    if version != STRG_VERSION {
        return Some(Vec::new());
    }
    let (count, records) = rest.split_first_chunk::<2>()?;
    let count = usize::from(u16::from_le_bytes(*count));
    if count > usize::from(max_records) || records.len() != count * STRG_RECORD {
        return None;
    }
    let (records, _) = records.as_chunks::<STRG_RECORD>();
    Some(
        records
            .iter()
            .map(|&[midi, string, f0, f1, v0, v1, v2, v3]| StringRecord {
                midi,
                string,
                field: u16::from_le_bytes([f0, f1]),
                value: f32::from_le_bytes([v0, v1, v2, v3]),
            })
            .collect(),
    )
}

/// A `SCAL` section: version, then name and text of the `.scl` and the `.kbm`, each a
/// length-prefixed UTF-8 string. Another version or anything past the limits is refused.
fn decode_tuning(section: &[u8]) -> Option<TuningFiles> {
    let (&SCAL_VERSION, rest) = section.split_first()? else {
        return None;
    };
    let (scl_name, rest) = decode_string(rest)?;
    let (scl, rest) = decode_string(rest)?;
    let (kbm_name, rest) = decode_string(rest)?;
    let (kbm, rest) = decode_string(rest)?;
    let files = TuningFiles {
        scl_name: scl_name.into(),
        scl: scl.into(),
        kbm_name: kbm_name.into(),
        kbm: kbm.into(),
    };
    (rest.is_empty() && files.is_within_limits()).then_some(files)
}

fn decode_records(data: &[u8]) -> Option<Vec<(u32, f32)>> {
    let (count, records) = data.split_first_chunk::<2>()?;
    let count = usize::from(u16::from_le_bytes(*count));
    if count > MAX_PARAMETERS || records.len() != count * RECORD {
        return None;
    }
    let (records, _) = records.as_chunks::<RECORD>();
    Some(
        records
            .iter()
            .map(|record| {
                let (id, value) = record.split_first_chunk::<4>().unwrap();
                (
                    u32::from_le_bytes(*id),
                    f32::from_le_bytes(value.try_into().unwrap()),
                )
            })
            .collect(),
    )
}

fn decode_string(data: &[u8]) -> Option<(&str, &[u8])> {
    let (len, data) = data.split_first_chunk::<2>()?;
    let (value, rest) = data.split_at_checked(usize::from(u16::from_le_bytes(*len)))?;
    Some((str::from_utf8(value).ok()?, rest))
}

impl ParamStore {
    /// A stream reader can read one extra byte to detect overflow.
    pub const MAX_STATE_BYTES: usize = MAX_STATE_BYTES;

    /// Captures values in table order, including edits waiting for host acceptance.
    pub fn snapshot(&self, model: Option<ModelId>) -> Snapshot {
        Snapshot {
            params: self
                .cells
                .iter()
                .map(|cell| (cell.desc().id, cell.value()))
                .collect(),
            model,
            ..Snapshot::default()
        }
    }

    pub fn save_state(&self) -> Vec<u8> {
        self.snapshot(None)
            .to_state(EditLimits::default())
            .expect("a validated parameter table fits in state v4")
    }

    /// Loads v1–v4. Invalid payloads leave the store untouched. Call on the main thread.
    pub fn load_state(&self, limits: EditLimits, bytes: &[u8], legacy: &[&[u32]]) -> bool {
        let Some(snapshot) = Snapshot::from_state(limits, bytes, legacy) else {
            return false;
        };
        self.apply_snapshot(&snapshot);
        true
    }

    /// Unknown ids are ignored, missing ids reset to defaults, and the last record for an id
    /// wins. Each cell gets one state-load write. Call on the main thread.
    pub fn apply_snapshot(&self, snapshot: &Snapshot) {
        let mut values = [None; MAX_PARAMETERS];
        for &(id, value) in &snapshot.params {
            if let Some(index) = self.table.index(id) {
                values[index] = Some(value);
            }
        }
        for (cell, value) in self.cells.iter().zip(values) {
            cell.load_value(value.unwrap_or(cell.desc().default));
        }
    }
}
