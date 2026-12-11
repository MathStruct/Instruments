use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::{
    EditLimits, ModelId, NoteRecord, ParamTable, Snapshot, StringRecord, TuningFiles, field_key,
    note_name, parse_note,
};

const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub struct PresetFormat {
    pub id: &'static str,
    pub name: &'static str,
}

impl PresetFormat {
    fn tag(self) -> String {
        format!("instruments-{}-preset", self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct PresetMetadata {
    pub name: String,
    pub creator: String,
    pub description: String,
}

#[derive(Debug)]
pub enum PresetError {
    TooLarge(&'static str),
    /// A Scala file or name in `[tuning]` exceeds [`TuningFiles`]'s limits.
    TuningTooLarge,
    UnsupportedFormat(&'static str),
    WrongFormat {
        name: &'static str,
        expected: String,
        actual: String,
    },
    Decode(toml::de::Error),
    Encode(toml::ser::Error),
}

impl fmt::Display for PresetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(name) => write!(f, "Instruments {name} preset exceeds 64 KiB"),
            Self::TuningTooLarge => {
                f.write_str("Scala file in the preset exceeds 16 KiB or its name 255 bytes")
            }
            Self::UnsupportedFormat(name) => {
                write!(f, "Unsupported Instruments {name} preset format or version")
            }
            Self::WrongFormat {
                name,
                expected,
                actual,
            } => write!(
                f,
                "Unsupported Instruments {name} preset format {actual:?}; expected {expected:?}"
            ),
            Self::Decode(error) => error.fmt(f),
            Self::Encode(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for PresetError {}

#[derive(Deserialize, Serialize)]
struct PresetFile {
    format: String,
    format_version: u32,
    preset: PresetMetadata,
    model: Option<ModelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tuning: Option<TuningFiles>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    params: Table,
    /// Per-note edits (T-047 D6): `[notes.C4]` (or `[notes."60"]`), keys = field keys.
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    notes: Table,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    strings: Table,
}

fn number(value: &Value) -> f32 {
    match value {
        Value::Float(value) if !value.is_finite() => f32::NAN,
        Value::Float(value) => value.clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32,
        Value::Integer(value) => *value as f32,
        // Like a non-finite number: a known id takes its default, an unknown id is ignored.
        _ => f32::NAN,
    }
}

/// The field id a `[notes]` key names: a field key (`hammer_contact`) or a number.
fn field_id(key: &str, fields: ParamTable) -> u16 {
    fields
        .entries()
        .iter()
        .find(|desc| field_key(desc.name) == key)
        .map(|desc| desc.id)
        .or_else(|| key.parse::<u32>().ok())
        .and_then(|id| u16::try_from(id).ok())
        .unwrap_or(NoteRecord::UNKNOWN_FIELD)
}

fn write_field(text: &mut String, fields: ParamTable, field: u16, value: f32) {
    let desc = fields.index(u32::from(field)).map(|i| &fields.entries()[i]);
    match desc {
        Some(desc) => write!(text, "{}", field_key(desc.name)).unwrap(),
        None => write!(text, "\"{}\"", field).unwrap(),
    }
    write!(text, " = {}", Value::Float(f64::from(value))).unwrap();
    if let Some(desc) = desc {
        write!(text, " # {} ({})", desc.name, desc.unit).unwrap();
    }
    text.push('\n');
}

impl Snapshot {
    pub const MAX_PRESET_BYTES: usize = 64 * 1024;

    /// Reads a preset. Non-finite or non-numeric values use the parameter's default on
    /// application. `fields` names the per-note fields of `[notes]`; unknown notes and fields
    /// come back as [`NoteRecord::UNKNOWN_NOTE`] and [`NoteRecord::UNKNOWN_FIELD`] records, so
    /// that the plugin can report them.
    pub fn from_preset(
        format: PresetFormat,
        limits: EditLimits,
        text: &str,
        fields: ParamTable,
        string_fields: ParamTable,
    ) -> Result<(Self, PresetMetadata), PresetError> {
        if text.len() > Self::MAX_PRESET_BYTES {
            return Err(PresetError::TooLarge(format.name));
        }
        let file: PresetFile = toml::from_str(text).map_err(PresetError::Decode)?;
        let expected = format.tag();
        if file.format != expected
            && file
                .format
                .strip_prefix("instruments-")
                .and_then(|tag| tag.strip_suffix("-preset"))
                .is_some_and(|id| !id.is_empty())
        {
            return Err(PresetError::WrongFormat {
                name: format.name,
                expected,
                actual: file.format,
            });
        }
        if file.format != expected || file.format_version != VERSION {
            return Err(PresetError::UnsupportedFormat(format.name));
        }
        if file.tuning.as_ref().is_some_and(|t| !t.is_within_limits()) {
            return Err(PresetError::TuningTooLarge);
        }
        let mut params = Vec::new();
        for (key, value) in file.params {
            let Ok(id) = key.parse::<u32>() else {
                continue;
            };
            params.push((id, number(&value)));
        }
        params.sort_by_key(|(id, _)| *id);
        let mut notes = Vec::new();
        for (key, value) in &file.notes {
            let midi = parse_note(key, limits.notes()).unwrap_or(NoteRecord::UNKNOWN_NOTE);
            let Value::Table(table) = value else {
                notes.push(NoteRecord {
                    midi,
                    field: NoteRecord::UNKNOWN_FIELD,
                    value: f32::NAN,
                });
                continue;
            };
            for (key, value) in table {
                notes.push(NoteRecord {
                    midi,
                    field: field_id(key, fields),
                    value: number(value),
                });
            }
        }
        if notes.len() > usize::from(limits.note_records) {
            return Err(PresetError::TooLarge(format.name));
        }
        let mut strings = Vec::new();
        for (key, value) in &file.strings {
            let midi = parse_note(key, limits.notes()).unwrap_or(StringRecord::UNKNOWN_NOTE);
            let invalid = StringRecord {
                midi,
                string: StringRecord::UNKNOWN_STRING,
                field: StringRecord::UNKNOWN_FIELD,
                value: f32::NAN,
            };
            let Value::Table(note) = value else {
                strings.push(invalid);
                continue;
            };
            for (key, value) in note {
                let string = key
                    .parse::<u8>()
                    .ok()
                    .filter(|&n| {
                        (1..=limits.strings_per_note).contains(&n) && !key.starts_with(['0', '+'])
                    })
                    .map_or(StringRecord::UNKNOWN_STRING, |n| n - 1);
                let Value::Table(fields) = value else {
                    strings.push(StringRecord { string, ..invalid });
                    continue;
                };
                for (key, value) in fields {
                    strings.push(StringRecord {
                        midi,
                        string,
                        field: field_id(key, string_fields),
                        value: number(value),
                    });
                }
            }
        }
        if strings.len() > usize::from(limits.string_records) {
            return Err(PresetError::TooLarge(format.name));
        }
        strings.sort_by_key(|r| (r.midi, r.string, r.field));
        notes.sort_by_key(|note| (note.midi, note.field));
        Ok((
            Self {
                params,
                model: file.model,
                tuning: file.tuning,
                notes,
                strings,
                ..Self::default()
            },
            file.preset,
        ))
    }

    /// Writes a preset with parameter names from the supplied table as comments, and the
    /// per-note edits under `[notes.<name>]` with the field keys of `fields`.
    pub fn to_preset(
        &self,
        format: PresetFormat,
        limits: EditLimits,
        metadata: &PresetMetadata,
        table: ParamTable,
        fields: ParamTable,
        string_fields: ParamTable,
    ) -> Result<String, PresetError> {
        let header = PresetFile {
            format: format.tag(),
            format_version: VERSION,
            preset: metadata.clone(),
            model: self.model.clone(),
            tuning: self.tuning.clone(),
            params: Table::new(),
            notes: Table::new(),
            strings: Table::new(),
        };
        let mut text = toml::to_string(&header).map_err(PresetError::Encode)?;
        text.push_str("\n[params]\n");
        let records: BTreeMap<_, _> = self.params.iter().copied().collect();
        for (id, value) in records {
            write!(text, "\"{id}\" = {}", Value::Float(f64::from(value))).unwrap();
            if let Some(index) = table.index(id) {
                let name = table.entries()[index].name.replace(['\n', '\r'], " ");
                write!(text, " # {name}").unwrap();
            }
            text.push('\n');
        }
        let mut notes: Vec<_> = self
            .notes
            .iter()
            .filter(|n| limits.notes().contains(&n.midi))
            .collect();
        notes.sort_by_key(|note| (note.midi, note.field));
        let mut last = None;
        for note in notes {
            if last != Some(note.midi) {
                last = Some(note.midi);
                let name = note_name(note.midi);
                if name.contains('#') {
                    write!(text, "\n[notes.\"{name}\"]\n").unwrap();
                } else {
                    write!(text, "\n[notes.{name}]\n").unwrap();
                }
            }
            write_field(&mut text, fields, note.field, note.value);
        }
        let mut strings: Vec<_> = self
            .strings
            .iter()
            .filter(|n| limits.notes().contains(&n.midi) && n.string < limits.strings_per_note)
            .collect();
        strings.sort_by_key(|note| (note.midi, note.string, note.field));
        let mut last = None;
        for note in strings {
            if last != Some((note.midi, note.string)) {
                last = Some((note.midi, note.string));
                let s1 = note.string + 1;
                let name = note_name(note.midi);
                if name.contains('#') {
                    write!(text, "\n[strings.\"{name}\".\"{s1}\"]\n").unwrap();
                } else {
                    write!(text, "\n[strings.{name}.\"{s1}\"]\n").unwrap();
                }
            }
            write_field(&mut text, string_fields, note.field, note.value);
        }
        if text.len() > Self::MAX_PRESET_BYTES {
            return Err(PresetError::TooLarge(format.name));
        }
        Ok(text)
    }
}
