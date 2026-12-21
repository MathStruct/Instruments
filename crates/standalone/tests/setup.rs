//! The *Setup* page's choices: applying, saving and reading them back (T-112 C, D4).
use instruments_remote_protocol::setup::SetupChoice;
use instruments_standalone::{
    settings::{AudioSystem, Cli, Settings},
    setup,
};
use std::{fs, path::PathBuf};

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("instruments-t112c-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}
fn load(path: &std::path::Path) -> Settings {
    Cli::parse([])
        .unwrap()
        .load(Some(path), path.parent().unwrap())
        .unwrap()
}

fn choice() -> SetupChoice {
    SetupChoice {
        system: Some("alsa".into()),
        device: Some("hw:UR22".into()),
        rate: Some(96_000),
        buffer: 256,
        rt_priority: 60,
        midi_input: Some("Keystation".into()),
        ble: true,
        ble_name: "Stage piano".into(),
        gui: Some(false),
        web: Some(true),
    }
}

#[test]
fn saving_keeps_the_files_other_keys_and_comments() {
    let dir = dir("save");
    let path = dir.join("standalone.toml");
    let original = "# My piano\npreset = \"werckmeister-iii\" # tuned\n\n[audio]\n# the card\nthreads = 2\ndevice = \"old\"\n\n[midi]\ntranspose = -2\n";
    fs::write(&path, original).unwrap();
    setup::save(&path, &choice()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    for kept in [
        "# My piano",
        "preset = \"werckmeister-iii\" # tuned",
        "# the card",
        "threads = 2",
        "transpose = -2",
    ] {
        assert!(text.contains(kept), "{kept} lost:\n{text}");
    }
    let s = load(&path);
    assert_eq!(setup::choice(&s), choice());
    assert_eq!((s.audio.threads, s.midi.transpose), (2, -2));
    assert_eq!(s.audio.system, Some(AudioSystem::Alsa));
    // Back to automatic: the keys go, the file still reads.
    let automatic = SetupChoice {
        system: None,
        device: None,
        rate: None,
        midi_input: None,
        gui: None,
        web: None,
        ..choice()
    };
    setup::save(&path, &automatic).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("system") && !text.contains("hw:UR22") && !text.contains("gui"));
    assert_eq!(setup::choice(&load(&path)), automatic);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn saving_creates_a_missing_file() {
    let dir = dir("new");
    let path = dir.join("instruments/standalone.toml");
    setup::save(&path, &choice()).unwrap();
    assert_eq!(setup::choice(&load(&path)), choice());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apply_checks_the_choice_and_keeps_the_rest() {
    let mut settings = Cli::parse(["--threads=2".into(), "--preset=werckmeister-iii".into()])
        .unwrap()
        .load(None, ".".as_ref())
        .unwrap();
    setup::apply(&mut settings, &choice()).unwrap();
    assert_eq!(setup::choice(&settings), choice());
    assert_eq!(settings.audio.threads, 2);
    assert_eq!(settings.preset.as_deref(), Some("werckmeister-iii"));
    // An empty text means the default.
    setup::apply(
        &mut settings,
        &SetupChoice {
            device: Some("  ".into()),
            midi_input: Some(String::new()),
            ..choice()
        },
    )
    .unwrap();
    assert_eq!(
        (
            settings.audio.device.as_deref(),
            settings.midi.input.as_deref()
        ),
        (None, None)
    );
    for bad in [
        SetupChoice {
            buffer: 4,
            ..choice()
        },
        SetupChoice {
            rt_priority: 120,
            ..choice()
        },
        SetupChoice {
            system: Some("oss".into()),
            ..choice()
        },
        SetupChoice {
            ble_name: String::new(),
            ..choice()
        },
        SetupChoice {
            rate: Some(1),
            ..choice()
        },
    ] {
        let before = setup::choice(&settings);
        assert!(setup::apply(&mut settings, &bad).is_err(), "{bad:?}");
        assert_eq!(setup::choice(&settings), before);
    }
}

#[test]
fn the_command_line_choices_are_named() {
    let cli = Cli::parse(
        [
            "--device=hw:0",
            "--buffer=256",
            "--device=hw:1",
            "--port=8099",
            "--quality=low",
        ]
        .map(String::from),
    )
    .unwrap();
    assert_eq!(cli.overridden(), ["output device", "buffer", "web remote"]);
}

#[test]
fn command_line_values_are_saved_only_when_changed_on_the_page() {
    let dir = dir("cli");
    let path = dir.join("standalone.toml");
    fs::write(&path, "[audio]\nbuffer = 192\n").unwrap();
    // This run: --buffer 512 --gui off on the command line.
    let cli = Cli::parse(["--buffer=512", "--gui=off"].map(String::from)).unwrap();
    let mut current = cli.load(Some(&path), &dir).unwrap();
    let before = setup::choice(&current);
    assert_eq!((before.buffer, before.gui), (512, Some(false)));
    // The page changes the device only.
    setup::apply(
        &mut current,
        &SetupChoice {
            device: Some("hw:1".into()),
            ..before.clone()
        },
    )
    .unwrap();
    let file = setup::saved(&path).unwrap();
    let save = setup::to_save(&file, &before, &setup::choice(&current));
    setup::save(&path, &save).unwrap();
    let saved = setup::saved(&path).unwrap();
    assert_eq!(
        (saved.device.as_deref(), saved.buffer, saved.gui),
        (Some("hw:1"), 192, None)
    );
    // Changed on the page, the buffer is saved even though the command line gave it.
    let before = setup::choice(&current);
    setup::apply(
        &mut current,
        &SetupChoice {
            buffer: 256,
            ..before.clone()
        },
    )
    .unwrap();
    let save = setup::to_save(
        &setup::saved(&path).unwrap(),
        &before,
        &setup::choice(&current),
    );
    setup::save(&path, &save).unwrap();
    assert_eq!(setup::saved(&path).unwrap().buffer, 256);
    fs::remove_dir_all(dir).unwrap();
}

fn check_table_round_trip(name: &str, original: &str) {
    let dir = dir(name);
    let path = dir.join("standalone.toml");
    fs::write(&path, original).unwrap();
    setup::save(&path, &choice()).unwrap();
    assert_eq!(setup::saved(&path).unwrap(), choice());
    assert_eq!(load(&path).audio.threads, 2);
    assert!(fs::read_to_string(&path).unwrap().contains("# keep me"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn saves_standard_audio_table() {
    check_table_round_trip("standard", "[audio]\nbuffer = 128 # keep me\nthreads = 2\n");
}

#[test]
fn saves_inline_audio_table() {
    check_table_round_trip(
        "inline",
        "audio = { buffer = 128, threads = 2 } # keep me\n",
    );
}

#[test]
fn saves_dotted_audio_table() {
    check_table_round_trip(
        "dotted",
        "audio.buffer = 128 # keep me\naudio.threads = 2\n",
    );
}

#[test]
fn stale_setup_edits_merge_by_field() {
    let base = choice();
    let first = SetupChoice {
        buffer: 512,
        ..base.clone()
    };
    let second = SetupChoice {
        rate: Some(48_000),
        ..base.clone()
    };
    let live = setup::merge(&base, &base, &first).unwrap();
    let live = setup::merge(&live, &base, &second).unwrap();
    assert_eq!(live.buffer, 512);
    assert_eq!(live.rate, Some(48_000));
}

#[test]
fn applying_the_base_leaves_live_setup_unchanged() {
    let base = choice();
    let live = SetupChoice {
        buffer: 512,
        ..base.clone()
    };
    assert_eq!(setup::merge(&live, &base, &base).unwrap(), live);
}

#[test]
fn changing_system_does_not_keep_live_device_from_old_system() {
    let base = SetupChoice {
        system: Some("alsa".into()),
        device: None,
        ..choice()
    };
    // Client B picked an ALSA device.
    let live = SetupChoice {
        device: Some("alsa:hw:USB,1".into()),
        ..base.clone()
    };
    // Client A switched the system to PipeWire (leaving device as None).
    let after = SetupChoice {
        system: Some("pipewire".into()),
        device: None,
        ..base.clone()
    };
    let merged = setup::merge(&live, &base, &after).unwrap();
    assert_eq!(merged.system.as_deref(), Some("pipewire"));
    assert_eq!(merged.device, None);
}

#[test]
fn stale_device_edit_after_system_change_is_refused() {
    let base = SetupChoice {
        system: Some("alsa".into()),
        device: None,
        ..choice()
    };
    // Client B switched from ALSA to PipeWire (or Automatic).
    for live_system in [Some("pipewire".into()), None] {
        let live = SetupChoice {
            system: live_system,
            device: None,
            ..base.clone()
        };
        // Client A still had ALSA loaded and picked an ALSA device.
        let after = SetupChoice {
            device: Some("alsa:hw:USB,1".into()),
            ..base.clone()
        };
        let error = setup::merge(&live, &base, &after).unwrap_err();
        assert!(error.contains("Audio system changed"), "{error}");
    }
    // Changing an unrelated field (buffer) still merges cleanly onto the new system.
    let live = SetupChoice {
        system: Some("pipewire".into()),
        device: None,
        ..base.clone()
    };
    let after = SetupChoice {
        buffer: 512,
        ..base.clone()
    };
    let merged = setup::merge(&live, &base, &after).unwrap();
    assert_eq!(merged.system.as_deref(), Some("pipewire"));
    assert_eq!(merged.device, None);
    assert_eq!(merged.buffer, 512);
}

#[test]
fn to_save_pairs_cli_system_with_newly_chosen_device() {
    let file = SetupChoice {
        system: Some("alsa".into()),
        device: Some("alsa:hw:0".into()),
        ..choice()
    };
    // Started with --audio-system pipewire.
    let before = SetupChoice {
        system: Some("pipewire".into()),
        device: None,
        ..file.clone()
    };
    // User picked a PipeWire device on the Setup page.
    let after = SetupChoice {
        device: Some("pipewire:42".into()),
        ..before.clone()
    };
    let save = setup::to_save(&file, &before, &after);
    assert_eq!(save.system.as_deref(), Some("pipewire"));
    assert_eq!(save.device.as_deref(), Some("pipewire:42"));
}
