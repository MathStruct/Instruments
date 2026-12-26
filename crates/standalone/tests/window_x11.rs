//! Opens the standalone's window on an X server and closes it again (T-112 B). Ignored: it
//! needs a display, and runs in `scripts/gui-smoke-test.sh` on Xvfb.
#![cfg(all(target_os = "linux", feature = "window"))]

use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

#[test]
#[ignore = "needs an X server; run scripts/gui-smoke-test.sh"]
fn window_opens_and_a_signal_closes_it() {
    open_and_interrupt("piano");
}

#[test]
#[ignore = "needs an X server; run scripts/gui-smoke-test.sh"]
fn the_other_instruments_have_a_window_too() {
    for instrument in [
        "pipe-organ",
        "tonewheel-organ",
        "drawbar-combo-organ",
        "tab-combo-organ",
        "electric-piano",
    ] {
        open_and_interrupt(instrument);
    }
}

fn open_and_interrupt(instrument: &str) {
    assert!(std::env::var_os("DISPLAY").is_some(), "no DISPLAY");
    let config = std::env::temp_dir().join(format!(
        "instruments-t112-{instrument}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&config).unwrap();
    let mut app = Command::new(env!("CARGO_BIN_EXE_instruments-standalone"))
        // ALSA's null device: plays nowhere, needs no sound card or server.
        .args([
            "--instrument",
            instrument,
            "--audio-system",
            "alsa",
            "--device",
            "null",
            "--ble-midi",
            "off",
        ])
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("SSH_CONNECTION")
        .env_remove("SSH_TTY")
        .env("XDG_CONFIG_HOME", &config)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (tx, rx) = mpsc::channel();
    let stderr = app.stderr.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            eprintln!("app: {line}");
            let _ = tx.send(line);
        }
    });
    let opened = loop {
        match rx.recv_timeout(Duration::from_secs(60)) {
            Ok(line) if line.starts_with("Window open") => break true,
            Ok(line) if line.starts_with("Web remote listening") => {
                panic!("a desktop session started the web remote")
            }
            Ok(_) => {}
            Err(_) => break false,
        }
    };
    // SIGINT, as Ctrl-C: the app closes its window and releases the audio device.
    let pid = app.id().to_string();
    Command::new("kill").args(["-INT", &pid]).status().unwrap();
    let status = app.wait().unwrap();
    std::fs::remove_dir_all(&config).unwrap();
    assert!(opened, "the window did not open");
    assert!(status.success(), "{status}");
}
