#![deny(unsafe_code)]
mod inputs;
mod output;
use instruments_model_format::piano::PianoModelV8;
use instruments_piano_core::{
    model,
    params::{QUALITY_LEVEL, SharedParams},
    presets::{apply_snapshot, factory_key, read_factory_preset, read_preset_file},
};
use instruments_standalone::{
    Player, priority,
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
    "Usage: piano-standalone [--config FILE] [--device TEXT] [--rate HZ] [--buffer FRAMES]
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
        Action::Version => println!("piano-standalone {}", env!("CARGO_PKG_VERSION")),
        Action::List => {
            output::list();
            inputs::list();
        }
        Action::Play => {
            if let Err(e) = run(&cli) {
                eprintln!("piano-standalone: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn run(cli: &Cli) -> Result<()> {
    let settings = cli.load(default_path().as_deref(), &env::current_dir()?)?;
    priority::install_signals()?;
    let custom;
    let model = if let Some(path) = &settings.model {
        custom = PianoModelV8::load(path)?;
        &custom
    } else {
        model::model()?
    };
    eprintln!("{}", model::attribution(model));
    let params = parameters(&settings, model)?;
    let audio = output::Output::select(&settings.audio)?;
    let rt_priority = if audio.allows_realtime() {
        settings.audio.rt_priority
    } else {
        0
    };
    let (player, mut ports) = Player::new(
        model,
        params,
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
    let mut running = audio.start(player, stats.clone(), cli.stats.is_some())?;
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
            running = audio.start(player, stats.clone(), cli.stats.is_some())?;
        } else if notices & output::REALTIME_DENIED != 0 {
            eprintln!("Audio backend reported realtime scheduling denied");
        }
        if scanned.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(2)) {
            connections.scan(&mut ports, settings.midi.input.as_deref());
            scanned = Some(Instant::now());
        }
        if cli.stats.is_some_and(|d| printed.elapsed() >= d) {
            eprintln!("{stats}");
            printed = Instant::now();
        }
        std::thread::sleep(
            cli.stats
                .unwrap_or(Duration::from_millis(50))
                .clamp(Duration::from_millis(1), Duration::from_millis(50)),
        );
    };
    drop(running);
    if cli.stats.is_some() {
        eprintln!("{stats}");
    }
    result
}
fn parameters(settings: &Settings, model: &PianoModelV8) -> Result<SharedParams> {
    let params = SharedParams::default();
    if let Some(preset) = &settings.preset {
        let (snapshot, _) = if let Some(key) = factory_key(preset) {
            read_factory_preset(key)?
        } else {
            read_preset_file(preset.as_ref()).map_err(|e| format!("{preset}: {e}"))?
        };
        for warning in apply_snapshot(&params, model, &snapshot)?.1 {
            eprintln!("{warning}");
        }
    }
    if let Some(quality) = settings.quality {
        params.store.cells()[QUALITY_LEVEL].set_from_host(quality as u8 as f32);
    }
    Ok(params)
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
        let params = parameters(&settings, model::model().unwrap()).unwrap();
        params.sync_recompute();
        assert_eq!(
            params.recompute.settings().quality.level,
            instruments_dsp::piano::QualityLevel::Low
        );
    }
}
