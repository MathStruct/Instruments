//! The *Setup* page's server side (T-112 C): requests from the remote to the thread that owns
//! the audio stream and the MIDI connections, and saving the choices (D4).

use crate::settings::{AudioSystem, Settings};
use instruments_remote_protocol::setup::{SetupChoice, SetupWire};
use std::{io, path::Path, sync::mpsc};
use tokio::sync::oneshot;

/// A request to the audio thread. It answers with the page's state after the change.
#[allow(
    clippy::large_enum_variant,
    reason = "a few requests per Apply, off the audio thread"
)]
pub enum Request {
    Get(oneshot::Sender<SetupWire>),
    Set(SetupChoice, SetupChoice, oneshot::Sender<SetupWire>),
}

/// The remote's end of the channel to the audio thread.
#[derive(Clone)]
pub struct SetupHandle(mpsc::Sender<Request>);

impl SetupHandle {
    pub fn new() -> (Self, mpsc::Receiver<Request>) {
        let (tx, rx) = mpsc::channel();
        (Self(tx), rx)
    }
    /// The page's state; `None` when the audio thread has ended.
    pub async fn get(&self) -> Option<SetupWire> {
        let (tx, rx) = oneshot::channel();
        self.0.send(Request::Get(tx)).ok()?;
        rx.await.ok()
    }
    /// Applies `choice`; the answer carries `error` when it failed and the old setup plays on.
    pub async fn set(&self, base: SetupChoice, choice: SetupChoice) -> Option<SetupWire> {
        let (tx, rx) = oneshot::channel();
        self.0.send(Request::Set(base, choice, tx)).ok()?;
        rx.await.ok()
    }
}

/// What `settings` choose, as the page shows it.
pub fn choice(settings: &Settings) -> SetupChoice {
    SetupChoice {
        system: settings.audio.system.map(|s| s.key().to_owned()),
        device: settings.audio.device.clone(),
        rate: settings.audio.rate,
        buffer: settings.audio.buffer,
        rt_priority: settings.audio.rt_priority,
        midi_input: settings.midi.input.clone(),
        ble: settings.midi.ble_enabled(),
        ble_name: settings.midi.effective_ble_name().to_owned(),
        gui: settings.gui,
        web: settings.web.enabled,
    }
}

/// Writes `choice` into `settings`, checked like the settings file. `settings` is unchanged
/// when it fails.
pub fn apply(settings: &mut Settings, choice: &SetupChoice) -> Result<(), String> {
    let system = choice
        .system
        .as_deref()
        .map(|key| AudioSystem::parse(key).ok_or_else(|| format!("unknown audio system {key}")))
        .transpose()?;
    let empty = |v: &Option<String>| v.clone().filter(|v| !v.trim().is_empty());
    let mut next = settings.clone();
    next.gui = choice.gui;
    next.web.enabled = choice.web;
    next.audio.system = system;
    next.audio.device = empty(&choice.device);
    next.audio.rate = choice.rate;
    next.audio.buffer = choice.buffer;
    next.audio.rt_priority = choice.rt_priority;
    next.midi.input = empty(&choice.midi_input);
    next.midi.ble = Some(choice.ble);
    next.midi.ble_name = Some(choice.ble_name.clone());
    next.validate()?;
    *settings = next;
    Ok(())
}

/// What to save after a change from `before` to `after`: the fields the person changed, and
/// for the others what the file has. A value from the command line is only for its run, so it
/// is not saved unless it was changed on the page (D4). `system` and `device` stay paired so
/// saving a device chosen under `--audio-system` cannot pair it with the file's old system.
pub fn to_save(file: &SetupChoice, before: &SetupChoice, after: &SetupChoice) -> SetupChoice {
    let (system, device) = if after.system != before.system || after.device != before.device {
        (after.system.clone(), after.device.clone())
    } else {
        (file.system.clone(), file.device.clone())
    };
    merge_independent(file, before, after, system, device)
}

/// Applies the fields edited relative to the draft's base to the current choice.
/// `system` and `device` stay coupled: switching `system` replaces both together, and a stale
/// `device` edit made against a different audio system is refused so the client refreshes first.
pub fn merge(
    live: &SetupChoice,
    before: &SetupChoice,
    after: &SetupChoice,
) -> Result<SetupChoice, String> {
    let (system, device) = if after.system != before.system {
        (after.system.clone(), after.device.clone())
    } else if after.device != before.device {
        if live.system != before.system {
            return Err(
                "Audio system changed since this page loaded; review the updated setup and apply again"
                    .into(),
            );
        }
        (live.system.clone(), after.device.clone())
    } else {
        (live.system.clone(), live.device.clone())
    };
    Ok(merge_independent(live, before, after, system, device))
}

fn merge_independent(
    target: &SetupChoice,
    before: &SetupChoice,
    after: &SetupChoice,
    system: Option<String>,
    device: Option<String>,
) -> SetupChoice {
    fn pick<T: Clone + PartialEq>(target: &T, before: &T, after: &T) -> T {
        if after == before { target } else { after }.clone()
    }
    SetupChoice {
        system,
        device,
        rate: pick(&target.rate, &before.rate, &after.rate),
        buffer: pick(&target.buffer, &before.buffer, &after.buffer),
        rt_priority: pick(&target.rt_priority, &before.rt_priority, &after.rt_priority),
        midi_input: pick(&target.midi_input, &before.midi_input, &after.midi_input),
        ble: pick(&target.ble, &before.ble, &after.ble),
        ble_name: pick(&target.ble_name, &before.ble_name, &after.ble_name),
        gui: pick(&target.gui, &before.gui, &after.gui),
        web: pick(&target.web, &before.web, &after.web),
    }
}

/// The choices the settings file at `path` holds, without the command line's.
pub fn saved(path: &Path) -> Result<SetupChoice, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    crate::settings::Cli::parse([])
        .and_then(|cli| cli.load(Some(path), dir))
        .map(|settings| choice(&settings))
}

/// Saves `choice` in the settings file at `path`: only the *Setup* page's keys change, the
/// file's other keys and its comments stay (D4). A missing file is created.
pub fn save(path: &Path, choice: &SetupChoice) -> io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(io::Error::other)?;
    fn set<V: Into<toml_edit::Value>>(
        table: &mut dyn toml_edit::TableLike,
        key: &str,
        value: Option<V>,
    ) {
        match value {
            Some(v) => {
                let mut value = v.into();
                if let Some(existing) = table.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
                    *value.decor_mut() = existing.decor().clone();
                    *existing = value;
                } else {
                    table.insert(key, toml_edit::Item::Value(value));
                }
            }
            None => {
                table.remove(key);
            }
        }
    }
    fn table<'a>(
        doc: &'a mut toml_edit::DocumentMut,
        name: &str,
    ) -> io::Result<&'a mut dyn toml_edit::TableLike> {
        doc.entry(name)
            .or_insert_with(toml_edit::table)
            .as_table_like_mut()
            .ok_or_else(|| io::Error::other(format!("[{name}] is not a table")))
    }
    set(doc.as_table_mut(), "gui", choice.gui);
    let web = table(&mut doc, "web")?;
    set(web, "enabled", choice.web);
    let audio = table(&mut doc, "audio")?;
    set(audio, "system", choice.system.clone());
    set(audio, "device", choice.device.clone());
    set(audio, "rate", choice.rate.map(i64::from));
    set(audio, "buffer", Some(i64::from(choice.buffer)));
    set(audio, "rt_priority", Some(i64::from(choice.rt_priority)));
    let midi = table(&mut doc, "midi")?;
    set(midi, "input", choice.midi_input.clone());
    set(midi, "ble", Some(choice.ble));
    set(midi, "ble_name", Some(choice.ble_name.clone()));
    // An empty table that was not in the file is left out.
    for name in ["web", "audio", "midi"] {
        if doc
            .get(name)
            .and_then(|t| t.as_table())
            .is_some_and(|t| t.is_empty())
        {
            doc.remove(name);
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Written beside and renamed over: a crash never leaves half a file.
    let partial = path.with_extension("toml.partial");
    std::fs::write(&partial, doc.to_string())?;
    std::fs::rename(partial, path)
}
