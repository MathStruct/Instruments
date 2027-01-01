use instruments_standalone::settings::{
    Action, AudioSystem, Cli, Quality, audio_systems, default_quality, headless,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

struct Config(PathBuf);
impl Config {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("instruments-t026-{}-{name}", std::process::id()));
        fs::create_dir_all(dir.join("config")).unwrap();
        Self(dir)
    }
    fn write(&self, text: &str) {
        fs::write(self.0.join("config/standalone.toml"), text).unwrap();
    }
    fn load(&self, cli: &Cli) -> Result<instruments_standalone::settings::Settings, String> {
        cli.load(Some(Path::new("config/standalone.toml")), &self.0)
    }
}
impl Drop for Config {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn cli(args: &[&str]) -> Cli {
    Cli::parse(args.iter().map(|s| s.to_string())).unwrap()
}

#[test]
fn empty_and_missing() {
    let config = Config::new("empty");
    assert!(
        config
            .load(&cli(&["--config", "missing"]))
            .unwrap_err()
            .contains("missing")
    );
    for present in [false, true] {
        if present {
            config.write("");
        }
        let s = config.load(&cli(&[])).unwrap();
        assert_eq!(
            (
                s.audio.rate,
                s.audio.buffer,
                s.audio.threads,
                s.audio.rt_priority
            ),
            (
                None,
                if cfg!(target_arch = "aarch64") {
                    192
                } else {
                    128
                },
                instruments_standalone::settings::threads_for(
                    std::thread::available_parallelism().map_or(1, |n| n.get())
                ),
                70,
            )
        );
        assert!(s.model.is_none() && s.preset.is_none() && s.quality.is_none());
        assert_eq!(
            default_quality(),
            cfg!(target_arch = "aarch64").then_some(Quality::Low)
        );
    }
}

#[test]
fn file_and_command_line_paths_and_overrides() {
    let config = Config::new("full");
    config.write(
        r#"preset="p.inpiano"
model="models/p"
models_dir="extra"
quality="high"
[audio]
device="out"
rate=44100
buffer=256
threads=3
rt_priority=65
[midi]
input="keyboard"
transpose=-48
"#,
    );
    let s = config.load(&cli(&[])).unwrap();
    assert_eq!(
        s.preset.as_deref().map(Path::new),
        Some(config.0.join("config/p.inpiano").as_path())
    );
    assert_eq!(s.model, Some(config.0.join("config/models/p")));
    assert_eq!(s.models_dir, Some(config.0.join("config/extra")));
    assert_eq!(s.quality, Some(Quality::High));
    assert_eq!(s.audio.device.as_deref(), Some("out"));
    assert_eq!(s.midi.transpose, -48);
    assert_eq!(s.midi.input.as_deref(), Some("keyboard"));
    assert_eq!(
        (
            s.audio.rate,
            s.audio.buffer,
            s.audio.threads,
            s.audio.rt_priority
        ),
        (Some(44100), 256, 3, 65)
    );
    let s = config
        .load(&cli(&[
            "--rate=48000",
            "--threads",
            "2",
            "--rt-priority=0",
            "--device=USB",
            "--buffer=64",
            "--quality",
            "medium",
            "--midi=one",
            "--model=y",
            "--models-dir",
            "other",
            "--preset=x",
        ]))
        .unwrap();
    assert_eq!(s.model, Some(config.0.join("y")));
    assert_eq!(s.models_dir, Some(config.0.join("other")));
    assert_eq!(s.preset.unwrap(), config.0.join("x").to_str().unwrap());
    assert_eq!(s.quality, Some(Quality::Medium));
    assert_eq!(s.midi.input.as_deref(), Some("one"));
    assert_eq!(s.audio.device.as_deref(), Some("USB"));
    assert_eq!(
        (
            s.audio.rate,
            s.audio.buffer,
            s.audio.threads,
            s.audio.rt_priority
        ),
        (Some(48000), 64, 2, 0)
    );
    config.write("preset='werckmeister-iii'");
    assert_eq!(
        config.load(&cli(&[])).unwrap().preset.as_deref(),
        Some("werckmeister-iii")
    );
}
#[test]
fn invalid_keys_and_ranges() {
    let config = Config::new("invalid");
    for (text, key) in [
        ("[midi]\ntranspose=-49", "midi.transpose"),
        ("[midi]\ntranspose=49", "midi.transpose"),
        ("bad=1", "bad"),
        ("[audio]\nbad=1", "bad"),
        ("[midi]\nbad=1", "bad"),
        ("quality='bad'", "quality"),
    ] {
        config.write(text);
        assert!(config.load(&cli(&[])).unwrap_err().contains(key));
    }
    for (key, lo, hi) in [
        ("rate", 8000, 192000),
        ("buffer", 16, 8192),
        ("threads", 1, 8),
        ("rt_priority", 0, 99),
    ] {
        for value in [lo - 1, lo, hi, hi + 1] {
            config.write(&format!("[audio]\n{key}={value}"));
            let r = config.load(&cli(&[]));
            if (lo..=hi).contains(&value) {
                assert!(r.is_ok());
            } else {
                assert!(r.unwrap_err().contains(key));
            }
        }
    }
}
#[test]
fn command_line_replaces_an_invalid_value_in_the_file() {
    let config = Config::new("override");
    config.write("[audio]\nbuffer=15");
    assert!(config.load(&cli(&[])).is_err());
    assert_eq!(
        config.load(&cli(&["--buffer=64"])).unwrap().audio.buffer,
        64
    );
}
#[test]
fn command_line_actions_and_invalid_options() {
    for (opt, action) in [
        ("--list", Action::List),
        ("--help", Action::Help),
        ("--version", Action::Version),
    ] {
        assert_eq!(cli(&[opt]).action, action);
    }
    assert_eq!(
        cli(&["--stats=0.25"]).stats,
        Some(Duration::from_millis(250))
    );
    for args in [
        vec!["--device", "--list"],
        vec!["--model"],
        vec!["--preset="],
        vec!["--foo"],
        vec!["--list=1"],
        vec!["--threads=9"],
        vec!["--stats=nan"],
        vec!["--rate=text"],
        vec!["--quality=super"],
    ] {
        assert!(Cli::parse(args.into_iter().map(str::to_owned)).is_err());
    }
}

#[test]
fn instrument_can_be_selected_in_settings_or_on_the_command_line() {
    let config = Config::new("instrument");
    assert_eq!(config.load(&cli(&[])).unwrap().instrument, "piano");
    config.write("instrument = 'piano'");
    assert_eq!(config.load(&cli(&[])).unwrap().instrument, "piano");
    config.write("instrument = 'pipe-organ'");
    assert_eq!(config.load(&cli(&[])).unwrap().instrument, "pipe-organ");
    config.write("instrument = 'harpsichord'");
    let error = config.load(&cli(&[])).unwrap_err();
    assert!(error.contains("harpsichord") && error.contains("piano"));
    let error = Cli::parse(["--instrument=harpsichord".into()]).unwrap_err();
    assert!(error.contains("harpsichord") && error.contains("piano"));
    assert_eq!(
        config
            .load(&cli(&["--instrument", "piano"]))
            .unwrap()
            .instrument,
        "piano"
    );
}

#[test]
fn room_defaults_and_config() {
    use instruments_dsp::room::RoomTail;

    let config = Config::new("room");
    let default = config.load(&cli(&[])).unwrap().room;
    assert_eq!(default.enabled, None);
    assert_eq!(
        default.effective_tail(),
        if cfg!(target_arch = "aarch64") {
            RoomTail::Cut40
        } else {
            RoomTail::Full
        }
    );
    for (name, expected) in [
        ("full", RoomTail::Full),
        ("60db", RoomTail::Cut60),
        ("40db", RoomTail::Cut40),
        ("ssm", RoomTail::Ssm),
    ] {
        config.write(&format!("[room]\nenabled=false\ntail='{name}'"));
        let room = config.load(&cli(&[])).unwrap().room;
        assert_eq!(room.enabled, Some(false));
        assert_eq!(room.tail, Some(expected));
        assert_eq!(room.effective_tail(), expected);
    }
    for (text, key) in [
        ("[room]\nunknown=true", "unknown"),
        ("[room]\ntail='50db'", "50db"),
    ] {
        config.write(text);
        assert!(config.load(&cli(&[])).unwrap_err().contains(key));
    }
}

#[test]
fn room_cli_values_and_precedence() {
    use instruments_dsp::room::RoomTail;

    let config = Config::new("room-cli");
    config.write("[room]\nenabled=false\ntail='ssm'");
    for (name, enabled, tail) in [
        ("off", false, Some(RoomTail::Cut40)),
        ("on", true, Some(RoomTail::Cut40)),
        ("full", true, Some(RoomTail::Full)),
        ("60db", true, Some(RoomTail::Cut60)),
        ("40db", true, Some(RoomTail::Cut40)),
        ("ssm", true, Some(RoomTail::Ssm)),
    ] {
        let settings = config.load(&cli(&["--room=40db", "--room", name])).unwrap();
        assert_eq!(settings.room.enabled, Some(enabled));
        assert_eq!(settings.room.tail, tail);
    }
    // `on` and `off` keep the config file's tail.
    for (name, enabled) in [("on", true), ("off", false)] {
        let settings = config.load(&cli(&["--room", name])).unwrap();
        assert_eq!(settings.room.enabled, Some(enabled));
        assert_eq!(settings.room.tail, Some(RoomTail::Ssm));
    }
    assert!(Cli::parse(["--room=50db".into()]).is_err());
}

#[test]
fn ble_defaults_and_config() {
    let config = Config::new("ble");
    let midi = config.load(&cli(&[])).unwrap().midi;
    assert_eq!(midi.ble, None);
    assert_eq!(midi.ble_name, None);
    assert_eq!(midi.ble_enabled(), cfg!(target_arch = "aarch64"));
    assert_eq!(midi.effective_ble_name(), "Instruments");

    config.write("[midi]\nble=true\nble_name='Pi Piano'");
    let midi = config.load(&cli(&[])).unwrap().midi;
    assert_eq!(midi.ble, Some(true));
    assert_eq!(midi.ble_name.as_deref(), Some("Pi Piano"));
    assert!(midi.ble_enabled());
    assert_eq!(midi.effective_ble_name(), "Pi Piano");

    config.write("[midi]\nble=false");
    let midi = config.load(&cli(&[])).unwrap().midi;
    assert_eq!(midi.ble, Some(false));
    assert!(!midi.ble_enabled());
    // An explicit name survives even with BLE off.
    config.write("[midi]\nble=false\nble_name='Named'");
    let midi = config.load(&cli(&[])).unwrap().midi;
    assert!(!midi.ble_enabled());
    assert_eq!(midi.effective_ble_name(), "Named");
    config.write("[midi]\nbad=1");
    assert!(config.load(&cli(&[])).unwrap_err().contains("bad"));
}

#[test]
fn ble_cli_overrides_the_config_file() {
    let config = Config::new("ble-cli");
    config.write("[midi]\nble=true\nble_name='Pi Piano'");
    let settings = config.load(&cli(&["--ble-midi=off"])).unwrap();
    assert_eq!(settings.midi.ble, Some(false));
    assert!(!settings.midi.ble_enabled());
    assert_eq!(settings.midi.effective_ble_name(), "Pi Piano");

    let settings = config
        .load(&cli(&["--ble-midi", "on", "--ble-name", "My Piano"]))
        .unwrap();
    assert_eq!(settings.midi.ble, Some(true));
    assert_eq!(settings.midi.ble_name.as_deref(), Some("My Piano"));
    assert_eq!(settings.midi.effective_ble_name(), "My Piano");
    // `true` and `false` are accepted spellings; later flags win.
    let settings = config
        .load(&cli(&["--ble-midi=true", "--ble-midi=false"]))
        .unwrap();
    assert_eq!(settings.midi.ble, Some(false));
}

#[test]
fn ble_name_validation_and_invalid_flags() {
    let config = Config::new("ble-invalid");
    // Empty, 30 bytes, and control characters are rejected; 29 bytes is fine.
    config.write("[midi]\nble_name=''");
    assert!(config.load(&cli(&[])).unwrap_err().contains("ble_name"));
    config.write(&format!("[midi]\nble_name='{}'", "x".repeat(30)));
    assert!(config.load(&cli(&[])).unwrap_err().contains("ble_name"));
    config.write("[midi]\nble_name='a\tb'");
    assert!(config.load(&cli(&[])).unwrap_err().contains("ble_name"));
    config.write(&format!("[midi]\nble_name='{}'", "x".repeat(29)));
    assert!(config.load(&cli(&[])).is_ok());

    for args in [
        vec!["--ble-midi", "maybe"],
        vec!["--ble-midi="],
        vec!["--ble-name="],
        vec!["--ble-name", ""],
        vec!["--ble-name", &("\u{7}".to_owned() + "a")],
    ] {
        let error = Cli::parse(args.into_iter().map(str::to_owned)).expect_err("must be rejected");
        assert!(error.contains("ble"));
    }
}

#[test]
fn web_configuration() {
    let c = Config::new("web");
    let defaults = c.load(&cli(&[])).unwrap().web;
    assert_eq!(defaults.enabled, None);
    assert_eq!(defaults.bind, "0.0.0.0:8080");
    c.write("[web]\nenabled=false\nbind='[::1]:9090'\ndir='.'\npairing_code='123-456'");
    let web = c.load(&cli(&[])).unwrap().web;
    assert_eq!(web.enabled, Some(false));
    assert_eq!(web.dir.unwrap(), c.0.join("config"));
    let web = c
        .load(&cli(&[
            "--web",
            "true",
            "--web-dir",
            "assets",
            "--web-bind",
            "127.0.0.1:0",
            "--pairing-code",
            "abcd",
        ]))
        .unwrap()
        .web;
    assert_eq!(web.enabled, Some(true));
    assert_eq!(web.dir.unwrap(), c.0.join("assets"));
    assert_eq!(web.bind, "127.0.0.1:0");
    assert_eq!(web.pairing_code.as_deref(), Some("abcd"));
    for args in [
        ["--web", "yes"],
        ["--web-bind", "localhost"],
        ["--port", "65536"],
        ["--port", "-1"],
        ["--port", "http"],
        ["--pairing-code", "12-3"],
        ["--pairing-code", "ab\ncd"],
        ["--pairing-code", "abcdé"],
    ] {
        assert!(
            Cli::parse(args.map(String::from))
                .and_then(|cli| c.load(&cli))
                .is_err()
        )
    }
}

#[test]
fn port_replaces_only_the_port() {
    let c = Config::new("port");
    let bind = |args: &[&str]| c.load(&cli(args)).unwrap().web.bind;
    assert_eq!(bind(&["--port", "8099"]), "0.0.0.0:8099");
    assert_eq!(bind(&["--port=1", "--port=2"]), "0.0.0.0:2");
    for args in [
        ["--port", "8099", "--web-bind", "127.0.0.1:9000"],
        ["--web-bind", "127.0.0.1:9000", "--port", "8099"],
    ] {
        assert_eq!(bind(&args), "127.0.0.1:8099");
    }
    c.write("[web]\nbind='[::1]:9090'");
    assert_eq!(bind(&["--port", "8099"]), "[::1]:8099");
}

#[test]
fn web_starts_when_headless_or_asked_for() {
    let c = Config::new("web-auto");
    // (without a screen, with one)
    let starts = |args: &[&str]| {
        let web = c.load(&cli(args)).unwrap().web;
        (web.starts(true), web.starts(false))
    };
    assert_eq!(starts(&[]), (true, false));
    assert_eq!(starts(&["--web", "on"]), (true, true));
    assert_eq!(starts(&["--web", "off"]), (false, false));
    // setting the remote up asks for it, a switch beside it decides
    for option in [
        ["--port", "8099"],
        ["--web-bind", "127.0.0.1:1"],
        ["--web-dir", "x"],
        ["--pairing-code", "abcd"],
    ] {
        assert_eq!(starts(&option), (true, true));
        assert_eq!(
            starts(&[&option[..], &["--web", "auto"]].concat()),
            (true, true)
        );
        assert_eq!(
            starts(&[&option[..], &["--web", "off"]].concat()),
            (false, false)
        );
    }
    // the file's switch holds against a port, and --web auto undoes it
    c.write("[web]\nenabled=false");
    assert_eq!(starts(&["--port", "8099"]), (false, false));
    assert_eq!(starts(&["--web", "auto"]), (true, false));
    c.write("[web]\nenabled=true");
    assert_eq!(starts(&[]), (true, true));
}

#[test]
fn headless_sessions() {
    let with = |vars: &[(&str, &str)]| {
        headless(|name| vars.iter().find(|(n, _)| *n == name).map(|(_, v)| v.into()))
    };
    let screen_without_variables = cfg!(any(windows, target_os = "macos"));
    assert_eq!(with(&[]), !screen_without_variables);
    assert_eq!(with(&[("DISPLAY", "")]), !screen_without_variables);
    assert!(!with(&[("DISPLAY", ":0")]));
    assert!(!with(&[("WAYLAND_DISPLAY", "wayland-1")]));
    // over SSH nobody sits at the screen, forwarded X11 or not
    assert!(with(&[
        ("SSH_CONNECTION", "a b"),
        ("DISPLAY", "localhost:10.0")
    ]));
    assert!(with(&[
        ("SSH_TTY", "/dev/pts/0"),
        ("WAYLAND_DISPLAY", "wayland-1")
    ]));
}

#[test]
fn audio_system_setting_and_option() {
    let config = Config::new("audio-system");
    assert_eq!(config.load(&cli(&[])).unwrap().audio.system, None);
    config.write("[audio]\nsystem = \"alsa\"\n");
    assert_eq!(
        config.load(&cli(&[])).unwrap().audio.system,
        Some(AudioSystem::Alsa)
    );
    for (arg, expected) in [
        ("auto", None),
        ("pipewire", Some(AudioSystem::PipeWire)),
        ("pulse", Some(AudioSystem::PulseAudio)),
        ("PulseAudio", Some(AudioSystem::PulseAudio)),
        ("jack", Some(AudioSystem::Jack)),
    ] {
        let s = config.load(&cli(&["--audio-system", arg])).unwrap();
        assert_eq!(s.audio.system, expected, "{arg}");
    }
    assert!(Cli::parse(["--audio-system=oss".to_string()]).is_err());
    config.write("[audio]\nsystem = \"oss\"\n");
    assert!(config.load(&cli(&[])).is_err());
}

#[test]
fn audio_systems_fallback_order() {
    use AudioSystem::*;
    let linux = cfg!(target_os = "linux");
    let all = |_| true;
    let none = |_| false;
    let auto = audio_systems(None, all).unwrap();
    if linux {
        let mut expected = Vec::new();
        if cfg!(feature = "pipewire") {
            expected.push(PipeWire);
        }
        if cfg!(feature = "pulseaudio") {
            expected.push(PulseAudio);
        }
        expected.push(Alsa);
        assert_eq!(auto, expected);
        // No sound server answering: ALSA alone, never JACK by itself.
        assert_eq!(audio_systems(None, none).unwrap(), [Alsa]);
        assert_eq!(
            audio_systems(None, |s| s == PulseAudio).unwrap(),
            if cfg!(feature = "pulseaudio") {
                vec![PulseAudio, Alsa]
            } else {
                vec![Alsa]
            }
        );
        assert_eq!(audio_systems(Some(Alsa), none).unwrap(), [Alsa]);
    } else {
        assert_eq!(auto, [Native]);
    }
    // A chosen system is tried alone, even when its server seems down: it says why it fails.
    for system in AudioSystem::ALL {
        let chosen = audio_systems(Some(system), none);
        if system.compiled() {
            assert_eq!(chosen.unwrap(), [system]);
        } else {
            assert!(chosen.unwrap_err().contains("not in this build"));
        }
    }
}

#[test]
fn window_opens_where_there_is_a_screen_or_when_asked_for() {
    use instruments_standalone::settings::HAS_WINDOW;
    let config = Config::new("gui");
    let window = |args: &[&str], headless| config.load(&cli(args)).unwrap().window(headless);
    // auto: a window on a desktop (if the build has one), none headless.
    assert_eq!(window(&[], false), Ok(HAS_WINDOW));
    assert_eq!(window(&[], true), Ok(false));
    assert_eq!(window(&["--gui", "auto"], false), Ok(HAS_WINDOW));
    assert_eq!(window(&["--gui=off"], false), Ok(false));
    if HAS_WINDOW {
        assert_eq!(window(&["--gui", "on"], true), Ok(true));
    } else {
        assert!(
            window(&["--gui", "on"], true)
                .unwrap_err()
                .contains("window")
        );
    }
    // Window and remote together: the web remote keeps its own switch.
    let s = config.load(&cli(&["--gui=on", "--web=on"])).unwrap();
    assert_eq!((s.gui, s.web.starts(false)), (Some(true), true));
    config.write("gui = false\n");
    assert_eq!(window(&[], false), Ok(false));
    assert_eq!(window(&["--gui=auto"], false), Ok(HAS_WINDOW));
    assert!(Cli::parse(["--gui=maybe".to_string()]).is_err());
}

#[test]
fn desktop_uses_two_threads_from_four_cpus() {
    use instruments_standalone::settings::threads_for;
    if cfg!(target_arch = "aarch64") {
        assert_eq!([threads_for(4), threads_for(8)], [3, 3]);
    } else {
        assert_eq!([1, 2, 3, 4, 16].map(threads_for), [1, 1, 1, 2, 2]);
    }
}
