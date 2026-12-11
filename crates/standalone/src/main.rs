#![deny(unsafe_code)]
mod inputs;
mod output;
use instruments_instrument::{
    Instrument,
    presets::{factory_key, read_factory_preset, read_preset_file},
};
use instruments_piano::Piano;
use instruments_standalone::{
    InstrumentChoice, Player, priority,
    settings::{Action, Cli, Settings, default_path},
    stats::Stats,
};
use std::{
    env,
    process::ExitCode,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str =
    "Usage: instruments-standalone [--instrument piano] [--config FILE] [--device TEXT] [--rate HZ] [--buffer FRAMES]
       [--threads N] [--rt-priority N] [--midi TEXT] [--preset KEY|FILE] [--model DIR]
       [--quality ultra|high|medium|low] [--stats SECONDS] [--list] [--help] [--version]";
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
        Action::Version => println!("instruments-standalone {}", env!("CARGO_PKG_VERSION")),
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

fn play<I: Instrument>(settings: &Settings, stats_interval: Option<Duration>) -> Result<()> {
    priority::install_signals()?;
    let instrument = match &settings.model {
        Some(path) => I::with_model_directory(path)?,
        None => I::new()?,
    };
    if let Some(attribution) = instrument.attribution() {
        eprintln!("{attribution}");
    }
    parameters(settings, &instrument)?;
    let audio = output::Output::select(&settings.audio)?;
    let rt_priority = if audio.allows_realtime() {
        settings.audio.rt_priority
    } else {
        0
    };
    let (player, mut ports) = Player::new(
        instrument,
        audio.config.sample_rate,
        settings.audio.buffer as usize,
        settings.audio.threads,
        rt_priority,
    )?;
    if cfg!(target_os = "linux") && player.rt_priority != rt_priority {
        eprintln!("SCHED_FIFO refused; using normal scheduling");
    }
    eprintln!(
        "Threads: {} RT priority {}",
        settings.audio.threads, player.rt_priority
    );
    let stats = Arc::new(Stats::default());
    let mut connections = inputs::Connections::default();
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
            connections.scan(&mut ports, settings.midi.input.as_deref());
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
    drop(running);
    if stats_interval.is_some() {
        eprintln!("{stats}");
    }
    result
}
fn parameters<I: Instrument>(settings: &Settings, instrument: &I) -> Result<()> {
    if let Some(preset) = &settings.preset {
        let (snapshot, _) = if let Some(key) = factory_key(&I::INFO, preset) {
            read_factory_preset::<I>(key)?
        } else {
            read_preset_file::<I>(preset.as_ref()).map_err(|e| format!("{preset}: {e}"))?
        };
        for warning in instrument.apply(&snapshot)?.1 {
            eprintln!("{warning}");
        }
    }
    if let Some(quality) = settings.quality {
        let index = I::QUALITY.ok_or_else(|| format!("{} has no quality setting", I::INFO.name))?;
        instrument.store().cells()[index].set_from_host(quality as u8 as f32);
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
}
