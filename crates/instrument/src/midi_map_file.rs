//! User MIDI mappings shared by the plugin and standalone player.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

use instruments_params::ParamTable;
use instruments_params::midi_map::{Mapping, MidiMap, Source, SwitchMode};
use toml::{Table, Value};

use crate::presets::{self, PresetFileError};

const FORMAT: &str = "instruments-midi-map";
const VERSION: i64 = 1;

pub fn path(instrument: &str) -> Option<PathBuf> {
    Some(
        presets::data_directory()?
            .join("Instruments")
            .join(instrument)
            .join("MIDI map.toml"),
    )
}

pub fn load(path: &Path, params: ParamTable) -> MidiMap {
    read(path, params).unwrap_or_else(|error| {
        eprintln!("{}: {error}", path.display());
        MidiMap::new()
    })
}

fn read(path: &Path, params: ParamTable) -> Result<MidiMap, PresetFileError> {
    match fs::read_to_string(path) {
        Ok(text) => decode(&text, params).map_err(PresetFileError::Validation),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(MidiMap::new()),
        Err(error) => Err(error.into()),
    }
}

pub fn save(path: &Path, map: &MidiMap, params: ParamTable) -> Result<(), PresetFileError> {
    presets::write_atomic(path, encode(map, params).as_bytes(), "midi-map")
}

/// Apply one instance's edits to the latest file on the main thread.
pub fn merge_edits(
    path: &Path,
    edits: &BTreeMap<u32, Option<Mapping>>,
    params: ParamTable,
) -> Result<MidiMap, PresetFileError> {
    if path.file_name().is_none() {
        return Err(PresetFileError::MissingTargetName);
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    // Lock a separate file so atomic replacement of the map keeps writers serialized.
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_added_extension("lock"))?;
    lock.lock()?;
    let mut map = read(path, params)?;
    for (&id, &mapping) in edits {
        if let Some(mapping) = mapping {
            map.insert(id, mapping);
        } else {
            map.remove(&id);
        }
    }
    save(path, &map, params)?;
    Ok(map)
}

pub fn encode(map: &MidiMap, params: ParamTable) -> String {
    let mut text = format!("format = \"{FORMAT}\"\nformat_version = {VERSION}\n");
    for (&id, &mapping) in map {
        let Some(index) = params.index(id).filter(|_| mapping.is_valid()) else {
            continue;
        };
        let name = params.entries()[index].name;
        writeln!(text, "\n[map.\"{id}\"] # {name}").unwrap();
        match mapping.source {
            Source::Cc(number) => writeln!(text, "source = \"cc\"\nnumber = {number}"),
            Source::PitchBend => writeln!(text, "source = \"pitch-bend\""),
            Source::ChannelPressure => writeln!(text, "source = \"channel-pressure\""),
        }
        .unwrap();
        if let Some(channel) = mapping.channel {
            writeln!(text, "channel = {}", channel + 1).unwrap();
        }
        let (lo, hi) = mapping.range;
        let mode = match mapping.mode {
            SwitchMode::Momentary => "momentary",
            SwitchMode::Toggle => "toggle",
        };
        writeln!(
            text,
            "invert = {}\nrange = [{lo:?}, {hi:?}]\nmode = \"{mode}\"\npick_up = {}",
            mapping.invert, mapping.pick_up
        )
        .unwrap();
    }
    text
}

pub fn decode(text: &str, params: ParamTable) -> Result<MidiMap, String> {
    let root = text.parse::<Table>().map_err(|error| error.to_string())?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT)
        || root.get("format_version").and_then(Value::as_integer) != Some(VERSION)
    {
        return Err("unrecognized MIDI map format or version".into());
    }
    let mut result = MidiMap::new();
    if let Some(map) = root.get("map") {
        for (key, entry) in map.as_table().ok_or("MIDI map must be a table")? {
            let Some(id) = key
                .parse::<u32>()
                .ok()
                .filter(|&id| params.index(id).is_some())
            else {
                eprintln!("MIDI map: unknown parameter id {key:?}");
                continue;
            };
            match entry.as_table().and_then(decode_entry) {
                Some(mapping) => {
                    result.insert(id, mapping);
                }
                None => eprintln!("MIDI map: malformed mapping for parameter {id}"),
            }
        }
    }
    Ok(result)
}

fn decode_entry(entry: &Table) -> Option<Mapping> {
    let source = match entry.get("source")?.as_str()? {
        "cc" => Source::Cc(u8::try_from(entry.get("number")?.as_integer()?).ok()?),
        "pitch-bend" => Source::PitchBend,
        "channel-pressure" => Source::ChannelPressure,
        _ => return None,
    };
    let mut mapping = Mapping {
        channel: None,
        ..Mapping::new(source, 0)
    };
    if let Some(channel) = entry.get("channel") {
        mapping.channel = Some(u8::try_from(channel.as_integer()?).ok()?.checked_sub(1)?);
    }
    if let Some(invert) = entry.get("invert") {
        mapping.invert = invert.as_bool()?;
    }
    if let Some(range) = entry.get("range") {
        let [lo, hi] = range.as_array()?.as_slice() else {
            return None;
        };
        let number = |value: &Value| {
            value
                .as_float()
                .or_else(|| value.as_integer().map(|n| n as f64))
        };
        mapping.range = (number(lo)? as f32, number(hi)? as f32);
    }
    if let Some(mode) = entry.get("mode") {
        mapping.mode = match mode.as_str()? {
            "momentary" => SwitchMode::Momentary,
            "toggle" => SwitchMode::Toggle,
            _ => return None,
        };
    }
    if let Some(pick_up) = entry.get("pick_up") {
        mapping.pick_up = pick_up.as_bool()?;
    }
    mapping.is_valid().then_some(mapping)
}
