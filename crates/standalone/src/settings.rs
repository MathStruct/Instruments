use instruments_dsp::room::RoomTail;
use instruments_instrument::{Instrument, InstrumentInfo, presets::factory_key};

use crate::InstrumentChoice;
use serde::Deserialize;
use std::{
    env,
    ffi::OsString,
    fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub instrument: String,
    pub preset: Option<String>,
    /// The editor in a window: `None` (auto) where there is a screen (T-112 D2).
    pub gui: Option<bool>,
    pub web: Web,
    pub model: Option<PathBuf>,
    pub models_dir: Option<PathBuf>,
    pub quality: Option<Quality>,
    pub room: Room,
    pub audio: Audio,
    pub midi: Midi,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            instrument: InstrumentChoice::DEFAULT.info().id.into(),
            preset: None,
            gui: None,
            web: Web::default(),
            model: None,
            models_dir: None,
            quality: None,
            room: Room::default(),
            audio: Audio::default(),
            midi: Midi::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Web {
    /// `None` (auto): on when the program runs [`headless`].
    pub enabled: Option<bool>,
    pub bind: String,
    pub dir: Option<PathBuf>,
    pub pairing_code: Option<String>,
}
impl Default for Web {
    fn default() -> Self {
        Self {
            enabled: None,
            bind: "0.0.0.0:8080".into(),
            dir: None,
            pairing_code: None,
        }
    }
}
impl Web {
    /// Is the remote started, where [`headless`] says whether this session has a screen.
    pub fn starts(&self, headless: bool) -> bool {
        self.enabled.unwrap_or(headless)
    }
}

/// Is this build able to open a window (the cargo feature `window`, T-112 D3).
pub const HAS_WINDOW: bool = cfg!(feature = "window");

impl Settings {
    /// Does the editor open in a window, where [`headless`] says whether there is a screen.
    /// `gui = on` in a build without the `window` feature is an error.
    pub fn window(&self, headless: bool) -> Result<bool, String> {
        match self.gui {
            Some(true) if !HAS_WINDOW => Err(
                "this build has no window; build instruments-standalone with the default \
                 features (cargo feature `window`) or use the web remote"
                    .into(),
            ),
            Some(on) => Ok(on),
            None => Ok(HAS_WINDOW && !headless),
        }
    }
}

/// Does nobody sit at this machine's screen: an SSH session, or on Linux and the BSDs no
/// display server (a service, a bare console). A Windows service or macOS daemon
/// cannot be told from a desktop this way and needs `--web on`. `var` looks an environment variable up.
pub fn headless(var: impl Fn(&str) -> Option<OsString>) -> bool {
    let set = |name: &str| var(name).is_some_and(|v| !v.is_empty());
    let display =
        cfg!(any(windows, target_os = "macos")) || set("WAYLAND_DISPLAY") || set("DISPLAY");
    set("SSH_CONNECTION") || set("SSH_TTY") || !display
}

pub(crate) fn valid_code(raw: &str) -> bool {
    let code = instruments_remote_protocol::normalize_pairing_code(raw);
    !raw.chars().any(char::is_control)
        && (4..=32).contains(&code.len())
        && code.bytes().all(|b| b.is_ascii_graphic())
}
pub fn default_quality() -> Option<Quality> {
    // Pi 3 fits Low at 3 threads / 192 frames with zero xruns (T-055 part B, T-028 step 4).
    cfg!(target_arch = "aarch64").then_some(Quality::Low)
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Ultra,
    High,
    Medium,
    Low,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Room {
    pub enabled: Option<bool>,
    #[serde(deserialize_with = "deserialize_room_tail")]
    pub tail: Option<RoomTail>,
}

impl Room {
    pub fn effective_tail(&self) -> RoomTail {
        self.tail.unwrap_or_else(default_room_tail)
    }

    /// The convolution's tail. With `ssm` selected, the default one stays available to switch to.
    pub fn convolution_tail(&self) -> RoomTail {
        self.tail
            .filter(|&tail| tail != RoomTail::Ssm)
            .unwrap_or_else(default_room_tail)
    }

    /// Sets the convolution's tail. An instrument whose room has no such tail refuses it: an error
    /// only if the user asked for one, since the default follows the platform.
    pub fn set_tail<I: Instrument>(&self, instrument: &I) -> Result<(), String> {
        self.set_tail_or(self.convolution_tail(), instrument)
    }

    fn set_tail_or<I: Instrument>(&self, tail: RoomTail, instrument: &I) -> Result<(), String> {
        match instrument.set_room_tail(tail) {
            Err(_) if self.tail.is_none_or(|tail| tail == RoomTail::Ssm) => Ok(()),
            result => result,
        }
    }
}

fn default_room_tail() -> RoomTail {
    // On the Pi 3 even Cut40 exceeds the engine budget. Use it only on opt-in (T-078 C).
    if cfg!(target_arch = "aarch64") {
        RoomTail::Cut40
    } else {
        RoomTail::Full
    }
}

fn deserialize_room_tail<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RoomTail>, D::Error> {
    let value = String::deserialize(deserializer)?;
    value
        .parse()
        .map(Some)
        .map_err(|error| serde::de::Error::custom(format!("invalid room tail {value}: {error}")))
}

/// The sound system the app plays through (T-112 D1). Which ones exist depends on the
/// platform and the cargo features; the Pi 3 build has only ALSA.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AudioSystem {
    #[serde(rename = "pipewire")]
    PipeWire,
    #[serde(rename = "pulseaudio", alias = "pulse")]
    PulseAudio,
    Jack,
    Alsa,
    /// The platform's own system where it has one: CoreAudio, WASAPI.
    #[serde(rename = "native")]
    Native,
}
impl AudioSystem {
    pub const ALL: [Self; 5] = [
        Self::PipeWire,
        Self::PulseAudio,
        Self::Jack,
        Self::Alsa,
        Self::Native,
    ];
    /// The name in `standalone.toml` and on the command line.
    pub fn key(self) -> &'static str {
        match self {
            Self::PipeWire => "pipewire",
            Self::PulseAudio => "pulseaudio",
            Self::Jack => "jack",
            Self::Alsa => "alsa",
            Self::Native => "native",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::PipeWire => "PipeWire",
            Self::PulseAudio => "PulseAudio",
            Self::Jack => "JACK",
            Self::Alsa => "ALSA",
            Self::Native if cfg!(target_os = "macos") => "CoreAudio",
            Self::Native if cfg!(windows) => "WASAPI",
            Self::Native => "System",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.to_ascii_lowercase();
        if text == "pulse" {
            return Some(Self::PulseAudio);
        }
        Self::ALL.into_iter().find(|s| s.key() == text)
    }
    /// Is it in this build: Linux has ALSA and, with their features, the sound servers; other
    /// platforms have their own system (and JACK with its feature).
    pub fn compiled(self) -> bool {
        let linux = cfg!(any(
            target_os = "linux",
            target_os = "dragonfly",
            target_os = "freebsd",
            target_os = "netbsd"
        ));
        match self {
            Self::PipeWire => linux && cfg!(feature = "pipewire"),
            Self::PulseAudio => linux && cfg!(feature = "pulseaudio"),
            Self::Jack => cfg!(feature = "jack") && (linux || cfg!(target_os = "macos")),
            Self::Alsa => linux,
            Self::Native => !linux,
        }
    }
}

/// The systems to try, in order: the chosen one only, or with `None` (auto) every system this
/// build has whose server answers (`running`), PipeWire first, then PulseAudio, then ALSA. JACK
/// only when chosen: a JACK server is started on purpose. ALSA (or the native system) is always
/// last, since it needs no server.
pub fn audio_systems(
    wanted: Option<AudioSystem>,
    running: impl Fn(AudioSystem) -> bool,
) -> Result<Vec<AudioSystem>, String> {
    use AudioSystem::*;
    match wanted {
        Some(system) if system.compiled() => Ok(vec![system]),
        Some(system) => Err(format!(
            "audio system {} is not in this build (available: {})",
            system.key(),
            AudioSystem::ALL
                .into_iter()
                .filter(|s| s.compiled())
                .map(AudioSystem::key)
                .collect::<Vec<_>>()
                .join(", ")
        )),
        None => Ok([PipeWire, PulseAudio, Alsa, Native]
            .into_iter()
            .filter(|&s| s.compiled() && (matches!(s, Alsa | Native) || running(s)))
            .collect()),
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Audio {
    /// `None` (auto): see [`audio_systems`].
    pub system: Option<AudioSystem>,
    pub device: Option<String>,
    pub rate: Option<u32>,
    pub buffer: u32,
    pub threads: usize,
    pub rt_priority: i32,
}
fn default_buffer() -> u32 {
    // 192 frames (4 ms at 48 kHz) aligns with 1 ms USB URBs (48 frames) and MAX_BLOCK (64).
    if cfg!(target_arch = "aarch64") {
        192
    } else {
        128
    }
}

fn default_threads() -> usize {
    threads_for(std::thread::available_parallelism().map_or(1, |n| n.get()))
}
/// The default worker count on a machine with `cpus` logical CPUs.
pub fn threads_for(cpus: usize) -> usize {
    // Leave one of the Pi 3's four Cortex-A53 cores free for USB/OS (T-055 part B).
    if cfg!(target_arch = "aarch64") {
        3
    // One core cannot hold a physical piano with many keys; on four, three threads had a
    // worse tail than two (T-142).
    } else if cpus >= 4 {
        2
    } else {
        1
    }
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            system: None,
            device: None,
            rate: None,
            buffer: default_buffer(),
            threads: default_threads(),
            rt_priority: 70,
        }
    }
}
#[derive(Clone, Default, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Midi {
    pub input: Option<String>,
    pub transpose: i8,
    pub ble: Option<bool>,
    pub ble_name: Option<String>,
}

impl Midi {
    /// BLE MIDI peripheral on by default on the Pi (its only wireless MIDI
    /// route); elsewhere opt-in.
    pub fn ble_enabled(&self) -> bool {
        self.ble.unwrap_or(cfg!(target_arch = "aarch64"))
    }
    /// The advertised BLE name, fitted to a 29-byte scan response payload.
    pub fn effective_ble_name(&self) -> &str {
        self.ble_name.as_deref().unwrap_or("Instruments")
    }
}

impl Settings {
    pub(crate) fn validate(&self) -> Result<(), String> {
        web_bind(&self.web.bind)?;
        if self
            .web
            .pairing_code
            .as_deref()
            .is_some_and(|s| !valid_code(s))
        {
            return Err("invalid pairing code (expected 4–32 printable ASCII characters)".into());
        }
        use instruments_params::MAX_TRANSPOSE;
        let a = &self.audio;
        for (ok, key, range) in [
            (
                (-MAX_TRANSPOSE..=MAX_TRANSPOSE).contains(&self.midi.transpose),
                "midi.transpose",
                "-48..=48",
            ),
            (
                a.rate.is_none_or(|v| (8000..=192000).contains(&v)),
                "audio.rate",
                "8000..=192000",
            ),
            ((16..=8192).contains(&a.buffer), "audio.buffer", "16..=8192"),
            (
                (1..=instruments_dsp::parallel::MAX_THREADS).contains(&a.threads),
                "audio.threads",
                "1..=8",
            ),
            (
                (0..=99).contains(&a.rt_priority),
                "audio.rt_priority",
                "0..=99",
            ),
        ] {
            if !ok {
                return Err(format!("{key} must be in {range}"));
            }
        }
        if let Some(name) = &self.midi.ble_name {
            let ok = !name.is_empty() && name.len() <= 29 && !name.chars().any(char::is_control);
            if !ok {
                return Err("midi.ble_name must be 1..=29 bytes without control characters".into());
            }
        }
        Ok(())
    }
}
fn web_bind(bind: &str) -> Result<SocketAddr, String> {
    bind.parse()
        .map_err(|_| format!("invalid web bind: {bind}"))
}
pub fn default_path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("instruments/standalone.toml"))
}

fn resolve(base: &Path, path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("empty path".into());
    }
    if let Ok(rest) = path.strip_prefix("~") {
        return env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(rest))
            .ok_or_else(|| "HOME is unset".into());
    }
    Ok(base.join(path))
}
fn preset(info: &InstrumentInfo, base: &Path, p: String) -> Result<String, String> {
    if factory_key(info, &p).is_some() {
        return Ok(p);
    }
    resolve(base, p.as_ref())?
        .into_os_string()
        .into_string()
        .map_err(|_| "preset path is not UTF-8".into())
}
#[derive(Default, Debug, PartialEq)]
pub enum Action {
    #[default]
    Play,
    List,
    Help,
    Version,
}
#[derive(Default, Debug)]
pub struct Cli {
    pub action: Action,
    pub config: Option<PathBuf>,
    pub stats: Option<Duration>,
    overrides: Vec<(String, String)>,
}
impl Cli {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut cli = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (opt, inline) = arg
                .split_once('=')
                .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
            match opt {
                "--help" | "--version" | "--list" if inline.is_none() => {
                    cli.action = match opt {
                        "--help" => Action::Help,
                        "--list" => Action::List,
                        _ => Action::Version,
                    };
                }
                "--instrument" | "--config" | "--stats" | "--device" | "--rate" | "--buffer"
                | "--threads" | "--rt-priority" | "--web" | "--web-dir" | "--web-bind"
                | "--port" | "--pairing-code" | "--models-dir" | "--model" | "--preset"
                | "--quality" | "--midi" | "--room" | "--ble-midi" | "--ble-name"
                | "--audio-system" | "--gui" => {
                    let value = inline
                        .map(str::to_owned)
                        .or_else(|| args.next().filter(|v| !v.starts_with("--")))
                        .filter(|v| !v.is_empty())
                        .ok_or_else(|| format!("{opt} needs a value"))?;
                    match opt {
                        "--config" => cli.config = Some(value.into()),
                        "--stats" => {
                            cli.stats = Some(
                                value
                                    .parse::<f64>()
                                    .ok()
                                    .and_then(|v| Duration::try_from_secs_f64(v).ok())
                                    .filter(|v| !v.is_zero())
                                    .ok_or("--stats needs a positive interval")?,
                            )
                        }
                        _ => cli.overrides.push((opt.to_owned(), value)),
                    }
                }
                _ => return Err(format!("unknown option {arg}")),
            }
        }
        // Check arguments even for an action that doesn't read settings.
        cli.apply(&mut Settings::default(), Path::new("."))?;
        Ok(cli)
    }

    /// The *Setup* page's choices given on the command line (T-112 D4): they win over the
    /// saved value at every start.
    pub fn overridden(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (opt, _) in &self.overrides {
            let name = match opt.as_str() {
                "--audio-system" => "audio system",
                "--device" => "output device",
                "--rate" => "sample rate",
                "--buffer" => "buffer",
                "--rt-priority" => "real-time priority",
                "--midi" => "MIDI input",
                "--ble-midi" => "Bluetooth MIDI",
                "--ble-name" => "Bluetooth name",
                "--gui" => "window",
                "--web" | "--port" | "--web-bind" | "--web-dir" | "--pairing-code" => "web remote",
                _ => continue,
            };
            if !names.iter().any(|n| n == name) {
                names.push(name.into());
            }
        }
        names
    }

    fn instrument(&self, s: &mut Settings) -> Result<InstrumentInfo, String> {
        if let Some((_, id)) = self
            .overrides
            .iter()
            .rev()
            .find(|(opt, _)| opt == "--instrument")
        {
            s.instrument.clone_from(id);
        }
        Ok(InstrumentChoice::from_id(&s.instrument)?.info())
    }

    fn apply(&self, s: &mut Settings, cwd: &Path) -> Result<(), String> {
        let info = self.instrument(s)?;
        let mut port = None;
        for (opt, v) in &self.overrides {
            let number = || format!("invalid {opt}: {v}");
            match opt.as_str() {
                "--device" => s.audio.device = Some(v.clone()),
                "--audio-system" => {
                    s.audio.system = match v.as_str() {
                        "auto" => None,
                        _ => Some(
                            AudioSystem::parse(v)
                                .ok_or_else(|| format!("invalid --audio-system: {v}"))?,
                        ),
                    }
                }
                "--midi" => s.midi.input = Some(v.clone()),
                "--ble-midi" => {
                    s.midi.ble = Some(match v.as_str() {
                        "on" | "true" => true,
                        "off" | "false" => false,
                        _ => return Err(format!("invalid --ble-midi: {v}")),
                    })
                }
                "--ble-name" => s.midi.ble_name = Some(v.clone()),
                "--instrument" => {}
                "--gui" => {
                    s.gui = match v.as_str() {
                        "true" | "on" => Some(true),
                        "false" | "off" => Some(false),
                        "auto" => None,
                        _ => return Err(format!("invalid --gui: {v}")),
                    }
                }
                "--preset" => s.preset = Some(preset(&info, cwd, v.clone())?),
                "--web" => {
                    s.web.enabled = match v.as_str() {
                        "true" | "on" => Some(true),
                        "false" | "off" => Some(false),
                        "auto" => None,
                        _ => return Err(number()),
                    }
                }
                "--port" => port = Some(v.parse::<u16>().map_err(|_| number())?),
                "--web-bind" => s.web.bind = v.clone(),
                "--web-dir" => s.web.dir = Some(resolve(cwd, v.as_ref())?),
                "--pairing-code" => s.web.pairing_code = Some(v.clone()),
                "--models-dir" => s.models_dir = Some(resolve(cwd, v.as_ref())?),
                "--model" => s.model = Some(resolve(cwd, v.as_ref())?),
                "--quality" => {
                    s.quality = Some(match v.as_str() {
                        "ultra" => Quality::Ultra,
                        "high" => Quality::High,
                        "medium" => Quality::Medium,
                        "low" => Quality::Low,
                        _ => return Err(format!("invalid quality: {v}")),
                    })
                }
                "--room" => {
                    // `on` and `off` set only the switch; a tail also switches the room on.
                    if let name @ ("off" | "on") = v.as_str() {
                        s.room.enabled = Some(name == "on");
                    } else {
                        s.room.tail = Some(v.parse().map_err(|_| format!("invalid --room: {v}"))?);
                        s.room.enabled = Some(true);
                    }
                }
                "--rate" => s.audio.rate = Some(v.parse().map_err(|_| number())?),
                "--buffer" => s.audio.buffer = v.parse().map_err(|_| number())?,
                "--threads" => s.audio.threads = v.parse().map_err(|_| number())?,
                "--rt-priority" => s.audio.rt_priority = v.parse().map_err(|_| number())?,
                _ => unreachable!(),
            }
        }
        // `--port` changes the port of the address from `--web-bind` or the file, in any order.
        if let Some(port) = port {
            let mut bind = web_bind(&s.web.bind)?;
            bind.set_port(port);
            s.web.bind = bind.to_string();
        }
        // Whoever sets the remote up on the command line wants it, unless it is switched explicitly.
        let given = |names: &[&str]| {
            self.overrides
                .iter()
                .any(|(o, _)| names.contains(&o.as_str()))
        };
        if s.web.enabled.is_none()
            && given(&["--port", "--web-bind", "--web-dir", "--pairing-code"])
        {
            s.web.enabled = Some(true);
        }
        s.validate()
    }

    pub fn load(&self, default: Option<&Path>, cwd: &Path) -> Result<Settings, String> {
        let mut s = Settings::default();
        if let Some(path) = self.config.as_deref().or(default) {
            let path = cwd.join(path);
            match fs::read_to_string(&path) {
                Ok(text) => {
                    s = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                    let base = path.parent().unwrap_or(cwd);
                    let info = self.instrument(&mut s)?;
                    s.preset = s
                        .preset
                        .take()
                        .map(|p| preset(&info, base, p))
                        .transpose()?;
                    s.web.dir = s.web.dir.take().map(|p| resolve(base, &p)).transpose()?;
                    s.models_dir = s.models_dir.take().map(|p| resolve(base, &p)).transpose()?;
                    s.model = s.model.take().map(|p| resolve(base, &p)).transpose()?;
                }
                Err(e) if self.config.is_none() && e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", path.display())),
            }
        }
        self.apply(&mut s, cwd)?;
        Ok(s)
    }
}

#[cfg(test)]
mod room_tests {
    use super::*;
    use instruments_piano::Piano;
    use instruments_pipe_organ::PipeOrgan;

    /// The Raspberry Pi's default is a shorter tail, which the organ's room does not have.
    #[test]
    fn a_default_tail_the_instrument_lacks_does_not_stop_the_app() {
        let organ = PipeOrgan::new().unwrap();
        let ask = |tail| Room {
            enabled: None,
            tail,
        };
        for tail in [None, Some(RoomTail::Ssm)] {
            assert_eq!(ask(tail).set_tail_or(RoomTail::Cut40, &organ), Ok(()));
        }
        assert!(ask(Some(RoomTail::Cut40)).set_tail(&organ).is_err());
        assert_eq!(
            ask(None).set_tail_or(RoomTail::Cut40, &Piano::new().unwrap()),
            Ok(())
        );
    }
}
