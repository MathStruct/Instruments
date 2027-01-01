#![deny(unsafe_code)]
mod inputs;
mod output;
use instruments_combo_organ::instrument::{DrawbarCombo, TabCombo};
use instruments_electric_piano::ElectricPiano;
use instruments_instrument::{
    Instrument,
    presets::{factory_key, read_factory_preset, read_preset_file, settle_factory_model},
};
use instruments_piano::Piano;
use instruments_pipe_organ::PipeOrgan;
#[cfg(target_os = "linux")]
use instruments_standalone::ble_bluez;
use instruments_standalone::{
    InstrumentChoice, Player, Ports, priority,
    settings::{Action, Cli, Settings, default_path, default_quality, headless},
    setup::{self, SetupHandle},
    stats::Stats,
};
use instruments_tonewheel_organ::Tonewheel;
use std::{
    env,
    process::ExitCode,
    sync::{Arc, Mutex, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str =
    "Usage: instruments-standalone [--instrument ID] [--config FILE]
       [--audio-system auto|pipewire|pulseaudio|jack|alsa] [--device TEXT] [--rate HZ] [--buffer FRAMES]
       [--threads N] [--rt-priority N] [--midi TEXT] [--ble-midi on|off] [--ble-name TEXT]
       [--gui auto|on|off] [--web auto|on|off] [--port N] [--web-bind ADDR:PORT] [--web-dir DIR] [--pairing-code CODE]
       [--preset KEY|FILE] [--model DIR] [--models-dir DIR]
       [--quality ultra|high|medium|low] [--room off|on|full|60db|40db|ssm] [--stats SECONDS]
       [--list] [--help] [--version]

Instruments: piano, pipe-organ, tonewheel-organ, drawbar-combo-organ, tab-combo-organ,
             electric-piano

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
        InstrumentChoice::PipeOrgan => play::<PipeOrgan>(&settings, cli.stats, saved),
        InstrumentChoice::Tonewheel => play::<Tonewheel>(&settings, cli.stats, saved),
        InstrumentChoice::DrawbarCombo => play::<DrawbarCombo>(&settings, cli.stats, saved),
        InstrumentChoice::TabCombo => play::<TabCombo>(&settings, cli.stats, saved),
        InstrumentChoice::ElectricPiano => play::<ElectricPiano>(&settings, cli.stats, saved),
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
        // The player moves by value through the audio setup: about 2 MB of stack in debug
        // builds, the default limit of a thread.
        let audio = std::thread::Builder::new().stack_size(8 << 20);
        let audio = audio.spawn_scoped(scope, || {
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
        })?;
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
    let SelectedAudio {
        first,
        rest: candidates,
        multi,
        ..
    } = match select_audio(&settings.audio, true) {
        Ok(selected) => selected,
        Err(_) if priority::STOP.load(Relaxed) => return Ok(()),
        Err(error) => return Err(error),
    };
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
    let (mut audio, running) = match try_audio_candidates(
        std::iter::once((first.system, Ok(first), false))
            .chain(candidates.map(|(system, candidate)| (system, candidate, true))),
        player,
        || priority::STOP.load(Relaxed),
        |(system, candidate, reconfigure), player| {
            start_candidate(
                system,
                candidate,
                player,
                &settings.audio,
                &stats,
                stats_interval.is_some(),
                reconfigure,
                multi,
            )
        },
    ) {
        Ok(started) => started,
        Err(_) if priority::STOP.load(Relaxed) => return Ok(()),
        Err((error, _)) => return Err(error),
    };
    let mut running = Some(running);
    let mut scanned = None;
    let mut printed = Instant::now();
    let mut setup_error: Option<String> = None;
    #[cfg(target_os = "linux")]
    let mut keeper: Option<instruments_standalone::rtkit::Keeper> = None;
    let result = 'main: loop {
        if priority::STOP.load(Relaxed) {
            break Ok(());
        }
        let active = running.as_mut().expect("audio stream running in loop");
        if let Ok(kind) = active.failure.pop() {
            break Err(format!("audio stream ended: {kind}").into());
        }
        let notices = active.notices.swap(0, Relaxed);
        if notices & output::DEVICE_CHANGED != 0 {
            eprintln!("Audio output device changed");
        }
        if notices & output::RETRY_NORMAL != 0 {
            eprintln!("Audio callback refused SCHED_FIFO; using normal scheduling");
            let mut player = match running.take().unwrap().stop() {
                Ok(player) => player,
                Err(_) if priority::STOP.load(Relaxed) => break Ok(()),
                Err(error) => break Err(error),
            };
            if let Err(error) = player.use_normal_priority() {
                break Err(error.into());
            }
            match restart_with_retry(
                player,
                || priority::STOP.load(Relaxed),
                |player| {
                    audio
                        .start(player, stats.clone(), stats_interval.is_some())
                        .map_err(|failure| (failure.error, failure.player))
                },
                || std::thread::sleep(Duration::from_millis(50)),
            ) {
                Ok(restarted) => running = Some(restarted),
                Err(_) if priority::STOP.load(Relaxed) => break Ok(()),
                Err(error) => break Err(error),
            }
        } else if notices & output::REALTIME_DENIED != 0 {
            eprintln!("Audio backend reported realtime scheduling denied");
        }
        // Where SCHED_FIFO is not ours to take, RealtimeKit grants it (T-142): to the
        // callback's thread and the DSP workers, also those of a new stream or model.
        #[cfg(target_os = "linux")]
        {
            let wanted = if audio.allows_realtime() {
                current.audio.rt_priority
            } else {
                0
            };
            if keeper.is_none() && wanted > 0 {
                match instruments_standalone::rtkit::Keeper::start() {
                    Ok(started) => keeper = Some(started),
                    Err(error) => break Err(error.into()),
                }
            }
            if let Some(keeper) = &keeper {
                let thread = running.as_ref().map_or(0, |r| r.thread.load(Relaxed));
                keeper.watch(thread, wanted);
            }
        }
        // *Setup* (T-112 C): changes happen here, off the audio thread.
        while let Ok(request) = setup_requests.try_recv() {
            if priority::STOP.load(Relaxed) {
                break 'main Ok(());
            }
            let reply = match request {
                setup::Request::Get(reply) => reply,
                setup::Request::Set(base, choice, reply) => {
                    setup_error = None;
                    let mut next = current.clone();
                    match setup::merge(&setup::choice(&current), &base, &choice)
                        .and_then(|choice| setup::apply(&mut next, &choice))
                    {
                        Err(error) => setup_error = Some(error),
                        Ok(()) => {
                            if audio_changed(&current.audio, &next.audio) {
                                match switch_audio(
                                    &audio,
                                    &next.audio,
                                    &current.audio,
                                    running.take().unwrap(),
                                    &stats,
                                    stats_interval.is_some(),
                                ) {
                                    Ok((new_audio, new_running)) => {
                                        audio = new_audio;
                                        running = Some(new_running);
                                        if priority::STOP.load(Relaxed) {
                                            break 'main Ok(());
                                        }
                                    }
                                    Err((error, old_running)) => {
                                        if priority::STOP.load(Relaxed) {
                                            break 'main Ok(());
                                        }
                                        running = Some(match old_running {
                                            Ok(restored) => restored,
                                            Err(restore_error) => break 'main Err(restore_error),
                                        });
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
                            let after = setup::choice(&current);
                            if after != before
                                && let Some(path) = &saved.path
                                && let Err(error) = setup::saved(path).and_then(|file| {
                                    let save = setup::to_save(&file, &before, &after);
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
type Attempt<T, P> = std::result::Result<T, (AudioError, Option<P>)>;
type SwitchResult<O, R> = std::result::Result<(O, R), (String, Result<R>)>;

struct SelectedAudio<O, C> {
    first: O,
    rest: C,
    multi: bool,
    skipped_earlier: bool,
}

fn format_system_error(
    system: instruments_standalone::settings::AudioSystem,
    error: &dyn std::error::Error,
) -> String {
    let text = error.to_string();
    let prefix = format!("{}: ", system.label());
    if text.starts_with(&prefix) {
        text
    } else {
        format!("{prefix}{text}")
    }
}

fn select_first_candidate<O, C>(
    mut candidates: C,
    multi: bool,
    log_failures: bool,
    stop: impl Fn() -> bool,
) -> Result<SelectedAudio<O, C>>
where
    C: Iterator<Item = (instruments_standalone::settings::AudioSystem, Result<O>)>,
{
    let mut first_error = None;
    let mut skipped_earlier = false;
    loop {
        if stop() {
            return Err(first_error.unwrap_or_else(|| "audio startup cancelled".into()));
        }
        let Some((system, candidate)) = candidates.next() else {
            break;
        };
        if stop() {
            return Err(first_error.unwrap_or_else(|| "audio startup cancelled".into()));
        }
        match candidate {
            Ok(output) => {
                return Ok(SelectedAudio {
                    first: output,
                    rest: candidates,
                    multi,
                    skipped_earlier,
                });
            }
            Err(error) => {
                skipped_earlier = true;
                let message = if multi {
                    format_system_error(system, error.as_ref())
                } else {
                    error.to_string()
                };
                if multi && log_failures {
                    eprintln!("{message}");
                }
                first_error.get_or_insert_with(|| message.into());
            }
        }
    }
    Err(first_error.unwrap_or_else(|| "no audio system".into()))
}

fn select_audio(
    audio: &instruments_standalone::settings::Audio,
    log_failures: bool,
) -> Result<
    SelectedAudio<
        output::Output,
        impl Iterator<
            Item = (
                instruments_standalone::settings::AudioSystem,
                Result<output::Output>,
            ),
        > + '_,
    >,
> {
    let candidates = output::Output::candidates(audio)?;
    let multi = candidates.multi;
    select_first_candidate(candidates, multi, log_failures, || {
        priority::STOP.load(Relaxed)
    })
}

fn try_audio_candidates<C, P, T>(
    candidates: impl IntoIterator<Item = C>,
    mut player: P,
    stop: impl Fn() -> bool,
    mut start: impl FnMut(C, P) -> Attempt<T, P>,
) -> Attempt<T, P> {
    let mut candidates = candidates.into_iter();
    let mut first_error = None;
    loop {
        if stop() {
            return Err((
                first_error.unwrap_or_else(|| "audio startup cancelled".into()),
                Some(player),
            ));
        }
        let Some(candidate) = candidates.next() else {
            break;
        };
        if stop() {
            return Err((
                first_error.unwrap_or_else(|| "audio startup cancelled".into()),
                Some(player),
            ));
        }
        match start(candidate, player) {
            Ok(started) => return Ok(started),
            Err((error, returned)) => match returned {
                Some(returned) => {
                    first_error.get_or_insert(error);
                    player = returned;
                }
                // Report the backend that actually kept the player.
                None => return Err((error, None)),
            },
        }
    }
    Err((
        first_error.unwrap_or_else(|| "no audio system".into()),
        Some(player),
    ))
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::result_large_err, reason = "rare, off the audio thread")]
fn start_candidate<I: instruments_standalone::RemoteInstrument>(
    system: instruments_standalone::settings::AudioSystem,
    candidate: Result<output::Output>,
    player: Player<I>,
    audio: &instruments_standalone::settings::Audio,
    stats: &Arc<Stats>,
    measure: bool,
    reconfigure: bool,
    multi: bool,
) -> Attempt<(output::Output, output::Running<I>), Player<I>> {
    let report = |error: AudioError| -> AudioError {
        if multi {
            let message = format_system_error(system, error.as_ref());
            eprintln!("{message}");
            message.into()
        } else {
            error
        }
    };
    let output = match candidate {
        Ok(output) => output,
        Err(error) => return Err((report(error), Some(player))),
    };
    let player = if reconfigure {
        reconfigure_for(&output, audio, player)
            .map_err(|(error, player)| (report(error), Some(player)))?
    } else {
        player
    };
    let running = output
        .start(player, stats.clone(), measure)
        .map_err(|failure| (report(failure.error), failure.player))?;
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

fn restore_output<P, R>(
    player: P,
    reconfigure: impl FnOnce(P) -> std::result::Result<P, (AudioError, P)>,
    start: impl FnOnce(P) -> Result<R>,
) -> Result<R> {
    // A failed reconfigure hands back the player as it was: play that.
    let player = match reconfigure(player) {
        Ok(player) | Err((_, player)) => player,
    };
    start(player)
}

fn restart_with_retry<P, R>(
    player: P,
    stop: impl Fn() -> bool,
    mut start: impl FnMut(P) -> Attempt<R, P>,
    mut on_retry: impl FnMut(),
) -> Result<R> {
    if stop() {
        return Err("audio restart cancelled".into());
    }
    match start(player) {
        Ok(running) => Ok(running),
        Err((_, Some(returned))) if !stop() => {
            on_retry();
            if stop() {
                return Err("audio restart cancelled".into());
            }
            start(returned).map_err(|(retry_error, _)| retry_error)
        }
        Err((error, _)) => Err(error),
    }
}

#[allow(clippy::too_many_arguments)]
fn switch_with_retry<S, P, O, R>(
    running: R,
    validate: impl FnOnce() -> Result<()>,
    mut select: impl FnMut(bool) -> Result<S>,
    needs_retry_after_stop: impl Fn(&S) -> bool,
    stop_flag: impl Fn() -> bool,
    stop_stream: impl FnOnce(R) -> Result<P>,
    start: impl FnOnce(S, P) -> Attempt<(O, R), P>,
    restore: impl FnOnce(P) -> Result<R>,
) -> SwitchResult<O, R> {
    if let Err(error) = validate() {
        return Err((error.to_string(), Ok(running)));
    }
    let selected = select(false);
    if stop_flag() {
        return Err((
            "audio switch cancelled".into(),
            Err("audio switch cancelled".into()),
        ));
    }
    let player = stop_stream(running).map_err(|error| (error.to_string(), Err(error)))?;
    if stop_flag() {
        return Err((
            "audio switch cancelled".into(),
            Err("audio switch cancelled".into()),
        ));
    }
    let selected = match selected {
        Ok(selected) if !needs_retry_after_stop(&selected) => Ok(selected),
        Ok(stale) => {
            drop(stale);
            select(true)
        }
        Err(_) => select(true),
    };
    let selected = match selected {
        Ok(selected) => selected,
        Err(error) => {
            let restored = if stop_flag() {
                Err("audio switch cancelled".into())
            } else {
                restore(player)
            };
            return Err((error.to_string(), restored));
        }
    };
    match start(selected, player) {
        Ok(started) => Ok(started),
        Err((error, Some(player))) => {
            let restored = if stop_flag() {
                Err("audio switch cancelled".into())
            } else {
                restore(player)
            };
            Err((error.to_string(), restored))
        }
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
        running,
        || {
            instruments_standalone::settings::audio_systems(next.system, output::running)
                .map(|_| ())
                .map_err(Into::into)
        },
        |log_failures| select_audio(next, log_failures),
        |selected| selected.skipped_earlier,
        || priority::STOP.load(Relaxed),
        |running| running.stop(),
        |SelectedAudio {
             first, rest, multi, ..
         },
         player| {
            try_audio_candidates(
                std::iter::once((first.system, Ok(first))).chain(rest),
                player,
                || priority::STOP.load(Relaxed),
                |(system, candidate), player| {
                    start_candidate(system, candidate, player, next, stats, measure, true, multi)
                },
            )
        },
        |player| {
            restore_output(
                player,
                |player| reconfigure_for(old, previous, player),
                |player| {
                    old.start(player, stats.clone(), measure)
                        .map_err(Into::into)
                },
            )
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
            settle_factory_model::<I>(&mut snapshot);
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
        settings.room.set_tail(instrument)?;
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
    use instruments_standalone::settings::AudioSystem;
    use std::cell::Cell;

    #[test]
    fn tries_next_audio_candidate_when_start_returns_player() {
        let started = try_audio_candidates(
            [1, 2],
            "player",
            || false,
            |candidate, player| {
                assert_eq!(player, "player");
                if candidate == 1 {
                    Err(("first start failed".into(), Some(player)))
                } else {
                    Ok(candidate)
                }
            },
        )
        .unwrap();
        assert_eq!(started, 2);
    }

    #[test]
    fn failed_audio_candidates_return_first_error_and_player() {
        let mut attempts = Vec::new();
        let (error, player) = try_audio_candidates(
            [1, 2],
            "player",
            || false,
            |candidate, player| {
                attempts.push(candidate);
                Err::<(), _>((format!("failed {candidate}").into(), Some(player)))
            },
        )
        .unwrap_err();
        assert_eq!(attempts, [1, 2]);
        assert_eq!(error.to_string(), "failed 1");
        assert_eq!(player, Some("player"));
    }

    #[test]
    fn candidate_fallback_stops_before_advancing_lazy_iterator() {
        let yielded = Cell::new(0);
        let attempts = std::cell::RefCell::new(Vec::new());
        let stopped = Cell::new(false);
        let lazy = std::iter::from_fn(|| {
            let n = yielded.get() + 1;
            yielded.set(n);
            (n <= 3).then_some(n)
        });
        let (error, player) = try_audio_candidates(
            lazy,
            "player",
            || stopped.get(),
            |candidate, player| {
                attempts.borrow_mut().push(candidate);
                stopped.set(true);
                Err::<(), _>((format!("failed {candidate}").into(), Some(player)))
            },
        )
        .unwrap_err();
        // Stopped after candidate 1: lazy iterator must NOT be polled for candidate 2.
        assert_eq!(yielded.get(), 1);
        assert_eq!(*attempts.borrow(), [1]);
        assert_eq!(error.to_string(), "failed 1");
        assert_eq!(player, Some("player"));
    }

    #[test]
    fn candidate_fallback_does_not_start_when_stopped_during_lazy_next() {
        let stopped = Cell::new(false);
        let lazy = std::iter::from_fn(|| {
            stopped.set(true);
            Some(1)
        });
        let (error, player) = try_audio_candidates(
            lazy,
            "player",
            || stopped.get(),
            |_, _| -> Attempt<(), _> { panic!("start must not run when stopped during next()") },
        )
        .unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert_eq!(player, Some("player"));
    }

    #[test]
    fn candidate_fallback_reports_the_backend_that_kept_the_player() {
        let (error, player) = try_audio_candidates(
            [1, 2],
            "player",
            || false,
            |candidate, player| {
                if candidate == 1 {
                    Err::<(), _>(("PipeWire: failed cleanly".into(), Some(player)))
                } else {
                    Err(("JACK: hung and kept player".into(), None))
                }
            },
        )
        .unwrap_err();
        assert_eq!(error.to_string(), "JACK: hung and kept player");
        assert_eq!(player, None);
    }

    #[test]
    fn select_first_candidate_tracks_skipped_systems_and_prefers_start_error() {
        let yielded = Cell::new(0);
        let systems = [
            (AudioSystem::PipeWire, Err("daemon not running".into())),
            (AudioSystem::Alsa, Ok("alsa-out")),
            (AudioSystem::PulseAudio, Ok("pulse-out")),
        ];
        let mut iter = systems
            .into_iter()
            .inspect(|_| yielded.set(yielded.get() + 1));
        let selected = select_first_candidate(&mut iter, true, false, || false).unwrap();
        assert_eq!(selected.first, "alsa-out");
        assert!(selected.skipped_earlier);
        // Stopped at the first matching system without enumerating later ones.
        assert_eq!(yielded.get(), 2);

        // If the selected system fails to start and later systems also fail,
        // the start error wins over the earlier PipeWire selection error.
        let (error, player) = try_audio_candidates(
            std::iter::once((AudioSystem::Alsa, Ok(selected.first))).chain(selected.rest),
            "player",
            || false,
            |(system, candidate), player| match candidate {
                Ok(_) => {
                    let start_error: AudioError = "rate refused".into();
                    Err::<(), _>((
                        format_system_error(system, start_error.as_ref()).into(),
                        Some(player),
                    ))
                }
                Err(e) => Err((e, Some(player))),
            },
        )
        .unwrap_err();
        assert_eq!(error.to_string(), "ALSA: rate refused");
        assert_eq!(player, Some("player"));
    }

    #[test]
    fn select_first_candidate_aborts_before_polling_lazy_iterator_when_stopped() {
        let yielded = Cell::new(0);
        let stopped = Cell::new(false);
        let lazy = std::iter::from_fn(|| {
            let n = yielded.get() + 1;
            yielded.set(n);
            stopped.set(true);
            Some((AudioSystem::PipeWire, Err::<&str, _>("unavailable".into())))
        });
        let err = select_first_candidate(lazy, true, false, || stopped.get())
            .err()
            .unwrap();
        assert_eq!(yielded.get(), 1);
        assert!(err.to_string().contains("cancelled"), "{err}");
    }

    #[test]
    fn format_system_error_prefixes_once() {
        let plain: AudioError = "device busy".into();
        assert_eq!(
            format_system_error(AudioSystem::Alsa, plain.as_ref()),
            "ALSA: device busy"
        );
        let prefixed: AudioError = "PipeWire: daemon unavailable".into();
        assert_eq!(
            format_system_error(AudioSystem::PipeWire, prefixed.as_ref()),
            "PipeWire: daemon unavailable"
        );
    }

    #[test]
    fn uncompiled_system_is_rejected_before_stopping_the_stream() {
        let uncompiled = if cfg!(target_os = "linux") {
            AudioSystem::Native
        } else {
            AudioSystem::Alsa
        };
        let result: SwitchResult<&str, &str> = switch_with_retry(
            "running stream",
            || {
                instruments_standalone::settings::audio_systems(Some(uncompiled), |_| true)
                    .map(|_| ())
                    .map_err(Into::into)
            },
            |_| panic!("select must not run for an uncompiled system"),
            |_: &(&str, bool)| false,
            || false,
            |_| panic!("stop must not run for an uncompiled system"),
            |_, _: ()| panic!("start must not run for an uncompiled system"),
            |_| panic!("restore must not run for an uncompiled system"),
        );
        let (error, kept) = result.unwrap_err();
        assert!(error.contains("not in this build"), "{error}");
        assert_eq!(kept.unwrap(), "running stream");
    }

    #[test]
    fn busy_output_can_be_selected_after_stop() {
        let playing = Cell::new(true);
        let attempts = Cell::new(0);
        let result = switch_with_retry(
            "running stream",
            || Ok(()),
            |_| {
                attempts.set(attempts.get() + 1);
                if playing.get() {
                    Err("busy".into())
                } else {
                    Ok(("output", false))
                }
            },
            |&(_, skipped)| skipped,
            || false,
            |stream| {
                assert_eq!(stream, "running stream");
                assert!(playing.replace(false));
                Ok("player")
            },
            |(output, _), player| {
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
    fn preferred_system_blocked_while_playing_is_retried_after_stop() {
        let playing = Cell::new(true);
        let log_flags = std::cell::RefCell::new(Vec::new());
        let dropped_stale = Cell::new(false);
        struct Guard<'a>(&'a str, &'a Cell<bool>);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.1.set(true);
            }
        }
        let result = switch_with_retry(
            "running stream",
            || Ok(()),
            |log_failures| {
                log_flags.borrow_mut().push(log_failures);
                if playing.get() {
                    // Preferred system failed selection while playing; fell back to ALSA.
                    Ok((Guard("alsa", &dropped_stale), true))
                } else {
                    // Pre-stop selection must be dropped before post-stop retry runs.
                    assert!(dropped_stale.get());
                    Ok((Guard("pipewire", &dropped_stale), false))
                }
            },
            |&(_, skipped)| skipped,
            || false,
            |_| {
                assert!(playing.replace(false));
                Ok("player")
            },
            |(guard, _), player| {
                assert_eq!(player, "player");
                Ok((guard.0, "new stream"))
            },
            |_| panic!("unexpected restore"),
        );
        let (output, stream) = result.unwrap();
        assert_eq!((output, stream), ("pipewire", "new stream"));
        assert_eq!(*log_flags.borrow(), [false, true]);
    }

    #[test]
    fn failed_selection_after_stop_restores_previous_output() {
        let playing = Cell::new(true);
        let attempts = Cell::new(0);
        let result: SwitchResult<(), &str> = switch_with_retry(
            "running stream",
            || Ok(()),
            |_| {
                attempts.set(attempts.get() + 1);
                Err::<((), bool), _>(if playing.get() { "busy" } else { "unavailable" }.into())
            },
            |&(_, skipped)| skipped,
            || false,
            |_| {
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

    #[test]
    fn switch_aborts_before_stop_stream_when_stopped_during_selection() {
        let stopped = Cell::new(false);
        let result: SwitchResult<&str, &str> = switch_with_retry(
            "running stream",
            || Ok(()),
            |_| {
                stopped.set(true);
                Ok(("alsa", false))
            },
            |&(_, skipped)| skipped,
            || stopped.get(),
            |_| panic!("stop_stream must not run after stop"),
            |_, _: ()| panic!("start must not run after stop"),
            |_| panic!("restore must not run after stop"),
        );
        let (_, restored) = result.unwrap_err();
        assert!(restored.is_err());
    }

    #[test]
    fn switch_does_not_restore_when_stopped_during_start() {
        let stopped = Cell::new(false);
        let result: SwitchResult<&str, &str> = switch_with_retry(
            "running stream",
            || Ok(()),
            |_| Ok(("alsa", false)),
            |&(_, skipped)| skipped,
            || stopped.get(),
            |_| Ok("player"),
            |_, player| {
                stopped.set(true);
                Err(("audio startup cancelled".into(), Some(player)))
            },
            |_| panic!("restore must not run after stop"),
        );
        let (_, restored) = result.unwrap_err();
        assert!(restored.is_err());

        // Also when STOP arrives during stop_stream or post-stop selection failure.
        let stopped = Cell::new(false);
        let result: SwitchResult<&str, &str> = switch_with_retry(
            "running stream",
            || Ok(()),
            |log| {
                if log {
                    stopped.set(true);
                }
                Err::<(&str, bool), _>("busy".into())
            },
            |&(_, skipped)| skipped,
            || stopped.get(),
            |_| Ok("player"),
            |_, _| panic!("start must not run"),
            |_| panic!("restore must not run after stop"),
        );
        let (_, restored) = result.unwrap_err();
        assert!(restored.is_err());
    }

    #[test]
    fn restore_output_plays_player_returned_by_failed_reconfigure() {
        let restored = restore_output(
            "existing-player",
            |player| Err(("reconfigure failed".into(), player)),
            |player| {
                assert_eq!(player, "existing-player");
                Ok("old stream")
            },
        )
        .unwrap();
        assert_eq!(restored, "old stream");
    }

    #[test]
    fn restart_with_retry_reuses_returned_player_once() {
        let attempts = Cell::new(0);
        let retries = Cell::new(0);
        let stream = restart_with_retry(
            "player",
            || false,
            |player| {
                let n = attempts.get() + 1;
                attempts.set(n);
                assert_eq!(player, "player");
                if n == 1 {
                    Err(("transient timeout".into(), Some(player)))
                } else {
                    Ok("restarted stream")
                }
            },
            || retries.set(retries.get() + 1),
        )
        .unwrap();
        assert_eq!(stream, "restarted stream");
        assert_eq!((attempts.get(), retries.get()), (2, 1));
    }

    #[test]
    fn restart_with_retry_does_not_start_or_retry_when_stopped_or_player_lost() {
        // Already stopped before try 1: start must never run.
        let err = restart_with_retry::<_, ()>(
            "player",
            || true,
            |_| panic!("start must not run when already stopped"),
            || panic!("must not retry when stopped"),
        )
        .unwrap_err();
        assert!(err.to_string().contains("cancelled"));

        // Stopped during retry backoff: try 2 must never run.
        let attempts = Cell::new(0);
        let stopped = Cell::new(false);
        let err = restart_with_retry::<_, ()>(
            "player",
            || stopped.get(),
            |player| {
                attempts.set(attempts.get() + 1);
                Err(("transient".into(), Some(player)))
            },
            || stopped.set(true),
        )
        .unwrap_err();
        assert_eq!(attempts.get(), 1);
        assert!(err.to_string().contains("cancelled"));

        // Backend kept the player: must not retry.
        let attempts = Cell::new(0);
        let err = restart_with_retry::<_, ()>(
            "player",
            || false,
            |_| {
                attempts.set(attempts.get() + 1);
                Err(("backend kept player".into(), None))
            },
            || panic!("must not retry without player"),
        )
        .unwrap_err();
        assert_eq!(attempts.get(), 1);
        assert_eq!(err.to_string(), "backend kept player");
    }
}
