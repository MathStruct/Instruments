// A stream that fails to start hands its player back (T-112 C): rare, off the audio thread.
#![allow(clippy::result_large_err)]
use cpal::{
    BufferSize, Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    SupportedBufferSize, SupportedStreamConfig,
    traits::{DeviceTrait, HostTrait},
};
use instruments_standalone::RemoteInstrument;
use instruments_standalone::{
    Player,
    priority::{self, Policy, current_tid},
    settings::{Audio, AudioSystem, audio_systems},
    stats::Stats,
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn name(device: &Device) -> String {
    device
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_default()
}
/// cpal's host for a system this build has.
fn host_id(system: AudioSystem) -> Option<cpal::HostId> {
    #[allow(unreachable_patterns)]
    match system {
        #[cfg(all(target_os = "linux", feature = "pipewire"))]
        AudioSystem::PipeWire => Some(cpal::HostId::PipeWire),
        #[cfg(all(target_os = "linux", feature = "pulseaudio"))]
        AudioSystem::PulseAudio => Some(cpal::HostId::PulseAudio),
        #[cfg(all(any(target_os = "linux", target_os = "macos"), feature = "jack"))]
        AudioSystem::Jack => Some(cpal::HostId::Jack),
        #[cfg(target_os = "linux")]
        AudioSystem::Alsa => Some(cpal::HostId::Alsa),
        #[cfg(not(target_os = "linux"))]
        AudioSystem::Native => Some(cpal::default_host().id()),
        _ => None,
    }
}

/// Does the system's server answer (a socket is there); ALSA and the native systems always do.
pub fn running(system: AudioSystem) -> bool {
    host_id(system).is_some_and(|id| cpal::available_hosts().contains(&id))
}

fn host(system: AudioSystem) -> Result<cpal::Host> {
    let id = host_id(system).ok_or_else(|| format!("{} is not in this build", system.label()))?;
    cpal::host_from_id(id).map_err(|e| format!("{}: {e}", system.label()).into())
}

/// The output devices of a running system: (text to choose it by, name), for *Setup*.
pub fn devices(system: AudioSystem) -> Vec<(String, String)> {
    if !running(system) {
        return Vec::new();
    }
    host(system)
        .and_then(|h| Ok(h.output_devices()?.collect::<Vec<_>>()))
        .map(|devices| {
            devices
                .iter()
                .filter_map(|d| {
                    let id = d.id().ok()?.to_string();
                    let name = name(d);
                    Some((id.clone(), if name.is_empty() { id } else { name }))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn list() {
    for system in AudioSystem::ALL.into_iter().filter(|s| s.compiled()) {
        if !running(system) {
            println!("{}: not running", system.label());
            continue;
        }
        let devices = host(system).and_then(|h| Ok(h.output_devices()?.collect::<Vec<_>>()));
        match devices {
            Ok(devices) if devices.is_empty() => println!("{}: no audio outputs", system.label()),
            Ok(devices) => {
                for d in devices {
                    println!(
                        "Audio output ({}): {} ({})",
                        system.key(),
                        name(&d),
                        d.id().map(|v| v.to_string()).unwrap_or_default()
                    );
                }
            }
            Err(e) => println!("{}: audio outputs unavailable: {e}", system.label()),
        }
    }
}
const SOUND_SERVERS: [&str; 2] = ["alsa:pipewire", "alsa:pulse"];

fn supports_buffer(config: &SupportedStreamConfig, frames: u32) -> bool {
    matches!(*config.buffer_size(), SupportedBufferSize::Range {min,max} if (min..=max).contains(&frames))
}

fn pcm_sample<T: SizedSample + FromSample<f32> + FromSample<i64>>(x: f32) -> T {
    // dasp's float-to-integer conversions require -1 <= x < 1 (especially I24).
    if T::FORMAT.is_float() {
        T::from_sample(x)
    } else if x >= 1. {
        T::from_sample(i64::MAX)
    } else {
        T::from_sample(x.max(-1.))
    }
}

fn open_first_matching<D, O, E>(
    devices: impl IntoIterator<Item = D>,
    mut open: impl FnMut(D) -> std::result::Result<O, E>,
) -> Option<std::result::Result<O, E>> {
    let mut first_error = None;
    for device in devices {
        match open(device) {
            Ok(output) => return Some(Ok(output)),
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    first_error.map(Err)
}

fn matching_devices<D>(
    devices: impl IntoIterator<Item = D>,
    text: &str,
    labels: impl Fn(&D) -> (Option<&str>, &str),
) -> Vec<D> {
    let lowercase = text.to_lowercase();
    let mut exact = Vec::new();
    let mut exact_ci = Vec::new();
    let mut partial = Vec::new();
    for device in devices {
        let (id, name) = labels(&device);
        if id == Some(text) || name == text {
            exact.push(device);
        } else if id.is_some_and(|id| id.to_lowercase() == lowercase)
            || name.to_lowercase() == lowercase
        {
            exact_ci.push(device);
        } else if name.to_lowercase().contains(&lowercase)
            || id.is_some_and(|id| id.to_lowercase().contains(&lowercase))
        {
            partial.push(device);
        }
    }
    if !exact.is_empty() {
        exact
    } else if !exact_ci.is_empty() {
        exact_ci
    } else {
        partial
    }
}

enum Poll<T> {
    Ready(T),
    TimedOut,
    Stopped,
}

fn poll_until<T>(
    timeout: Duration,
    stop: impl Fn() -> bool,
    mut poll: impl FnMut() -> Option<T>,
) -> Poll<T> {
    let start = Instant::now();
    loop {
        if let Some(value) = poll() {
            return Poll::Ready(value);
        }
        if stop() {
            return Poll::Stopped;
        }
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Poll::TimedOut;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(2)));
    }
}

fn wait_for_start(
    timeout: Duration,
    stop: impl Fn() -> bool,
    played: impl Fn() -> bool,
    mut failure: impl FnMut() -> Option<ErrorKind>,
) -> Result<()> {
    if stop() {
        return Err("audio startup cancelled".into());
    }
    match poll_until(timeout, stop, || {
        let played = played();
        if let Some(kind) = failure() {
            Some(Err(kind.to_string().into()))
        } else {
            played.then_some(Ok(()))
        }
    }) {
        Poll::Ready(result) => result,
        Poll::Stopped => Err("audio startup cancelled".into()),
        Poll::TimedOut => Err("audio callback did not run before startup timeout".into()),
    }
}

fn wait_for_player<T>(
    timeout: Duration,
    stop: impl Fn() -> bool,
    pop: impl FnMut() -> Option<T>,
) -> Option<T> {
    match poll_until(timeout, stop, pop) {
        Poll::Ready(player) => Some(player),
        Poll::TimedOut | Poll::Stopped => None,
    }
}

#[allow(
    clippy::type_complexity,
    reason = "small internal helper shared with tests"
)]
fn finish_stream_build<S, P, E: Into<Box<dyn std::error::Error>>>(
    stream: std::result::Result<S, E>,
    timeout: Duration,
    stop: impl Fn() -> bool,
    pop_player: impl FnMut() -> Option<P>,
) -> std::result::Result<S, (Box<dyn std::error::Error>, Option<P>)> {
    match stream {
        Ok(stream) => Ok(stream),
        // The backend may still own the callback after a build timeout.
        Err(error) => Err((error.into(), wait_for_player(timeout, stop, pop_player))),
    }
}

const PLAYER_RETURN_TIMEOUT: Duration = Duration::from_secs(3);

pub struct Candidates<'a> {
    pub multi: bool,
    systems: std::vec::IntoIter<AudioSystem>,
    audio: &'a Audio,
}
impl Iterator for Candidates<'_> {
    type Item = (AudioSystem, Result<Output>);
    fn next(&mut self) -> Option<Self::Item> {
        let system = self.systems.next()?;
        let result = host(system).and_then(|host| {
            let mut output = Output::select_on(&host, self.audio)?;
            output.system = system;
            Ok(output)
        });
        Some((system, result))
    }
}

pub struct Output {
    pub system: AudioSystem,
    device: Device,
    pub config: StreamConfig,
    format: SampleFormat,
}
impl Output {
    pub fn candidates(audio: &Audio) -> Result<Candidates<'_>> {
        let systems = audio_systems(audio.system, running)?;
        Ok(Candidates {
            multi: systems.len() > 1,
            systems: systems.into_iter(),
            audio,
        })
    }

    fn select_on(host: &cpal::Host, audio: &Audio) -> Result<Self> {
        if let Some(text) = &audio.device {
            let devices = host.output_devices()?.map(|device| {
                let id = device.id().ok().map(|id| id.to_string());
                let name = name(&device);
                (id, name, device)
            });
            let matching = matching_devices(devices, text, |(id, name, _)| {
                (id.as_deref(), name.as_str())
            });
            return open_first_matching(matching, |(_, _, device)| Self::open(device, audio))
                .unwrap_or_else(|| Err("no matching audio output device".into()));
        }
        let default = host
            .default_output_device()
            .ok_or("no audio output device")
            .map_err(Into::into)
            .and_then(|device| Self::open(device, audio));
        // Without an ALSA default that reaches it, a running sound server holds the card and
        // ALSA's own default cannot be opened: go through the server.
        default.or_else(|error| {
            let Ok(devices) = host.output_devices() else {
                return Err(error);
            };
            let devices: Vec<_> = devices.collect();
            for id in SOUND_SERVERS {
                let device = devices
                    .iter()
                    .find(|d| d.id().is_ok_and(|found| found.to_string() == id));
                if let Some(output) = device.and_then(|d| Self::open(d.clone(), audio).ok()) {
                    eprintln!("Default audio output: {error}; using {id} instead");
                    return Ok(output);
                }
            }
            Err(error)
        })
    }
    fn open(device: Device, audio: &Audio) -> Result<Self> {
        let ranges: Vec<_> = device
            .supported_output_configs()?
            .filter(|r| !r.sample_format().is_dsd())
            .collect();
        let choose = |rate| {
            ranges
                .iter()
                .filter_map(|range| range.try_with_sample_rate(rate))
                .max_by_key(|config| {
                    let fixed = supports_buffer(config, audio.buffer);
                    (
                        config.sample_format() == SampleFormat::F32,
                        fixed,
                        config.channels() == 2,
                        config.channels() == 1,
                        config.sample_format() == SampleFormat::I16,
                    )
                })
        };
        let wanted = audio.rate.unwrap_or(48000);
        let selected = match choose(wanted) {
            Some(config) => config,
            None if audio.rate.is_none() => {
                let default = device.default_output_config()?;
                choose(default.sample_rate())
                    .or_else(|| (!default.sample_format().is_dsd()).then_some(default))
                    .ok_or("device has no supported PCM output format")?
            }
            None => {
                return Err(
                    format!("device does not support audio.rate {wanted} for PCM output").into(),
                );
            }
        };
        let format = selected.sample_format();
        let mut config = selected.config();
        config.buffer_size = if supports_buffer(&selected, audio.buffer) {
            BufferSize::Fixed(audio.buffer)
        } else {
            eprintln!(
                "Fixed buffer of {} frames unavailable; using device default",
                audio.buffer
            );
            BufferSize::Default
        };
        eprintln!(
            "Audio: {} {} Hz {format} {} channels buffer {:?}",
            name(&device),
            config.sample_rate,
            config.channels,
            config.buffer_size
        );
        Ok(Self {
            system: AudioSystem::Alsa,
            device,
            config,
            format,
        })
    }
    /// What plays: system, device name, rate, fixed buffer (`None`: the device's).
    pub fn describe(&self) -> (String, String, u32, Option<u32>) {
        (
            self.system.label().into(),
            name(&self.device),
            self.config.sample_rate,
            match self.config.buffer_size {
                BufferSize::Fixed(frames) => Some(frames),
                _ => None,
            },
        )
    }
    /// The buffer size the player renders in at most.
    pub fn frames(&self, audio: &Audio) -> usize {
        match self.config.buffer_size {
            BufferSize::Fixed(frames) => frames as usize,
            // The device's own buffer: render it in pieces of the asked-for size.
            _ => audio.buffer as usize,
        }
    }
    /// ALSA's `null` is always ready: its thread never sleeps, so it must not be real-time.
    pub fn allows_realtime(&self) -> bool {
        !self
            .device
            .id()
            .is_ok_and(|id| id.to_string() == "alsa:null")
    }
    /// Does the callback raise its own thread to SCHED_FIFO: with ALSA (and the native systems'
    /// own threads) yes; a sound server (PipeWire, PulseAudio, JACK) schedules its threads itself.
    fn raises_callback(&self) -> bool {
        matches!(self.system, AudioSystem::Alsa | AudioSystem::Native)
    }
    /// Starts the stream. When it cannot start, the error comes back with the player (if the
    /// backend returned it), so the previous setup can play on (T-112 C).
    pub fn start<I: RemoteInstrument>(
        &self,
        player: Player<I>,
        stats: Arc<Stats>,
        measure: bool,
    ) -> std::result::Result<Running<I>, StartError<I>> {
        match self.format {
            SampleFormat::F32 => self.build::<I, f32>(player, stats, measure),
            SampleFormat::F64 => self.build::<I, f64>(player, stats, measure),
            SampleFormat::I8 => self.build::<I, i8>(player, stats, measure),
            SampleFormat::I16 => self.build::<I, i16>(player, stats, measure),
            SampleFormat::I24 => self.build::<I, cpal::I24>(player, stats, measure),
            SampleFormat::I32 => self.build::<I, i32>(player, stats, measure),
            SampleFormat::I64 => self.build::<I, i64>(player, stats, measure),
            SampleFormat::U8 => self.build::<I, u8>(player, stats, measure),
            SampleFormat::U16 => self.build::<I, u16>(player, stats, measure),
            SampleFormat::U24 => self.build::<I, cpal::U24>(player, stats, measure),
            SampleFormat::U32 => self.build::<I, u32>(player, stats, measure),
            SampleFormat::U64 => self.build::<I, u64>(player, stats, measure),
            format => Err(StartError {
                error: format!("unsupported sample format {format}").into(),
                player: Some(player),
            }),
        }
    }
    fn build<I: RemoteInstrument, T: SizedSample + FromSample<f32> + FromSample<i64>>(
        &self,
        player: Player<I>,
        stats: Arc<Stats>,
        measure: bool,
    ) -> std::result::Result<Running<I>, StartError<I>> {
        use cpal::traits::StreamTrait;
        let (returned, players) = RingBuffer::new(1);
        let mut owner = CallbackPlayer {
            player: Some(player),
            returned,
        };
        let rate = self.config.sample_rate;
        let channels = self.config.channels as usize;
        let notices = Arc::new(AtomicU8::new(0));
        let rt = notices.clone();
        let errors = notices.clone();
        let xruns = stats.clone();
        let (mut fatal, failure) = RingBuffer::new(1);
        let mut first = self.raises_callback();
        let mut denied = false;
        let played = Arc::new(AtomicBool::new(false));
        let callback_played = played.clone();
        let mut reported = false;
        let thread = Arc::new(AtomicI32::new(0));
        let callback_thread = thread.clone();
        let stream = self.device.build_output_stream(
            self.config,
            move |out: &mut [T], _| {
                let start = measure.then(Instant::now);
                let player = owner.get();
                if first {
                    first = false;
                    if player.rt_priority > 0 && Policy::raise(player.rt_priority).is_none() {
                        denied = true;
                        rt.fetch_or(RETRY_NORMAL, Relaxed);
                    }
                }
                if denied {
                    out.fill(T::EQUILIBRIUM);
                } else {
                    player.render_into(out, channels, pcm_sample::<T>);
                }
                if let Some(start) = start {
                    stats.record(start.elapsed(), out.len() / channels, rate);
                }
                if !reported {
                    callback_played.store(true, Relaxed);
                    callback_thread.store(current_tid(), Relaxed);
                    reported = true;
                }
            },
            move |e| match e.kind() {
                ErrorKind::Xrun => {
                    xruns.xruns.fetch_add(1, Relaxed);
                }
                ErrorKind::DeviceChanged => {
                    errors.fetch_or(DEVICE_CHANGED, Relaxed);
                }
                ErrorKind::RealtimeDenied => {
                    errors.fetch_or(REALTIME_DENIED, Relaxed);
                }
                kind => {
                    let _ = fatal.push(kind);
                }
            },
            // ALSA's poll may miss an unplugged device; cpal checks for one when it times out.
            Some(Duration::from_secs(1)),
        );
        let mut players = players;
        let stream = match finish_stream_build(
            stream,
            PLAYER_RETURN_TIMEOUT,
            || priority::STOP.load(Relaxed),
            || players.pop().ok(),
        ) {
            Ok(stream) => stream,
            Err((error, player)) => return Err(StartError { error, player }),
        };
        let mut running = Running {
            stream,
            players,
            notices,
            failure,
            thread,
        };
        let started = running.stream.play().map_err(Into::into).and_then(|()| {
            wait_for_start(
                Duration::from_secs(2),
                || priority::STOP.load(Relaxed),
                || played.load(Relaxed),
                || running.failure.pop().ok(),
            )
        });
        if let Err(error) = started {
            return Err(StartError {
                error,
                player: running.stop().ok(),
            });
        }
        Ok(running)
    }
}
/// A stream that did not start, with the player it was to play.
pub struct StartError<I: RemoteInstrument> {
    pub error: Box<dyn std::error::Error>,
    pub player: Option<Player<I>>,
}
impl<I: RemoteInstrument> From<StartError<I>> for Box<dyn std::error::Error> {
    fn from(e: StartError<I>) -> Self {
        e.error
    }
}

pub const DEVICE_CHANGED: u8 = 1;
pub const REALTIME_DENIED: u8 = 2;
pub const RETRY_NORMAL: u8 = 4;

// CPAL can destroy its callback on the audio thread. Return the player (including its
// coefficient worker) to main even on a backend error or before the first callback.
struct CallbackPlayer<I: RemoteInstrument> {
    player: Option<Player<I>>,
    returned: Producer<Player<I>>,
}
impl<I: RemoteInstrument> CallbackPlayer<I> {
    fn get(&mut self) -> &mut Player<I> {
        self.player.as_mut().unwrap()
    }
}
impl<I: RemoteInstrument> Drop for CallbackPlayer<I> {
    fn drop(&mut self) {
        let _ = self.returned.push(self.player.take().unwrap());
    }
}
pub struct Running<I: RemoteInstrument> {
    // Drop the stream (and join its thread) before the return ring.
    stream: Stream,
    players: Consumer<Player<I>>,
    pub notices: Arc<AtomicU8>,
    pub failure: Consumer<ErrorKind>,
    /// The callback's thread id once it has run (0 before, and off Linux).
    pub thread: Arc<AtomicI32>,
}
impl<I: RemoteInstrument> Running<I> {
    pub fn stop(mut self) -> Result<Player<I>> {
        drop(self.stream);
        wait_for_player(
            PLAYER_RETURN_TIMEOUT,
            || priority::STOP.load(Relaxed),
            || self.players.pop().ok(),
        )
        .ok_or_else(|| "audio backend did not return player".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcm_clips_integer_endpoints_and_preserves_float_samples() {
        for x in [1., 2.] {
            assert_eq!(pcm_sample::<i16>(x), i16::MAX);
            assert_eq!(pcm_sample::<i32>(x), i32::MAX);
            assert_eq!(pcm_sample::<cpal::I24>(x).inner(), (1 << 23) - 1);
            assert_eq!(pcm_sample::<u64>(x), u64::MAX);
        }
        assert_eq!(pcm_sample::<u16>(-2.), 0);
        assert_eq!(pcm_sample::<i32>(-2.), i32::MIN);
        assert_eq!(pcm_sample::<u16>(0.), 1 << 15);
        assert_eq!(pcm_sample::<f32>(1.25), 1.25);
    }

    #[test]
    fn open_first_matching_falls_through_unopenable_devices() {
        assert_eq!(
            open_first_matching(Vec::<&str>::new(), |_| Ok::<&str, &str>("x")),
            None
        );

        let mut tried = Vec::new();
        let res = open_first_matching(["hw:UR22", "plughw:UR22", "sysdefault:UR22"], |d| {
            tried.push(d);
            if d.starts_with("plughw:") {
                Ok(d)
            } else {
                Err(format!("{d}: unsupported format"))
            }
        });
        assert_eq!(res, Some(Ok("plughw:UR22")));
        assert_eq!(tried, ["hw:UR22", "plughw:UR22"]);

        let res = open_first_matching(["hw:UR22", "plughw:UR22"], |d| {
            Err::<&str, _>(format!("{d}: failed"))
        });
        assert_eq!(res, Some(Err("hw:UR22: failed".to_owned())));
    }
}

#[cfg(test)]
mod setup_regressions {
    use super::*;

    const DEVICES: [(&str, &str); 3] = [
        ("alsa:hw:USB,10", "USB Speakers"),
        ("alsa:hw:USB,1", "USB"),
        ("alsa:hw:USB,2", "Headphones"),
    ];

    fn fake_matches(text: &str) -> Vec<(&'static str, &'static str)> {
        matching_devices(DEVICES, text, |&(id, name)| (Some(id), name))
    }

    #[test]
    fn exact_id_precedes_longer_id() {
        assert_eq!(fake_matches("alsa:hw:USB,1"), [DEVICES[1]]);
    }

    #[test]
    fn exact_name_precedes_longer_name() {
        assert_eq!(fake_matches("USB"), [DEVICES[1]]);
    }

    #[test]
    fn substring_matches_follow_device_order() {
        assert_eq!(fake_matches("hw:USB"), DEVICES);
    }

    #[test]
    fn case_insensitive_exact_match_precedes_substring_match() {
        assert_eq!(fake_matches("alsa:hw:usb,1"), [DEVICES[1]]);
        assert_eq!(fake_matches("usb"), [DEVICES[1]]);
    }

    #[test]
    fn exact_case_sensitive_match_precedes_case_insensitive_exact_match() {
        let devices = [("id1", "usb"), ("id2", "USB")];
        let matched = matching_devices(devices, "USB", |&(id, name)| (Some(id), name));
        assert_eq!(matched, [("id2", "USB")]);
    }

    #[test]
    fn substring_matches_ignore_case_and_follow_device_order() {
        assert_eq!(fake_matches("hw:usb"), DEVICES);
    }

    #[test]
    fn stream_start_succeeds_once_callback_runs() {
        let polls = std::cell::Cell::new(0);
        let result = wait_for_start(
            Duration::from_secs(1),
            || false,
            || {
                let n = polls.get() + 1;
                polls.set(n);
                n >= 2
            },
            || None,
        );
        assert!(result.is_ok());
        assert_eq!(polls.get(), 2);
    }

    #[test]
    fn stream_start_times_out_without_a_callback() {
        assert!(wait_for_start(Duration::ZERO, || false, || false, || None).is_err());
    }

    #[test]
    fn stream_start_rejects_fatal_error_before_callback() {
        let error = wait_for_start(
            Duration::ZERO,
            || false,
            || false,
            || Some(ErrorKind::DeviceNotAvailable),
        )
        .unwrap_err();
        assert_eq!(error.to_string(), ErrorKind::DeviceNotAvailable.to_string());
    }

    #[test]
    fn stream_start_aborts_promptly_when_stopped() {
        let polls = std::cell::Cell::new(0);
        let start = Instant::now();
        let error = wait_for_start(
            Duration::from_secs(5),
            || polls.get() >= 1,
            || {
                polls.set(polls.get() + 1);
                false
            },
            || None,
        )
        .unwrap_err();
        assert!(start.elapsed() < Duration::from_millis(200));
        assert!(error.to_string().contains("cancelled"));
    }

    #[test]
    fn player_return_waits_for_a_later_poll() {
        let mut polls = 0;
        let player = wait_for_player(
            Duration::from_secs(3),
            || false,
            || {
                polls += 1;
                (polls == 2).then_some("player")
            },
        );
        assert_eq!(player, Some("player"));
    }

    #[test]
    fn player_return_times_out_when_backend_keeps_it() {
        assert_eq!(
            wait_for_player::<()>(Duration::ZERO, || false, || None),
            None
        );
    }

    #[test]
    fn player_return_aborts_promptly_when_stopped() {
        let start = Instant::now();
        assert_eq!(
            wait_for_player::<()>(Duration::from_secs(5), || true, || None),
            None
        );
        assert!(start.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn failed_stream_build_waits_for_delayed_player_return() {
        let mut polls = 0;
        let (error, player) = finish_stream_build::<(), _, _>(
            Err("build timed out"),
            Duration::from_secs(1),
            || false,
            || {
                polls += 1;
                (polls == 2).then_some("player")
            },
        )
        .unwrap_err();
        assert_eq!(error.to_string(), "build timed out");
        assert_eq!(player, Some("player"));
        assert_eq!(polls, 2);
    }
}
