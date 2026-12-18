//! The standalone's *Setup* page (T-112 C, D5): audio system, device, rate, buffer, MIDI
//! inputs, BLE MIDI and the real-time priority. Paired clients only.

use serde::{Deserialize, Serialize};

/// The sample rates the page offers besides the device's default.
pub const RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
/// The buffer sizes the page offers, in frames.
pub const BUFFERS: [u32; 7] = [64, 128, 192, 256, 384, 512, 1024];

/// What the person chooses on the page. `None` means *automatic* or *default*.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SetupChoice {
    /// An audio system's key (`pipewire`, `pulseaudio`, `jack`, `alsa`, `native`).
    pub system: Option<String>,
    /// Text that the output device's name or id contains.
    pub device: Option<String>,
    pub rate: Option<u32>,
    pub buffer: u32,
    pub rt_priority: i32,
    /// `None`: every MIDI input; else the inputs whose name contains this text.
    pub midi_input: Option<String>,
    pub ble: bool,
    pub ble_name: String,
    /// At the next start: the window and the web remote (`None` = auto).
    pub gui: Option<bool>,
    pub web: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioSystemWire {
    pub key: String,
    pub label: String,
    /// Its server answers (always for ALSA and the platform's own system).
    pub running: bool,
    /// The output devices: (text to choose it by, name to show).
    pub devices: Vec<(String, String)>,
}

/// The page's state: what can be chosen, what is chosen, and what plays now.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SetupWire {
    pub systems: Vec<AudioSystemWire>,
    pub midi_ports: Vec<String>,
    pub choice: SetupChoice,
    /// What plays now: system label, device name, rate, buffer frames (`None`: the device's).
    pub playing: Option<(String, String, u32, Option<u32>)>,
    /// The MIDI inputs connected now.
    pub midi_connected: Vec<String>,
    /// BLE MIDI exists in this build (Linux/BlueZ).
    pub ble_available: bool,
    /// Choices given on the command line: they win again at the next start.
    pub overridden: Vec<String>,
    /// Where the choices are saved, if anywhere.
    pub saved: bool,
    /// Why the last change failed; the previous setup keeps playing.
    pub error: Option<String>,
}
