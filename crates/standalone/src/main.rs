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
    setup::{self, SetupHandle},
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
    let cwd = env::current_dir()?;
    let settings = cli.load(default_path().as_deref(), &cwd)?;
    let saved = Saved {
        path: cli
            .config
            .as_ref()
            .map(|p| cwd.join(p))
            .or_else(default_path),
        overridden: cli.overridden(),
    };
    match InstrumentChoice::from_id(&settings.instrument)? {
        InstrumentChoice::Piano => play::<Piano>(&settings, cli.stats, saved),
    }
}

/// Where the *Setup* page saves (T-112 D4), and what the command line chose for this run.
struct Saved {
    path: Option<std::path::PathBuf>,
    overridden: Vec<String>,
}

fn play<I: instruments_standalone::RemoteInstrument>(
    settings: &Settings,
    stats_interval: Option<Duration>,
    saved: Saved,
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
                saved,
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

#[allow(clippy::too_many_arguments)]
#[allow(clippy::result_large_err, reason = "rare, off the audio thread")]
fn run_audio<I: instruments_standalone::RemoteInstrument>(
    settings: &Settings,
    manager: Arc<instruments_instrument::ModelManager<I>>,
    paths: instruments_standalone::ModelPaths,
    web: bool,
    window: bool,
    stats_interval: Option<Duration>,
    remote_tx: std::sync::mpsc::Sender<Arc<instruments_standalone::web::Remote>>,
    saved: Saved,
) -> Result<()> {
    // What *Setup* changes while the app runs (T-112 C); `settings` is how it started.
    let mut current = settings.clone();
    let (first, candidates, selection_error) = select_audio(&settings.audio)?;
    let audio = &first;
    let rt_priority = if audio.allows_realtime() {
        current.audio.rt_priority
    } else {
        0
    };
    let (mut player, ports) = Player::with_models(
        manager,
        paths,
        audio.config.sample_rate,
        audio.frames(&current.audio),
        current.audio.threads,
        rt_priority,
    )?;
    // BLE MIDI allocates its input ports lazily from the D-Bus threads, so
    // the ports travel behind the same Arc<Mutex> the main loop scans with.
    // The audio thread never touches the mutex.
    let ports = Arc::new(Mutex::new(ports));
    player.set_transpose(current.midi.transpose);
    use instruments_standalone::web::Remote;
    let mut remote = web
        .then(|| {
            Remote::start(&current.web, true, &player, ports.clone())
                .map_err(|e| eprintln!("Web remote unavailable: {e}"))
                .ok()
        })
        .flatten();
    // The window talks to the remote's runtime even without the web server.
    if window && remote.is_none() {
        remote = Some(Remote::start(&current.web, false, &player, ports.clone())?);
    }
    let remote = remote.map(Arc::new);
    let (setup_handle, setup_requests) = SetupHandle::new();
    if let Some(remote) = &remote {
        remote.set_setup(setup_handle);
        if window {
            let _ = remote_tx.send(remote.clone());
        }
    }
    if cfg!(target_os = "linux") && player.rt_priority != rt_priority {
        eprintln!("SCHED_FIFO refused; using normal scheduling");
    }
    eprintln!(
        "Threads: {} RT priority {}",
        current.audio.threads, player.rt_priority
    );
    let stats = Arc::new(Stats::default());
    let mut connections = inputs::Connections::default();
    // BLE MIDI runs on D-Bus threads and only ever reaches the audio thread
    // through the ring buffer. Started before the audio stream so its D-Bus
    // round trips cannot delay a running callback.
    #[cfg(target_os = "linux")]
    let mut ble = current
        .midi
        .ble_enabled()
        .then(|| start_ble(ports.clone(), current.midi.effective_ble_name()))
        .flatten();
    #[cfg(not(target_os = "linux"))]
    if current.midi.ble_enabled() {
        eprintln!("BLE MIDI peripheral is only supported on Linux/BlueZ");
    }
    let (mut audio, mut running) = try_audio_candidates(
        std::iter::once((Ok(first), false)).chain(candidates.map(|candidate| (candidate, true))),
        player,
        |(candidate, reconfigure), player| {
            start_candidate(
                candidate,
                player,
                &settings.audio,
                &stats,
                stats_interval.is_some(),
                reconfigure,
            )
        },
    )
    .map_err(|(error, _)| selection_error.unwrap_or(error))?;
    let mut scanned = None;
    let mut printed = Instant::now();
    let mut setup_error: Option<String> = None;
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
        // *Setup* (T-112 C): changes happen here, off the audio thread.
        while let Ok(request) = setup_requests.try_recv() {
            let reply = match request {
                setup::Request::Get(reply) => reply,
                setup::Request::Set(base, choice, reply) => {
                    let choice = setup::merge(&setup::choice(&current), &base, &choice);
                    setup_error = None;
                    let mut next = current.clone();
                    match setup::apply(&mut next, &choice) {
                        Err(error) => setup_error = Some(error),
                        Ok(()) => {
                            if audio_changed(&current.audio, &next.audio) {
                                match switch_audio(
                                    &audio,
                                    &next.audio,
                                    &current.audio,
                                    running,
                                    &stats,
                                    stats_interval.is_some(),
                                ) {
                                    Ok((new_audio, new_running)) => {
                                        audio = new_audio;
                                        running = new_running;
                                    }
                                    Err((error, old_running)) => {
                                        running = old_running?;
                                        eprintln!("Audio setup unchanged: {error}");
                                        setup_error = Some(error);
                                        // The old audio choices stay; the rest may change.
                                        next.audio = current.audio.clone();
                                    }
                                }
                            }
                            if next.midi.input != current.midi.input {
                                connections.clear();
                                scanned = None;
                            }
                            #[cfg(target_os = "linux")]
                            if next.midi.ble_enabled() != current.midi.ble_enabled()
                                || next.midi.effective_ble_name()
                                    != current.midi.effective_ble_name()
                            {
                                drop(ble.take());
                                ble = next
                                    .midi
                                    .ble_enabled()
                                    .then(|| {
                                        start_ble(ports.clone(), next.midi.effective_ble_name())
                                    })
                                    .flatten();
                            }
                            let before = setup::choice(&current);
                            current = next;
                            if let Some(path) = &saved.path
                                && let Err(error) = setup::saved(path).and_then(|file| {
                                    let save =
                                        setup::to_save(&file, &before, &setup::choice(&current));
                                    setup::save(path, &save).map_err(|e| e.to_string())
                                })
                            {
                                let error = format!("{}: {error}", path.display());
                                eprintln!("Setup not saved: {error}");
                                setup_error.get_or_insert(error);
                            }
                        }
                    }
                    reply
                }
            };
            if scanned.is_none() {
                connections.scan(
                    &mut ports
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                    current.midi.input.as_deref(),
                );
                scanned = Some(Instant::now());
            }
            let _ = reply.send(setup_state(
                &current,
                &audio,
                &connections,
                &saved,
                setup_error.clone(),
            ));
        }
        if scanned.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(2)) {
            connections.scan(
                &mut ports
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
                current.midi.input.as_deref(),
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

/// Do the audio choices differ, so that the stream must be rebuilt.
fn audio_changed(
    a: &instruments_standalone::settings::Audio,
    b: &instruments_standalone::settings::Audio,
) -> bool {
    (a.system, &a.device, a.rate, a.buffer, a.rt_priority)
        != (b.system, &b.device, b.rate, b.buffer, b.rt_priority)
}

type Switched<I> = SwitchResult<output::Output, output::Running<I>>;

type AudioError = Box<dyn std::error::Error>;
type Selected<C> = (output::Output, C, Option<AudioError>);
type Attempt<T, P> = std::result::Result<T, (AudioError, Option<P>)>;
type SwitchResult<O, R> = std::result::Result<(O, R), (String, Result<R>)>;

fn select_audio(
    audio: &instruments_standalone::settings::Audio,
) -> Result<Selected<impl Iterator<Item = Result<output::Output>> + '_>> {
    let mut candidates = output::Output::candidates(audio)?;
    let mut first_error = None;
    for candidate in candidates.by_ref() {
        match candidate {
            Ok(output) => return Ok((output, candidates, first_error)),
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    Err(first_error.unwrap_or_else(|| "no audio system".into()))
}

fn try_audio_candidates<C, P, T>(
    candidates: impl IntoIterator<Item = C>,
    mut player: P,
    mut start: impl FnMut(C, P) -> Attempt<T, P>,
) -> Attempt<T, P> {
    let mut first_error = None;
    for candidate in candidates {
        match start(candidate, player) {
            Ok(started) => return Ok(started),
            Err((error, returned)) => {
                first_error.get_or_insert(error);
                match returned {
                    Some(returned) => player = returned,
                    None => return Err((first_error.unwrap(), None)),
                }
            }
        }
    }
    Err((
        first_error.unwrap_or_else(|| "no audio system".into()),
        Some(player),
    ))
}

#[allow(clippy::result_large_err, reason = "rare, off the audio thread")]
fn start_candidate<I: instruments_standalone::RemoteInstrument>(
    candidate: Result<output::Output>,
    player: Player<I>,
    audio: &instruments_standalone::settings::Audio,
    stats: &Arc<Stats>,
    measure: bool,
    reconfigure: bool,
) -> Attempt<(output::Output, output::Running<I>), Player<I>> {
    let output = match candidate {
        Ok(output) => output,
        Err(error) => return Err((error, Some(player))),
    };
    let player = if reconfigure {
        reconfigure_for(&output, audio, player).map_err(|(error, player)| (error, Some(player)))?
    } else {
        player
    };
    let running = output
        .start(player, stats.clone(), measure)
        .map_err(|failure| (failure.error, failure.player))?;
    eprintln!("Audio system: {}", output.system.label());
    Ok((output, running))
}

#[allow(clippy::result_large_err, reason = "rare, off the audio thread")]
fn reconfigure_for<I: instruments_standalone::RemoteInstrument>(
    output: &output::Output,
    audio: &instruments_standalone::settings::Audio,
    player: Player<I>,
) -> std::result::Result<Player<I>, (AudioError, Player<I>)> {
    let priority = if output.allows_realtime() {
        audio.rt_priority
    } else {
        0
    };
    player.reconfigure(
        output.config.sample_rate,
        output.frames(audio),
        audio.threads,
        priority,
    )
}

fn switch_with_retry<S, P, O, R>(
    mut select: impl FnMut() -> Result<S>,
    stop: impl FnOnce() -> Result<P>,
    start: impl FnOnce(S, P) -> Attempt<(O, R), P>,
    restore: impl FnOnce(P) -> Result<R>,
) -> SwitchResult<O, R> {
    let selected = select();
    let player = stop().map_err(|error| (error.to_string(), Err(error)))?;
    let selected = match selected.or_else(|_| select()) {
        Ok(selected) => selected,
        Err(error) => return Err((error.to_string(), restore(player))),
    };
    match start(selected, player) {
        Ok(started) => Ok(started),
        Err((error, Some(player))) => Err((error.to_string(), restore(player))),
        Err((error, None)) => Err((
            error.to_string(),
            Err(format!("the audio backend kept the player: {error}").into()),
        )),
    }
}

/// Moves the player to the chosen output, restoring the old stream on a recoverable failure.
#[allow(clippy::result_large_err, reason = "rare, off the audio thread")]
fn switch_audio<I: instruments_standalone::RemoteInstrument>(
    old: &output::Output,
    next: &instruments_standalone::settings::Audio,
    previous: &instruments_standalone::settings::Audio,
    running: output::Running<I>,
    stats: &Arc<Stats>,
    measure: bool,
) -> Switched<I> {
    switch_with_retry(
        || select_audio(next),
        || running.stop(),
        |(first, candidates, selection_error), player| {
            try_audio_candidates(
                std::iter::once(Ok(first)).chain(candidates),
                player,
                |candidate, player| start_candidate(candidate, player, next, stats, measure, true),
            )
            .map_err(|(error, player)| (selection_error.unwrap_or(error), player))
        },
        |player| {
            // A failed reconfigure hands back the player as it was: play that.
            let player = match reconfigure_for(old, previous, player) {
                Ok(player) | Err((_, player)) => player,
            };
            old.start(player, stats.clone(), measure)
                .map_err(Into::into)
        },
    )
}

/// The *Setup* page's state.
fn setup_state(
    current: &Settings,
    audio: &output::Output,
    connections: &inputs::Connections,
    saved: &Saved,
    error: Option<String>,
) -> instruments_remote_protocol::setup::SetupWire {
    use instruments_remote_protocol::setup::{AudioSystemWire, SetupWire};
    use instruments_standalone::settings::AudioSystem;
    SetupWire {
        systems: AudioSystem::ALL
            .into_iter()
            .filter(|s| s.compiled())
            .map(|system| AudioSystemWire {
                key: system.key().into(),
                label: system.label().into(),
                running: output::running(system),
                devices: output::devices(system),
            })
            .collect(),
        midi_ports: inputs::port_names(),
        choice: setup::choice(current),
        playing: Some(audio.describe()),
        midi_connected: connections.names(),
        ble_available: cfg!(target_os = "linux"),
        overridden: saved.overridden.clone(),
        saved: saved.path.is_some(),
        error,
    }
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

#[cfg(test)]
mod audio_setup_regressions {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn tries_next_audio_candidate_when_start_returns_player() {
        let started = try_audio_candidates([1, 2], "player", |candidate, player| {
            assert_eq!(player, "player");
            if candidate == 1 {
                Err(("first start failed".into(), Some(player)))
            } else {
                Ok(candidate)
            }
        })
        .unwrap();
        assert_eq!(started, 2);
    }

    #[test]
    fn failed_audio_candidates_return_first_error_and_player() {
        let mut attempts = Vec::new();
        let (error, player) = try_audio_candidates([1, 2], "player", |candidate, player| {
            attempts.push(candidate);
            Err::<(), _>((format!("failed {candidate}").into(), Some(player)))
        })
        .unwrap_err();
        assert_eq!(attempts, [1, 2]);
        assert_eq!(error.to_string(), "failed 1");
        assert_eq!(player, Some("player"));
    }

    #[test]
    fn busy_output_can_be_selected_after_stop() {
        let playing = Cell::new(true);
        let attempts = Cell::new(0);
        let result = switch_with_retry(
            || {
                attempts.set(attempts.get() + 1);
                if playing.get() {
                    Err("busy".into())
                } else {
                    Ok("output")
                }
            },
            || {
                assert!(playing.replace(false));
                Ok("player")
            },
            |output, player| {
                assert_eq!(player, "player");
                Ok((output, "new stream"))
            },
            |_| panic!("unexpected restore"),
        );
        let (output, stream) = result.unwrap();
        assert_eq!((output, stream), ("output", "new stream"));
        assert_eq!(attempts.get(), 2);
    }

    #[test]
    fn failed_selection_after_stop_restores_previous_output() {
        let playing = Cell::new(true);
        let attempts = Cell::new(0);
        let result: SwitchResult<(), &str> = switch_with_retry(
            || {
                attempts.set(attempts.get() + 1);
                Err::<(), _>(if playing.get() { "busy" } else { "unavailable" }.into())
            },
            || {
                assert!(playing.replace(false));
                Ok("player")
            },
            |_, _| panic!("unexpected start"),
            |player| {
                assert_eq!(player, "player");
                assert!(!playing.replace(true));
                Ok("old stream")
            },
        );
        let (error, restored) = result.unwrap_err();
        assert_eq!(error, "unavailable");
        assert_eq!(restored.unwrap(), "old stream");
        assert!(playing.get());
        assert_eq!(attempts.get(), 2);
    }
}
