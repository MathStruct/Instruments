#![deny(unsafe_code)]
mod inputs;
mod output;
use instruments_instrument::{
    Instrument,
    presets::{factory_key, read_factory_preset, read_preset_file},
};
use instruments_piano::Piano;
#[cfg(target_os = "linux")]
use instruments_standalone::ble_bluez;
use instruments_standalone::{
    InstrumentChoice, Player, Ports, priority,
    settings::{Action, Cli, Settings, default_path, default_quality, headless},
    stats::Stats,
};
use std::{
    env,
    process::ExitCode,
    sync::{Arc, Mutex, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str =
    "Usage: instruments-standalone [--instrument piano] [--config FILE]
       [--audio-system auto|pipewire|pulseaudio|jack|alsa] [--device TEXT] [--rate HZ] [--buffer FRAMES]
       [--threads N] [--rt-priority N] [--midi TEXT] [--ble-midi on|off] [--ble-name TEXT]
       [--gui auto|on|off] [--web auto|on|off] [--port N] [--web-bind ADDR:PORT] [--web-dir DIR] [--pairing-code CODE]
       [--preset KEY|FILE] [--model DIR] [--models-dir DIR]
       [--quality ultra|high|medium|low] [--room off|on|full|60db|40db|ssm] [--stats SECONDS]
       [--list] [--help] [--version]

\
The web remote (--web auto) starts when there is no screen or over SSH, or when --port,
\
--web-bind, --web-dir or --pairing-code is given. Its port is 8080 unless --port says otherwise.
\
--gui auto opens the editor in a window where there is a screen; closing it ends the app.
\
--audio-system auto tries PipeWire, then PulseAudio, then ALSA (what this build has and what runs).";
fn main() -> ExitCode {
    let cli = match Cli::parse(env::args().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 2.into();
        }
    };
    match cli.action {
        Action::Help => println!("{HELP}"),
        Action::Version => println!(
            "instruments-standalone {}",
            instruments_instrument::version::version()
        ),
        Action::List => {
            output::list();
            inputs::list();
        }
        Action::Play => {
            if let Err(e) = run(&cli) {
                eprintln!("instruments-standalone: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn run(cli: &Cli) -> Result<()> {
    let settings = cli.load(default_path().as_deref(), &env::current_dir()?)?;
    match InstrumentChoice::from_id(&settings.instrument)? {
        InstrumentChoice::Piano => play::<Piano>(&settings, cli.stats),
    }
}

fn play<I: instruments_standalone::RemoteInstrument>(
    settings: &Settings,
    stats_interval: Option<Duration>,
) -> Result<()> {
    priority::install_signals()?;
    let headless = headless(|name| env::var_os(name));
    let window = settings.window(headless)?;
    let instrument = match &settings.model {
        Some(path) => I::with_model_directory(path)?,
        None => I::new()?,
    };
    let paths = instruments_standalone::ModelPaths {
        explicit: settings.model.clone(),
        extra: settings.models_dir.clone(),
    };
    let manager = Arc::new(instruments_instrument::ModelManager::new(
        Arc::new(instrument),
        paths.scan::<I>(),
    ));
    parameters_with_models(settings, manager.instrument().as_ref(), Some(&manager))?;
    if let Some(attribution) = manager.instrument().attribution() {
        eprintln!("{attribution}");
    }
    let web = settings.web.starts(headless);
    if !web && !window && settings.web.enabled.is_none() {
        eprintln!("Web remote off in a desktop session (--web on or --port N starts it)");
    }
    // The window needs the main thread (winit); audio, MIDI and the remote run beside it.
    std::thread::scope(|scope| {
        let (remote_tx, remote_rx) = std::sync::mpsc::channel();
        let audio = scope.spawn(|| {
            let result = run_audio(
                settings,
                manager,
                paths,
                web,
                window,
                stats_interval,
                remote_tx,
            );
            // Closes the window when the audio ends first (a failure, or a signal).
            priority::STOP.store(true, Relaxed);
            result.map_err(|e| e.to_string())
        });
        if window {
            show_window::<I>(remote_rx);
        }
        audio
            .join()
            .unwrap_or_else(|_| Err("audio thread panicked".into()))
            .map_err(Into::into)
    })
}

/// Shows the window until it is closed; closing it ends the app.
#[cfg(feature = "window")]
fn show_window<I: instruments_standalone::RemoteInstrument>(
    remote: std::sync::mpsc::Receiver<Arc<instruments_standalone::web::Remote>>,
) {
    // Nothing arrives when the audio could not start: its error is reported by the caller.
    let Ok(remote) = remote.recv() else { return };
    let title = format!("Instruments {}", I::INFO.name);
    match instruments_standalone::window::run(&remote, &title, &priority::STOP) {
        Ok(()) => priority::STOP.store(true, Relaxed),
        Err(e) => eprintln!("Window unavailable: {e}; running without it (Ctrl-C ends)"),
    }
}
#[cfg(not(feature = "window"))]
fn show_window<I>(_: std::sync::mpsc::Receiver<Arc<instruments_standalone::web::Remote>>) {}

fn run_audio<I: instruments_standalone::RemoteInstrument>(
    settings: &Settings,
    manager: Arc<instruments_instrument::ModelManager<I>>,
    paths: instruments_standalone::ModelPaths,
    web: bool,
    window: bool,
    stats_interval: Option<Duration>,
    remote_tx: std::sync::mpsc::Sender<Arc<instruments_standalone::web::Remote>>,
) -> Result<()> {
    let audio = output::Output::select(&settings.audio)?;
    let rt_priority = if audio.allows_realtime() {
        settings.audio.rt_priority
    } else {
        0
    };
    let (mut player, ports) = Player::with_models(
        manager,
        paths,
        audio.config.sample_rate,
        settings.audio.buffer as usize,
        settings.audio.threads,
        rt_priority,
    )?;
    // BLE MIDI allocates its input ports lazily from the D-Bus threads, so
    // the ports travel behind the same Arc<Mutex> the main loop scans with.
    // The audio thread never touches the mutex.
    let ports = Arc::new(Mutex::new(ports));
    player.set_transpose(settings.midi.transpose);
    use instruments_standalone::web::Remote;
    let mut remote = web
        .then(|| {
            Remote::start(&settings.web, true, &player, ports.clone())
                .map_err(|e| eprintln!("Web remote unavailable: {e}"))
                .ok()
        })
        .flatten();
    // The window talks to the remote's runtime even without the web server.
    if window && remote.is_none() {
        remote = Some(Remote::start(&settings.web, false, &player, ports.clone())?);
    }
    let remote = remote.map(Arc::new);
    if window && let Some(remote) = &remote {
        let _ = remote_tx.send(remote.clone());
    }
    if cfg!(target_os = "linux") && player.rt_priority != rt_priority {
        eprintln!("SCHED_FIFO refused; using normal scheduling");
    }
    eprintln!(
        "Threads: {} RT priority {}",
        settings.audio.threads, player.rt_priority
    );
    let stats = Arc::new(Stats::default());
    let mut connections = inputs::Connections::default();
    // BLE MIDI runs on D-Bus threads and only ever reaches the audio thread
    // through the ring buffer. Started before the audio stream so its D-Bus
    // round trips cannot delay a running callback.
    #[cfg(target_os = "linux")]
    let _ble = settings
        .midi
        .ble_enabled()
        .then(|| start_ble(ports.clone(), settings.midi.effective_ble_name()));
    #[cfg(not(target_os = "linux"))]
    if settings.midi.ble_enabled() {
        eprintln!("BLE MIDI peripheral is only supported on Linux/BlueZ");
    }
    let mut running = audio.start(player, stats.clone(), stats_interval.is_some())?;
    let mut scanned = None;
    let mut printed = Instant::now();
    let result = loop {
        if let Ok(kind) = running.failure.pop() {
            break Err(format!("audio stream ended: {kind}").into());
        }
        if priority::STOP.load(Relaxed) {
            break Ok(());
        }
        let notices = running.notices.swap(0, Relaxed);
        if notices & output::DEVICE_CHANGED != 0 {
            eprintln!("Audio output device changed");
        }
        if notices & output::RETRY_NORMAL != 0 {
            eprintln!("Audio callback refused SCHED_FIFO; using normal scheduling");
            let mut player = running.stop()?;
            player.use_normal_priority()?;
            running = audio.start(player, stats.clone(), stats_interval.is_some())?;
        } else if notices & output::REALTIME_DENIED != 0 {
            eprintln!("Audio backend reported realtime scheduling denied");
        }
        if scanned.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(2)) {
            connections.scan(
                &mut ports
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
                settings.midi.input.as_deref(),
            );
            scanned = Some(Instant::now());
        }
        if stats_interval.is_some_and(|d| printed.elapsed() >= d) {
            eprintln!("{stats}");
            printed = Instant::now();
        }
        std::thread::sleep(
            stats_interval
                .unwrap_or(Duration::from_millis(50))
                .clamp(Duration::from_millis(1), Duration::from_millis(50)),
        );
    };
    drop(remote);
    drop(running);
    if stats_interval.is_some() {
        eprintln!("{stats}");
    }
    result
}
/// Advertises BLE MIDI on BlueZ. BLE is a convenience, not a requirement: any
/// failure (no adapter, powered off, BlueZ missing) logs one warning and
/// leaves the instrument running. MIDI ports are allocated lazily per
/// connected central; if none is free, that central's packets are refused
/// (and reported by BlueZ) while the instrument keeps running.
#[cfg(target_os = "linux")]
fn start_ble(ports: Arc<Mutex<Ports>>, name: &str) -> Option<ble_bluez::Server> {
    match ble_bluez::start(ports, name) {
        Ok(server) => {
            eprintln!("BLE MIDI advertising as \"{name}\" on {}", server.adapter());
            Some(server)
        }
        Err(e) => {
            eprintln!("BLE MIDI unavailable: {e}");
            None
        }
    }
}

#[cfg(test)]
fn parameters<I: Instrument>(settings: &Settings, instrument: &I) -> Result<()> {
    parameters_with_models(settings, instrument, None)
}
fn parameters_with_models<I: Instrument>(
    settings: &Settings,
    instrument: &I,
    manager: Option<&instruments_instrument::ModelManager<I>>,
) -> Result<()> {
    let quality_cell = I::QUALITY.map(|index| &instrument.store().cells()[index]);
    let room_cell = I::ROOM.map(|index| &instrument.store().cells()[index]);
    let mut preset_has_quality = false;
    let mut preset_has_room = false;
    if let Some(preset) = &settings.preset {
        let snapshot = if let Some(key) = factory_key(&I::INFO, preset) {
            let (mut snapshot, _) =
                read_factory_preset::<I>(key).map_err(|error| error.to_string())?;
            // A factory preset changes settings, not the player's choice of model.
            snapshot.model = None;
            snapshot
        } else {
            read_preset_file::<I>(preset.as_ref())
                .map_err(|e| format!("{preset}: {e}"))?
                .0
        };
        preset_has_quality = quality_cell
            .is_some_and(|cell| snapshot.params.iter().any(|&(id, _)| id == cell.desc().id));
        preset_has_room = room_cell
            .is_some_and(|cell| snapshot.params.iter().any(|&(id, _)| id == cell.desc().id));
        // `--model` overrides the preset's model.
        let (_, warnings) = match manager.filter(|_| settings.model.is_none()) {
            Some(manager) => {
                let applied = manager.apply_snapshot(&snapshot)?;
                if let (
                    Some(id),
                    instruments_instrument::ModelSwitchStatus::Fallback { active_name, .. },
                ) = (&snapshot.model, manager.status())
                {
                    eprintln!(
                        "Missing model {} {}, using {active_name}",
                        id.name, id.version
                    );
                }
                applied
            }
            None => instrument.apply(&snapshot)?,
        };
        for warning in warnings {
            eprintln!("{warning}");
        }
    }
    if let Some(cell) = quality_cell {
        let quality = settings
            .quality
            .or_else(|| (!preset_has_quality).then(default_quality).flatten());
        if let Some(quality) = quality {
            cell.set_from_host(quality as u8 as f32);
        }
    } else if settings.quality.is_some() {
        return Err(format!("{} has no quality setting", I::INFO.name).into());
    }
    if let Some(cell) = room_cell {
        let enabled = settings.room.enabled.unwrap_or_else(|| {
            if preset_has_room {
                cell.applied_value() >= 0.5
            } else {
                !cfg!(target_arch = "aarch64")
            }
        });
        cell.set_from_host(f32::from(u8::from(enabled)));
        instrument.set_room_tail(settings.room.convolution_tail())?;
        // An explicit tail also selects the engine, over the preset's.
        if let Some(tail) = settings.room.tail {
            let ssm = tail == instruments_dsp::room::RoomTail::Ssm;
            match I::ROOM_ENGINE {
                Some(index) => {
                    instrument.store().cells()[index].set_from_host(f32::from(u8::from(ssm)))
                }
                None if ssm => return Err(format!("{} has no SSM room", I::INFO.name).into()),
                None => {}
            }
        }
    } else if settings.room.enabled.is_some() || settings.room.tail.is_some() {
        return Err(format!("{} has no room", I::INFO.name).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use instruments_standalone::settings::Quality;
    #[test]
    fn quality_overrides_factory_preset_and_reaches_worker() {
        let settings = Settings {
            preset: Some("werckmeister-iii".into()),
            quality: Some(Quality::Low),
            ..Default::default()
        };
        let piano = Piano::new().unwrap();
        parameters(&settings, &piano).unwrap();
        piano.sync_params();
        let params = piano.params();
        assert_eq!(
            params.recompute.settings().quality.level,
            instruments_piano::dsp::QualityLevel::Low
        );
    }
    #[test]
    fn quality_default_and_preset_precedence() {
        use instruments_instrument::presets::write_preset_file;
        use instruments_params::PresetMetadata;
        use instruments_piano::dsp::QualityLevel;

        let platform_default = if cfg!(target_arch = "aarch64") {
            QualityLevel::Low
        } else {
            QualityLevel::Ultra
        };

        // No preset, no explicit quality: uses platform default.
        let piano = Piano::new().unwrap();
        parameters(&Settings::default(), &piano).unwrap();
        piano.sync_params();
        assert_eq!(
            piano.params().recompute.settings().quality.level,
            platform_default
        );

        // Factory preset (omits quality): uses platform default when quality is unset.
        let settings = Settings {
            preset: Some("werckmeister-iii".into()),
            ..Default::default()
        };
        let piano = Piano::new().unwrap();
        parameters(&settings, &piano).unwrap();
        piano.sync_params();
        assert_eq!(
            piano.params().recompute.settings().quality.level,
            platform_default
        );

        let dir = env::temp_dir();
        let index = Piano::QUALITY.unwrap();
        let id = Piano::PARAMETERS.entries()[index].id;
        let mut snapshot = Piano::new().unwrap().snapshot();
        let metadata = PresetMetadata {
            name: "Quality test".into(),
            creator: String::new(),
            description: String::new(),
        };
        for (label, record, expected) in [
            ("ultra", Some((id, 0.)), QualityLevel::Ultra),
            ("medium", Some((id, 2.)), QualityLevel::Medium),
            ("without-quality", None, platform_default),
        ] {
            snapshot.params.retain(|(param_id, _)| *param_id != id);
            snapshot.params.extend(record);
            let path = dir.join(format!(
                "instruments-t028-{}-{label}.inpiano",
                std::process::id()
            ));
            write_preset_file::<Piano>(&path, &snapshot, &metadata).unwrap();
            for (override_quality, expected_level) in [
                (None, expected),
                (Some(Quality::Ultra), QualityLevel::Ultra),
                (Some(Quality::High), QualityLevel::High),
                (Some(Quality::Low), QualityLevel::Low),
            ] {
                let mut settings = Cli::parse(["--preset".into(), path.to_str().unwrap().into()])
                    .unwrap()
                    .load(None, &dir)
                    .unwrap();
                settings.quality = override_quality;
                let piano = Piano::new().unwrap();
                parameters(&settings, &piano).unwrap();
                piano.sync_params();
                assert_eq!(
                    piano.params().recompute.settings().quality.level,
                    expected_level
                );
            }
            std::fs::remove_file(path).unwrap();
        }
    }
    #[test]
    fn room_switch_precedence_for_presets() {
        use instruments_instrument::presets::write_preset_file;
        use instruments_params::PresetMetadata;

        let dir = env::temp_dir();
        let index = Piano::ROOM.unwrap();
        let id = Piano::PARAMETERS.entries()[index].id;
        let mut snapshot = Piano::new().unwrap().snapshot();
        let metadata = PresetMetadata {
            name: "Room test".into(),
            creator: String::new(),
            description: String::new(),
        };
        for (label, record, expected) in [
            ("off", Some((id, 0.)), false),
            ("on", Some((id, 1.)), true),
            ("without-room", None, !cfg!(target_arch = "aarch64")),
        ] {
            snapshot.params.retain(|(param_id, _)| *param_id != id);
            snapshot.params.extend(record);
            let path = dir.join(format!(
                "instruments-t078c-{}-{label}.inpiano",
                std::process::id()
            ));
            write_preset_file::<Piano>(&path, &snapshot, &metadata).unwrap();
            for enabled in [None, Some(true), Some(false)] {
                let mut settings = Cli::parse(["--preset".into(), path.to_str().unwrap().into()])
                    .unwrap()
                    .load(None, &dir)
                    .unwrap();
                settings.room.enabled = enabled;
                let piano = Piano::new().unwrap();
                parameters(&settings, &piano).unwrap();
                assert_eq!(
                    piano.store().cells()[index].value(),
                    f32::from(u8::from(enabled.unwrap_or(expected)))
                );
            }
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn standalone_applies_room_default_and_builds_selected_tail() {
        use instruments_dsp::{
            mic::LATENCY,
            room::{RoomSetup, RoomTail, SELECTED_SETUP},
        };
        use instruments_instrument::Engine;

        const RATE: f64 = 48_000.;
        let default_tail = Settings::default().room.effective_tail();
        for (args, enabled, tail) in [
            (vec![], !cfg!(target_arch = "aarch64"), default_tail),
            (vec!["--room=on".into()], true, default_tail),
            (vec!["--room=60db".into()], true, RoomTail::Cut60),
            (vec!["--room=ssm".into()], true, RoomTail::Ssm),
        ] {
            let settings = Cli::parse(args).unwrap().load(None, ".".as_ref()).unwrap();
            let piano = Piano::new().unwrap();
            parameters(&settings, &piano).unwrap();
            piano.sync_params();
            let mut engine = piano.engine().unwrap();
            Engine::activate(&mut engine, &piano, RATE, 128).unwrap();
            assert_eq!(engine.room_is_ssm(), Some(tail == RoomTail::Ssm));
            if tail == RoomTail::Ssm {
                assert!(matches!(engine.room_configuration(), Some((true, frames)) if frames > 0));
                continue;
            }
            let kernel = RoomSetup::parse(SELECTED_SETUP)
                .unwrap()
                .octave_wet_kernel_with_tail(RATE, tail)
                .unwrap();
            assert_eq!(
                engine.room_configuration(),
                Some((enabled, kernel.len() - LATENCY))
            );
        }
    }

    #[test]
    fn explicit_room_tail_selects_the_engine_over_the_preset() {
        let index = Piano::ROOM_ENGINE.unwrap();
        for (before, args, expected) in [
            (1., vec![], 1.),
            (1., vec!["--room=on".into()], 1.),
            (1., vec!["--room=40db".into()], 0.),
            (0., vec!["--room=ssm".into()], 1.),
        ] {
            let piano = Piano::new().unwrap();
            piano.store().cells()[index].set_from_host(before);
            let settings = Cli::parse(args).unwrap().load(None, ".".as_ref()).unwrap();
            parameters(&settings, &piano).unwrap();
            assert_eq!(piano.store().cells()[index].value(), expected);
        }
    }
}
