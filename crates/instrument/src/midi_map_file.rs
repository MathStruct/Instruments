//! User MIDI mappings shared by the plugin and standalone player.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use instruments_params::ParamTable;
use instruments_params::midi_map::{
    InvertedPedals, Mapping, MidiMap, Pedal, PedalPolarity, Source, SwitchMode,
};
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

/// The pedals the user inverted (T-143). They live in the map file but are no parameters.
pub fn load_pedals(path: &Path) -> InvertedPedals {
    read_pedals(path).unwrap_or_else(|error| {
        eprintln!("{}: {error}", path.display());
        InvertedPedals::default()
    })
}

/// The pedals for a writer. What it cannot read it would drop, so that is an error here.
fn read_pedals_strictly(path: &Path) -> Result<InvertedPedals, PresetFileError> {
    match fs::read_to_string(path) {
        Ok(text) => match parse_pedals(&text) {
            Ok((inverted, None)) => Ok(inverted),
            Ok((_, Some(problem))) | Err(problem) => Err(PresetFileError::Validation(problem)),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(InvertedPedals::default()),
        Err(error) => Err(error.into()),
    }
}

fn read_pedals(path: &Path) -> Result<InvertedPedals, PresetFileError> {
    match fs::read_to_string(path) {
        Ok(text) => decode_pedals(&text).map_err(PresetFileError::Validation),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(InvertedPedals::default()),
        Err(error) => Err(error.into()),
    }
}

pub fn save(
    path: &Path,
    map: &MidiMap,
    inverted: InvertedPedals,
    params: ParamTable,
) -> Result<(), PresetFileError> {
    write(path, map, &Table::new(), inverted, params)
}

fn write(
    path: &Path,
    map: &MidiMap,
    unknown: &Table,
    inverted: InvertedPedals,
    params: ParamTable,
) -> Result<(), PresetFileError> {
    let mut map = map.clone();
    map.retain(|id, _| !unknown.keys().any(|key| key.parse() == Ok(*id)));
    let mut text = encode(&map, params);
    if !unknown.is_empty() {
        let kept = Table::from_iter([("map".to_owned(), Value::Table(unknown.clone()))]);
        text += &format!("\n{kept}");
    }
    text += &encode_pedals(inverted);
    presets::write_atomic(path, text.as_bytes(), "midi-map")
}

/// The mappings this build does not understand, or not wholly (another version's parameter or
/// field, a mistake), which a writer keeps as they are until the player edits them.
fn read_unknown(path: &Path, params: ParamTable) -> Result<Table, PresetFileError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Table::new()),
        Err(error) => return Err(error.into()),
    };
    let mut root = parse(&text).map_err(PresetFileError::Validation)?;
    let Some(Value::Table(mut map)) = root.remove("map") else {
        return Ok(Table::new());
    };
    map.retain(|key, entry| {
        !key.parse().is_ok_and(|id| params.index(id).is_some())
            || entry.as_table().is_none_or(|entry| {
                decode_entry(entry).is_none() || entry.keys().any(|key| !FIELDS.contains(&&**key))
            })
    });
    Ok(map)
}

/// Hold the lock that serializes the writers of the map file until the result is dropped.
fn lock(path: &Path) -> Result<fs::File, PresetFileError> {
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
    Ok(lock)
}

/// Apply one instance's edits to the latest file on the main thread.
pub fn merge_edits(
    path: &Path,
    edits: &BTreeMap<u32, Option<Mapping>>,
    params: ParamTable,
) -> Result<MidiMap, PresetFileError> {
    let _lock = lock(path)?;
    let mut map = read(path, params)?;
    let mut unknown = read_unknown(path, params)?;
    unknown.retain(|key, _| !key.parse().is_ok_and(|id| edits.contains_key(&id)));
    for (&id, &mapping) in edits {
        if let Some(mapping) = mapping {
            map.insert(id, mapping);
        } else {
            map.remove(&id);
        }
    }
    write(path, &map, &unknown, read_pedals_strictly(path)?, params)?;
    Ok(map)
}

/// Apply changed pedal polarities to the latest file, off the audio thread.
pub fn merge_pedals(
    path: &Path,
    edits: [Option<bool>; 3],
    params: ParamTable,
) -> Result<InvertedPedals, PresetFileError> {
    let _lock = lock(path)?;
    let map = read(path, params)?;
    let mut inverted = read_pedals_strictly(path)?;
    for (value, edit) in inverted.iter_mut().zip(edits) {
        *value = edit.unwrap_or(*value);
    }
    write(path, &map, &read_unknown(path, params)?, inverted, params)?;
    Ok(inverted)
}

/// The user's pedal polarities, for a player that may write the file when they change.
#[derive(Default)]
pub struct UserPedals {
    pub polarity: PedalPolarity,
    file: Option<(PathBuf, ParamTable)>,
    /// Changes not saved yet. Held from the change to its saving, so that what is heard and
    /// what is saved change in the same order. Never taken on the audio thread.
    unsaved: Mutex<[Option<bool>; 3]>,
}

impl UserPedals {
    pub fn open(path: PathBuf, params: ParamTable) -> Self {
        Self {
            polarity: PedalPolarity::new(load_pedals(&path)),
            file: Some((path, params)),
            unsaved: Mutex::default(),
        }
    }

    /// Takes effect at once, then saves, and takes over what other instances have saved. A
    /// change that cannot be saved is tried again with the next one. Not for the audio thread.
    pub fn set(&self, pedal: Pedal, inverted: bool) -> Result<(), PresetFileError> {
        let mut unsaved = self.unsaved.lock().unwrap_or_else(|e| e.into_inner());
        self.polarity.set(pedal, inverted);
        if let Some((path, params)) = &self.file {
            unsaved[pedal as usize] = Some(inverted);
            self.polarity.store(merge_pedals(path, *unsaved, *params)?);
            *unsaved = [None; 3];
        }
        Ok(())
    }
}

fn pedal_key(pedal: Pedal) -> &'static str {
    match pedal {
        Pedal::Sustain => "sustain",
        Pedal::Sostenuto => "sostenuto",
        Pedal::Soft => "soft",
    }
}

fn encode_pedals(inverted: InvertedPedals) -> String {
    let keys: Vec<_> = Pedal::ALL
        .into_iter()
        .filter(|&pedal| inverted[pedal as usize])
        .map(pedal_key)
        .collect();
    if keys.is_empty() {
        String::new()
    } else {
        format!("\n[pedals]\ninvert = {keys:?}\n")
    }
}

/// The inverted pedals of a map file, without those it does not know.
pub fn decode_pedals(text: &str) -> Result<InvertedPedals, String> {
    let (inverted, problem) = parse_pedals(text)?;
    if let Some(problem) = problem {
        eprintln!("MIDI map: {problem}");
    }
    Ok(inverted)
}

/// The inverted pedals, and what in their section is not understood.
fn parse_pedals(text: &str) -> Result<(InvertedPedals, Option<String>), String> {
    let root = parse(text)?;
    let mut inverted = InvertedPedals::default();
    let Some(pedals) = root.get("pedals") else {
        return Ok((inverted, None));
    };
    let Some(keys) = pedals.get("invert").and_then(Value::as_array) else {
        return Ok((inverted, Some("malformed pedals".into())));
    };
    let mut problem = pedals
        .as_table()
        .and_then(|table| table.keys().find(|key| *key != "invert"))
        .map(|key| format!("unknown pedal setting {key:?}"));
    for key in keys {
        match Pedal::ALL
            .into_iter()
            .find(|&pedal| key.as_str() == Some(pedal_key(pedal)))
        {
            Some(pedal) => inverted[pedal as usize] = true,
            None => problem = Some(format!("unknown pedal {key}")),
        }
    }
    Ok((inverted, problem))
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

fn parse(text: &str) -> Result<Table, String> {
    let root = text.parse::<Table>().map_err(|error| error.to_string())?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT)
        || root.get("format_version").and_then(Value::as_integer) != Some(VERSION)
    {
        return Err("unrecognized MIDI map format or version".into());
    }
    Ok(root)
}

pub fn decode(text: &str, params: ParamTable) -> Result<MidiMap, String> {
    let root = parse(text)?;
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

/// All that [`decode_entry`] reads.
const FIELDS: [&str; 7] = [
    "source", "number", "channel", "invert", "range", "mode", "pick_up",
];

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
