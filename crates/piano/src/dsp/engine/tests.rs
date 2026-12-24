use crate::dsp::coeffs::CoeffSet;
use crate::dsp::resonator::PAD;
use crate::dsp::variation::StrikeDraw;
use crate::model_file::{FIRST_MIDI, KEYS};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(debug_assertions)]
use assert_no_alloc::AllocDisabler;
use assert_no_alloc::assert_no_alloc;

use super::*;
use crate::dsp::exchange::{AudioExchange, INCOMING_CAPACITY, SettingsRequests};
use crate::dsp::model::{KeyModel, Mode};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const RATE: f64 = 44_100.0;
const C4: f64 = 261.625_565;
const DECAY: f64 = 8.0;
const STRIKE: Event = Event::NoteOn {
    key: 60,
    velocity: 1.0,
};

fn partial(frequency: f64) -> PianoEngine {
    let mut keys = vec![KeyModel::default(); KEYS];
    keys[39] = KeyModel {
        has_damper: true,
        modes: vec![Mode {
            freq: frequency,
            decay: DECAY,
            bridge_decay: 0.0,
            damped: DECAY * 2.0,
            gain: [1.0, 0.0, 0.0, -1.0],
        }],
        excite_db: vec![0.0],
        tilt_db_per_velocity: vec![0.0],
        contact_s: vec![0.005],
        component: vec![],
        polarisation: vec![],
        partial: vec![1],
        breath_excite_db: Vec::new(),
    };
    let mut engine = PianoEngine::from_model(PianoModel {
        keys,
        layers: vec![127.0],
        below_first_db_per_velocity: 0.5,
        attack: None,
        noises: None,
        log10_b: None,
    });
    engine.prepare(RATE, 512);
    engine
}

fn block(engine: &mut PianoEngine) -> [[f32; 512]; 2] {
    let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
    assert_no_alloc(|| engine.render(&mut l, &mut r));
    [l, r]
}

fn set(engine: &PianoEngine, settings: Settings) -> Arc<CoeffSet> {
    Arc::new(CoeffSet::new(
        &engine.core.measured().model,
        RATE,
        &settings,
    ))
}

#[test]
fn identical_swap_preserves_hammer_contact_and_ringing() {
    let mut engine = partial(C4);
    let mut control = engine.clone();
    let (audio, mut incoming, mut retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    for engine in [&mut engine, &mut control] {
        assert_no_alloc(|| {
            engine.event(STRIKE);
            engine.render(&mut [0.0; 32], &mut [0.0; 32]);
        });
    }
    incoming.push(set(&engine, Settings::default())).unwrap();
    for _ in 0..4 {
        assert_eq!(block(&mut engine), block(&mut control));
    }
    assert!(retired.pop().is_ok());
}

fn amplitude(frame: [f32; 2]) -> f64 {
    f64::from(frame[0]).hypot(f64::from(frame[1]))
}

#[test]
fn sustain_halves_the_held_decay_at_the_swap_without_a_click() {
    let mut engine = partial(C4);
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.event(STRIKE);
    block(&mut engine); // complete the hammer contact
    let before = block(&mut engine);
    incoming
        .push(set(
            &engine,
            Settings {
                sustain: 2.0,
                ..Settings::default()
            },
        ))
        .unwrap();
    let after = block(&mut engine);
    let amp = |samples: &[[f32; 512]; 2], i| amplitude([samples[0][i], samples[1][i]]);
    let rate = |samples| (amp(samples, 0) / amp(samples, 511)).ln() * RATE / 511.0;
    let ratio = rate(&after) / rate(&before);
    eprintln!("decay rate ratio: {ratio:.7}");
    assert!((rate(&before) / DECAY - 1.0).abs() < 0.0001);
    assert!((ratio - 0.5).abs() < 0.0001);
    let boundary = amp(&before, 511) * (-DECAY / RATE).exp();
    assert!((amp(&after, 0) - boundary).abs() < 1e-6);
    for (before, after) in before.iter().zip(&after) {
        let max_step = |samples: &[f32]| {
            samples
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        let mut around = [0.0; 9];
        around[..4].copy_from_slice(&before[508..]);
        around[4..].copy_from_slice(&after[..5]);
        assert!(max_step(&around) <= max_step(&before[..508]));
    }
}

#[test]
fn tuning_moves_a_partial_and_silences_modes_above_nyquist() {
    let tuned = Settings {
        a4_hz: 466.0,
        ..Settings::default()
    };
    let mut engine = partial(C4);
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.event(STRIKE);
    block(&mut engine);
    incoming.push(set(&engine, tuned)).unwrap();
    let [l, r] = block(&mut engine);
    let angle = |i: usize| f64::from(r[i]).atan2(f64::from(l[i]));
    let phase: f64 = (1..l.len())
        .map(|i| (angle(i) - angle(i - 1)).rem_euclid(std::f64::consts::TAU))
        .sum();
    let hz = phase * RATE / ((l.len() - 1) as f64 * std::f64::consts::TAU);
    let cents = 1200.0 * (hz / (C4 * 466.0 / 440.0)).log2();
    eprintln!("tuning error: {cents:.7} cents");
    assert!(cents.abs() <= 0.1);

    let mut engine = partial(21_500.0);
    let (audio, mut incoming, mut retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.event(STRIKE);
    engine.render(&mut [0.0; 32], &mut [0.0; 32]);
    incoming.push(set(&engine, tuned)).unwrap();
    assert!(block(&mut engine).iter().flatten().all(|&s| s == 0.0));
    for state in [
        &engine.core.measured().state.zr,
        &engine.core.measured().state.zi,
        &engine.core.measured().state.ur,
        &engine.core.measured().state.ui,
    ] {
        assert!(state.iter().all(|&s| s == 0.0));
    }
    engine.event(STRIKE);
    assert!(block(&mut engine).iter().flatten().all(|&s| s == 0.0));
    retired.pop().unwrap();
    incoming.push(set(&engine, Settings::default())).unwrap();
    assert!(block(&mut engine).iter().flatten().all(|&s| s == 0.0));

    let mut culled = partial(22_500.0);
    let lower = Settings {
        a4_hz: 415.0,
        ..Settings::default()
    };
    let (audio, mut incoming, _retired) = AudioExchange::new();
    culled.core.measured_mut().exchange = Some(audio);
    incoming.push(set(&culled, lower)).unwrap();
    assert_no_alloc(|| culled.begin_block());
    let mut control = partial(22_500.0 * 415.0 / 440.0);
    culled.event(STRIKE);
    control.event(STRIKE);
    let expected = block(&mut control);
    assert!(expected.iter().flatten().any(|&s| s != 0.0));
    assert_eq!(block(&mut culled), expected);
}

#[test]
fn damped_decay_remains_at_least_the_free_decay() {
    let engine = partial(C4);
    let bank = |settings| set(&engine, settings).bank.clone();
    let magnitude = |r: f32, i: f32| (1.0 + f64::from(r)).hypot(f64::from(i));
    let slow = bank(Settings {
        sustain: 4.0,
        ..Settings::default()
    });
    assert!(magnitude(slow.dr[0], slow.di[0]) <= magnitude(slow.cr[0], slow.ci[0]));
    assert_eq!(slow.dr[0], engine.core.measured().set.bank.dr[0]);
    assert_eq!(slow.di[0], engine.core.measured().set.bank.di[0]);
    let fast = bank(Settings {
        sustain: 0.25,
        ..Settings::default()
    });
    assert_eq!((fast.dr[0], fast.di[0]), (fast.cr[0], fast.ci[0]));
}

/// Only a worker that frees nothing lets the ring fill up.
#[test]
fn full_retire_ring_defers_the_swap_without_allocating_or_freeing() {
    let mut engine = partial(C4);
    let (audio, mut incoming, mut retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    let full = retired.buffer().capacity();
    let sustain = |i: usize| 1.0 + 0.25 * (i + 1) as f32;
    for sustain in (0..full).map(sustain) {
        incoming
            .push(set(
                &engine,
                Settings {
                    sustain,
                    ..Settings::default()
                },
            ))
            .unwrap();
        block(&mut engine);
        assert_eq!(engine.core.measured().set.settings.sustain, sustain);
    }
    incoming
        .push(set(
            &engine,
            Settings {
                sustain: sustain(full),
                ..Settings::default()
            },
        ))
        .unwrap();
    block(&mut engine);
    assert_eq!(
        engine.core.measured().set.settings.sustain,
        sustain(full - 1)
    );
    // the set still waits in the ring (wait-free `rtrb`, review M1)
    assert_eq!(incoming.slots(), INCOMING_CAPACITY - 1);
    retired.pop().unwrap();
    block(&mut engine);
    assert_eq!(engine.core.measured().set.settings.sustain, sustain(full));
}

#[test]
fn segmented_host_block_keeps_the_same_coefficients_until_the_next_block() {
    let mut engine = partial(C4);
    let (audio, mut incoming, mut retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.begin_block();
    incoming
        .push(set(
            &engine,
            Settings {
                sustain: 2.0,
                ..Settings::default()
            },
        ))
        .unwrap();

    assert_no_alloc(|| {
        for _ in 0..3 {
            engine.render_segment(&mut [0.0; 64], &mut [0.0; 64]);
        }
    });
    assert_eq!(engine.core.measured().set.settings, Settings::default());
    assert_eq!(incoming.slots(), INCOMING_CAPACITY - 1);
    assert!(retired.pop().is_err());

    block(&mut engine);
    assert_eq!(engine.core.measured().set.settings.sustain, 2.0);
    assert!(retired.pop().is_ok());
}

/// The worker applies the last of a burst of requests, in few builds. On an idle machine that
/// takes at most 20 ms (50 ms in unoptimized debug builds, where the 6-layer, 4-component model
/// takes ~25 ms on CI runners); a busy machine exceeds it without a fault of the worker, so a
/// miss in the best of three attempts is only reported (T-132).
#[test]
fn worker_applies_the_last_request_and_coalesces_a_burst() {
    let model = PianoModelV8::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5/2026-12-18"),
    )
    .unwrap();
    let bound = Duration::from_millis(if cfg!(debug_assertions) { 50 } else { 20 });
    let mut best = Duration::MAX;
    for _ in 0..3 {
        let mut engine = PianoEngine::new(&model).unwrap();
        let requests = Arc::new(SettingsRequests::default());
        engine.activate(RATE, requests.clone()).unwrap();
        let stats = engine
            .core
            .measured()
            .worker
            .as_ref()
            .unwrap()
            .stats
            .clone();
        let start = Instant::now();
        for i in 0..100 {
            requests.request(Settings {
                sustain: 1.0 + i as f32 * 0.01,
                a4_hz: 440.0 + i as f32 * 0.25,
                ..Settings::default()
            });
        }
        while engine.core.measured().set.settings != requests.settings()
            && start.elapsed() < Duration::from_secs(10)
        {
            block(&mut engine);
            thread::sleep(Duration::from_micros(100));
        }
        let elapsed = start.elapsed();
        let builds = stats.built.load(Ordering::Relaxed);
        eprintln!("worker latency: {elapsed:?}; builds per 100 requests: {builds}");
        assert_eq!(engine.core.measured().set.settings, requests.settings());
        assert!((1..10).contains(&builds));
        drop(engine);
        assert_eq!(
            stats.built.load(Ordering::Relaxed),
            stats.freed.load(Ordering::Relaxed)
        );
        best = best.min(elapsed);
        if best <= bound {
            break;
        }
    }
    if best > bound {
        eprintln!("warning: best worker latency {best:?}, expected at most {bound:?}");
    }
}

#[test]
fn concurrent_requests_render_finitely_and_worker_frees_every_set_on_shutdown() {
    let mut engine = partial(C4);
    let requests = Arc::new(SettingsRequests::default());
    engine.activate(RATE, requests.clone()).unwrap();
    let stats = engine
        .core
        .measured()
        .worker
        .as_ref()
        .unwrap()
        .stats
        .clone();
    let end = Instant::now() + Duration::from_secs(2);
    thread::scope(|scope| {
        scope.spawn(|| {
            let mut n = 0;
            while Instant::now() < end {
                requests.set_sustain(1.0 + (n % 300) as f32 * 0.01);
                requests.set_a4_hz(415.0 + (n % 52) as f32);
                n = (n + 1) % 15_600;
            }
        });
        let mut finite = true;
        while Instant::now() < end {
            assert_no_alloc(|| engine.event(STRIKE));
            finite &= block(&mut engine).iter().flatten().all(|s| s.is_finite());
        }
        assert!(finite);
    });
    drop(engine);
    let built = stats.built.load(Ordering::Relaxed);
    eprintln!(
        "stress shutdown: {built} builds, {} freed on worker",
        stats.freed.load(Ordering::Relaxed) - stats.freed_elsewhere.load(Ordering::Relaxed)
    );
    assert!(built > 10, "{built} builds");
    assert_eq!(built, stats.freed.load(Ordering::Relaxed));
    assert_eq!(stats.freed_elsewhere.load(Ordering::Relaxed), 0);
}

/// A key with four partials, two layers (40 and 100) and a tilt per mode, as `PianoModel::new`
/// derives it from a v4 manifest.
fn tilted(tilt: [f32; 4]) -> PianoEngine {
    let mut keys = vec![KeyModel::default(); KEYS];
    keys[39] = KeyModel {
        has_damper: true,
        modes: (1..=4)
            .map(|p| Mode {
                freq: C4 * f64::from(p),
                decay: DECAY,
                bridge_decay: 0.0,
                damped: DECAY * 2.0,
                gain: [1.0, 0.0, 1.0, 0.0],
            })
            .collect(),
        // layer 40: −10, −14, −18, −22 dB; layer 100: 0, −2, −4, −6 dB
        excite_db: vec![-10.0, -14.0, -18.0, -22.0, 0.0, -2.0, -4.0, -6.0],
        tilt_db_per_velocity: tilt.to_vec(),
        contact_s: vec![0.002, 0.001],
        component: vec![],
        polarisation: vec![],
        partial: vec![1, 2, 3, 4],
        breath_excite_db: Vec::new(),
    };
    let mut engine = PianoEngine::from_model(PianoModel {
        keys,
        layers: vec![40.0, 100.0],
        below_first_db_per_velocity: 0.36,
        attack: None,
        noises: None,
        log10_b: None,
    });
    engine.prepare(RATE, 512);
    engine
}

/// Format v4 (T-035; review: per-mode note-on test): what a note-on adds to each mode's pending
/// state is `10^(E/20)` with `E = E1 + d·(r + tilt)` below the first layer (`d = vel − 40`), the
/// layers' interpolation between them, and nothing of the tilt from the first layer up.
#[test]
fn note_on_excites_each_mode_with_the_tilted_law() {
    let tilt = [-0.05, 0.1, 0.2, 0.3];
    let first = [-10.0, -14.0, -18.0, -22.0];
    let last = [0.0, -2.0, -4.0, -6.0];
    for vel in [0.0, 5.5, 13.5, 30.5, 39.9, 40.0, 70.0, 100.0, 127.0] {
        let mut engine = tilted(tilt);
        engine
            .core
            .measured_mut()
            .note_on(39, vel, StrikeDraw::default());
        let start = engine.core.measured().set.rest_spans[39].start;
        for i in 0..4 {
            let want = if vel <= 40.0 {
                first[i] + (vel - 40.0) * (0.36 + f64::from(tilt[i]))
            } else if vel >= 100.0 {
                last[i]
            } else {
                let w = (vel - 40.0) / 60.0;
                (1.0 - w) * first[i] + w * last[i]
            };
            let got = f64::from(engine.core.measured().state.ur[start + i]);
            let want = 10f64.powf(want / 20.0);
            assert!(
                (got / want - 1.0).abs() < 1e-6,
                "vel {vel}, partial {}: {got} vs {want}",
                i + 1
            );
        }
    }
}

/// Review (Codex, 2026-12-04): a tilt too large for `f32` must not turn notes at or above the
/// first layer into NaN (0 · ∞); there the tilt is not applied at all.
#[test]
fn an_infinite_tilt_leaves_notes_from_the_first_layer_up_finite() {
    for vel in [40.0, 70.0, 127.0] {
        let mut engine = tilted([f32::INFINITY; 4]);
        engine
            .core
            .measured_mut()
            .note_on(39, vel, StrikeDraw::default());
        let start = engine.core.measured().set.rest_spans[39].start;
        assert!(
            (0..4).all(|i| engine.core.measured().state.ur[start + i].is_finite()),
            "vel {vel}"
        );
    }
}

/// T-049: an MTS-ESP master stand-in. `hz` holds the bits of MIDI 60's frequency; 0 = no master.
#[derive(Debug, Default)]
struct FakeMaster {
    hz: std::sync::atomic::AtomicU64,
}

impl crate::dsp::ExternalTuning for FakeMaster {
    fn note_frequencies(&self, out: &mut [f64; 128]) -> bool {
        let bits = self.hz.load(Ordering::Relaxed);
        if bits == 0 {
            return false;
        }
        for (note, hz) in out.iter_mut().enumerate() {
            *hz = 440.0 * ((note as f64 - 69.0) / 12.0).exp2();
        }
        out[60] = f64::from_bits(bits);
        true
    }

    fn should_filter_note(&self, _note: u8) -> bool {
        false
    }

    fn has_master(&self) -> bool {
        self.hz.load(Ordering::Relaxed) != 0
    }

    fn scale_name(&self) -> Option<String> {
        None
    }
}

/// The frequency of a rotating stereo pair (the test partial's gains make L/R a phasor).
fn block_hz([l, r]: &[[f32; 512]; 2]) -> f64 {
    let angle = |i: usize| f64::from(r[i]).atan2(f64::from(l[i]));
    let phase: f64 = (1..l.len())
        .map(|i| (angle(i) - angle(i - 1)).rem_euclid(std::f64::consts::TAU))
        .sum();
    phase * RATE / ((l.len() - 1) as f64 * std::f64::consts::TAU)
}

/// Renders until a block plays at `hz` (within 0.1 cent) or 10 s pass; returns the blocks.
fn render_until(engine: &mut PianoEngine, hz: f64) -> Vec<[[f32; 512]; 2]> {
    let start = Instant::now();
    let mut blocks = vec![];
    loop {
        engine.begin_block();
        let mut b = [[0.0; 512]; 2];
        let [l, r] = &mut b;
        assert_no_alloc(|| engine.render_segment(l, r));
        let done = (1200.0 * (block_hz(&b) / hz).log2()).abs() < 0.1;
        blocks.push(b);
        if done || start.elapsed() > Duration::from_secs(10) {
            return blocks;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_worker_follows_an_external_tuning_while_a_note_sounds() {
    let master = Arc::new(FakeMaster::default());
    let requests = Arc::new(SettingsRequests::default());
    assert!(requests.set_external(master.clone()));
    let mut engine = partial(C4);
    engine.activate(RATE, requests.clone()).unwrap();
    engine.event(STRIKE);
    block(&mut engine); // complete the hammer contact
    assert!((block_hz(&block(&mut engine)) / C4 - 1.0).abs() < 1e-5);

    let max_step = |samples: &[f32]| {
        samples
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    };
    for (hz, change) in [
        (270.0, 0), // a master connects
        (255.5, 0), // and retunes
        (C4, 1),    // MTS-ESP switched off
        (250.0, 2), // on again
        (C4, 3),    // the master leaves
    ] {
        match change {
            0 => master.hz.store(f64::to_bits(hz), Ordering::Relaxed),
            1 => requests.set_mts(false),
            2 => {
                master.hz.store(f64::to_bits(hz), Ordering::Relaxed);
                requests.set_mts(true);
            }
            _ => master.hz.store(0, Ordering::Relaxed),
        }
        let blocks = render_until(&mut engine, hz);
        let last = blocks.last().unwrap();
        let cents = 1200.0 * (block_hz(last) / hz).log2();
        assert!(
            cents.abs() < 0.1,
            "{hz} Hz: {cents} cents after {} blocks",
            blocks.len()
        );
        // Phase-continuous: no step at a block boundary beyond the steps inside the blocks.
        for pair in blocks.windows(2) {
            for channel in 0..2 {
                let (a, b) = (&pair[0][channel], &pair[1][channel]);
                let inside = max_step(a).max(max_step(b));
                assert!((b[0] - a[511]).abs() <= inside * 1.001);
            }
        }
    }
}

/// T-047 D4: note edits reach the engine through the worker like settings; a burst coalesces,
/// equal edits publish nothing, and a rebuild with edits stays a matter of milliseconds.
#[test]
fn worker_applies_note_edits_and_coalesces_a_drag() {
    use crate::dsp::edits::{NoteEdits, NoteField};
    let mut engine = PianoEngine::new(
        &PianoModelV8::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../models/piano/salamander-c5/2026-12-18"),
        )
        .unwrap(),
    )
    .unwrap();
    let requests = Arc::new(SettingsRequests::default());
    engine.activate(RATE, requests.clone()).unwrap();
    let stats = engine
        .core
        .measured()
        .worker
        .as_ref()
        .unwrap()
        .stats
        .clone();
    let generation = requests.generation();
    requests.set_note_edits(&NoteEdits::default());
    assert_eq!(
        requests.generation(),
        generation,
        "unchanged edits publish nothing"
    );
    let mut edits = NoteEdits::default();
    let start = Instant::now();
    for i in 0..100 {
        edits.set(60, NoteField::Contact, 1.0 + i as f32 * 0.005);
        requests.set_note_edits(&edits);
    }
    while engine.core.measured().set.contact[39] != 1.495_f32 as f64
        && start.elapsed() < Duration::from_secs(10)
    {
        block(&mut engine);
        thread::sleep(Duration::from_micros(100));
    }
    let builds = stats.built.load(Ordering::Relaxed);
    eprintln!(
        "note edits: {:?}, {builds} builds per 100 requests",
        start.elapsed()
    );
    assert_eq!(
        engine.core.measured().set.contact[39],
        f64::from(1.0 + 99.0 * 0.005_f32)
    );
    assert!((1..10).contains(&builds));
    let model = Arc::clone(&engine.core.measured().model);
    let built = Instant::now();
    let _ = CoeffSet::build(&model, RATE, &Settings::default(), None, Some(&edits));
    let took = built.elapsed();
    if took > Duration::from_millis(10) {
        eprintln!("warning: a rebuild with note edits took {took:?}");
    }
}

/// T-068 review regression (GLM F2): changing string edits on a `measured-modal` engine must
/// not wake the worker into rebuilding an identical `CoeffSet`.
#[test]
fn measured_worker_ignores_string_edits() {
    use crate::dsp::{StringEdits, StringField};
    let mut engine = partial(C4);
    let requests = Arc::new(SettingsRequests::default());
    engine.activate(RATE, Arc::clone(&requests)).unwrap();
    let mut edits = StringEdits::default();
    edits.set(60, 0, StringField::Detune, 25.0);
    requests.set_string_edits(&edits);
    assert!(requests.refresh_sync(Duration::from_secs(10)));
    let built = engine
        .core
        .measured()
        .worker
        .as_ref()
        .unwrap()
        .stats
        .built
        .load(Ordering::Relaxed);
    assert_eq!(
        built, 0,
        "measured worker rebuilt {built} times on string edit"
    );
}

/// T-047: the contact factor lengthens the key's hammer contact at the strike.
#[test]
fn contact_factor_scales_the_contact_length() {
    let mut engine = partial(C4);
    engine.event(STRIKE);
    let len = engine.core.measured().keys[39].len;
    let model = Arc::clone(&engine.core.measured().model);
    let longer = Settings {
        contact: 2.0,
        ..Settings::default()
    };
    engine.prepare_settings(RATE, longer, None, None, None);
    engine.event(STRIKE);
    assert!((engine.core.measured().keys[39].len - 2.0 * len).abs() < 1e-9);
    drop(model);
}

/// T-065 (review): the attack's voice rises over the same contact as the modes, the editor's
/// contact factor included.
#[test]
fn attack_follows_the_edited_contact_length() {
    let model = PianoModelV8::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5/2026-12-18"),
    )
    .unwrap();
    let mut engine = PianoEngine::new(&model).unwrap();
    engine.prepare(RATE, 512);
    for factor in [1.0, 2.0] {
        let settings = Settings {
            contact: factor,
            ..Settings::default()
        };
        engine.prepare_settings(RATE, settings, None, None, None);
        engine.event(STRIKE);
        let len = engine.core.measured().keys[39].len;
        assert!(len > 0.0);
        let bank = engine
            .core
            .measured()
            .noise_bank
            .as_ref()
            .expect("the model has an attack");
        assert_eq!(bank.contact_len(39), len, "factor {factor}");
    }
}

mod pedals;
mod sympathetic_spec;

/// Matching fundamentals let a lifted damper pick up energy while a resting one stays silent.
fn sympathetic_pair() -> PianoEngine {
    let source = partial(C4);
    let mut model = (*source.core.measured().model).clone();
    model.keys[39].modes[0].bridge_decay = DECAY;
    model.keys[40] = model.keys[39].clone();
    let mut engine = PianoEngine::from_model(model);
    engine.prepare(RATE, 512);
    engine
}

#[test]
fn isolated_strike_matches_zero_amount_and_pedal_wakes_an_unstruck_key() {
    let mut coupled = sympathetic_pair();
    let mut off = coupled.clone();
    off.set_sympathetic_amount(0.0);
    coupled.event(STRIKE);
    off.event(STRIKE);
    assert_eq!(block(&mut coupled), block(&mut off));
    coupled.event(Event::Sustain(1.0));
    off.event(Event::Sustain(1.0));
    assert_ne!(block(&mut coupled), block(&mut off));
    assert!(coupled.core.measured().keys[40].symp_active);
    assert_eq!(coupled.active_keys(), 1);
    assert!(!coupled.key_states().nth(40).unwrap().sounding);

    coupled.event(Event::Sustain(0.0));
    coupled.choke(60);
    assert!(coupled.is_active());
    assert!(block(&mut coupled)[0].iter().any(|&s| s != 0.0));
    coupled.choke(61);
    assert!(!coupled.is_active());
    assert_eq!(block(&mut coupled), [[0.0; 512]; 2]);
}

#[test]
fn sympathetic_amount_clamps_and_survives_silencing() {
    let mut engine = sympathetic_pair();
    assert_eq!(engine.sympathetic_amount(), 1.0);
    for (input, expected) in [
        (f32::NAN, 0.0),
        (-1.0, 0.0),
        (f32::INFINITY, 2.0),
        (0.5, 0.5),
    ] {
        assert_no_alloc(|| engine.set_sympathetic_amount(input));
        engine.reset();
        engine.event(Event::AllNotesOff);
        assert_eq!(engine.sympathetic_amount(), expected);
    }
}

#[test]
fn sympathetic_contact_and_ringing_survive_a_coefficient_swap() {
    let mut engine = sympathetic_pair();
    let mut control = engine.clone();
    let (audio, mut incoming, mut retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    for engine in [&mut engine, &mut control] {
        assert_no_alloc(|| {
            engine.event(Event::Sustain(0.5));
            engine.event(STRIKE);
            engine.render(&mut [0.0; 32], &mut [0.0; 32]);
        });
    }
    incoming.push(set(&engine, Settings::default())).unwrap();
    assert_eq!(block(&mut engine), block(&mut control));
    assert!(retired.pop().is_ok());
    assert!(engine.core.measured().keys[40].symp_active);
    assert!(engine.core.measured().state.ur.iter().all(|&x| x == 0.0));
    assert!(engine.core.measured().state.ui.iter().all(|&x| x == 0.0));
}

#[test]
fn sostenuto_allows_a_silent_held_key_to_pick_up_bridge_energy() {
    let mut engine = sympathetic_pair();
    // An acoustically silent held key after its activity falls below the threshold.
    engine.core.measured_mut().keys[40].held = true;
    engine.event(Event::Sostenuto(true));
    engine.event(Event::NoteOff { key: 61 });
    engine.event(STRIKE);
    block(&mut engine);
    assert!(engine.core.measured().keys[40].symp_active);
    assert!(!engine.core.measured().keys[40].active);
    engine.event(Event::Sostenuto(false));
    engine.choke(60);
    for _ in 0..128 {
        block(&mut engine);
    }
    assert!(!engine.is_active());
}

#[test]
fn release_survives_pruning_of_a_held_key_and_ignores_duplicate_offs() {
    let mut m = (*partial(C4).core.measured().model).clone();
    m.keys[39].modes[0].gain = [0.0; 4];
    m.noises = Some(super::super::attack::tests::noises());
    let mut engine = PianoEngine::from_model(m);
    engine.event(Event::NoteOn {
        key: 60,
        velocity: 0.5,
    });
    block(&mut engine);
    assert!(!engine.is_active());
    assert!(engine.core.measured().keys[39].held);
    assert!(!engine.core.measured().keys[39].struck);
    assert_eq!(engine.core.measured().keys[39].strike_vel, 63.5);
    assert_eq!(engine.core.measured().keys[39].hold_samples, 512);
    engine.event(Event::NoteOn {
        key: 60,
        velocity: 0.0,
    });
    assert!(engine.is_active());
    assert!(block(&mut engine)[0].iter().any(|&v| v != 0.0));
    engine.event(Event::NoteOff { key: 60 });
    assert!(!engine.is_active());
    assert_eq!(block(&mut engine), [[0.0; 512]; 2]);
}

#[test]
fn sustain_hysteresis_debounces_each_direction_independently() {
    let mut m = (*partial(C4).core.measured().model).clone();
    m.noises = Some(super::super::attack::tests::noises());
    let mut engine = PianoEngine::from_model(m);
    let at = |engine: &mut PianoEngine, travel| engine.event(Event::Sustain(travel));
    at(&mut engine, 0.39);
    assert!(!engine.is_active());
    at(&mut engine, 1.0);
    assert!(engine.is_active());
    assert!(block(&mut engine)[0].iter().any(|&v| v != 0.0));
    for travel in [0.38, 0.41, 0.33, 0.39] {
        at(&mut engine, travel);
        assert!(!engine.is_active());
    }
    at(&mut engine, 0.0);
    assert!(engine.is_active());
    block(&mut engine);
    at(&mut engine, 1.0);
    assert!(!engine.is_active(), "second down edge inside 40 ms");
    at(&mut engine, 0.0);
    assert!(!engine.is_active(), "second up edge inside 40 ms");
    for _ in 0..4 {
        block(&mut engine);
    }
    at(&mut engine, 1.0);
    assert!(engine.is_active(), "down edge after debounce interval");
    engine.reset();
    at(&mut engine, 1.0);
    assert!(engine.is_active(), "first edge after reset");
}

#[test]
fn zero_rise_pedal_breath_is_an_impulse_without_a_contact() {
    let mut m = (*partial(C4).core.measured().model).clone();
    m.keys[39].breath_excite_db = vec![-40.0];
    m.noises = Some(super::super::attack::tests::noises());
    let mut engine = PianoEngine::from_model(m);
    let b = engine.core.measured().set.key_modes(39).next().unwrap();
    engine.event(Event::Sustain(1.0));
    assert_eq!(engine.core.measured().state.zr[b], 0.01);
    assert_eq!(engine.core.measured().state.ur[b], 0.0);
    assert_eq!(engine.core.measured().keys[39].steps, 0);
    assert!(!engine.core.measured().keys[39].struck);
}

#[test]
fn pedal_breath_mid_hammer_contact_does_not_strand_pending_state_or_smear_attack() {
    // Regression (GLM P2 / Mistral #5): a key released mid-contact when pedal goes down must
    // neither strand pending `ur` (when rise_s == 0) nor smear the strike's contact (rise_s > 0).
    for rise_s in [0.0, 0.03] {
        let mut m = (*partial(C4).core.measured().model).clone();
        m.keys[39].contact_s = vec![0.004];
        m.keys[39].breath_excite_db = vec![-40.0];
        let mut noises = super::super::attack::tests::noises();
        noises.pedal_breath_rise_s = rise_s;
        m.noises = Some(noises);
        let mut engine = PianoEngine::from_model(m);
        engine.set_sympathetic_amount(0.0);
        let (mut l, mut r) = ([0.0f32; 32], [0.0f32; 32]);
        engine.event(STRIKE);
        engine.render(&mut l, &mut r); // 32 samples inside 176-sample contact
        let orig_len = engine.core.measured().keys[39].len;
        let orig_steps = engine.core.measured().keys[39].steps;
        engine.event(Event::NoteOff { key: 60 });
        engine.event(Event::Sustain(1.0));
        assert_eq!(
            engine.core.measured().keys[39].len,
            orig_len,
            "rise_s={rise_s}: contact smeared"
        );
        assert_eq!(
            engine.core.measured().keys[39].steps,
            orig_steps,
            "rise_s={rise_s}: contact steps clobbered"
        );
        engine.event(Event::Sustain(0.0));
        let (mut lb, mut rb) = ([0.0f32; 512], [0.0f32; 512]);
        for _ in 0..400 {
            engine.render(&mut lb, &mut rb);
        }
        assert!(
            !engine.is_active(),
            "rise_s={rise_s}: engine stranded active"
        );
    }
}

#[test]
fn non_finite_note_on_velocity_does_not_poison_engine_state() {
    // Regression (Mistral #2): NaN or infinite velocity must never inject NaN into ModeState.
    for vel in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut engine = partial(C4);
        engine.event(Event::NoteOn {
            key: 60,
            velocity: vel,
        });
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        engine.render(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|v| v.is_finite()), "vel={vel}");
        assert!(!engine.is_active(), "vel={vel}");
    }
}

mod noises_spec;

// ---------------------------------------------------------------------------------------------
// T-029 review regressions (H1, H2, M2, M4, M5, M7)
// ---------------------------------------------------------------------------------------------

fn at_level(level: crate::dsp::QualityLevel) -> Settings {
    Settings {
        quality: crate::dsp::QualitySettings {
            level,
            custom: QualityProfile::ULTRA,
        },
        ..Settings::default()
    }
}

/// The amplitude decay rate (1/s) between two consecutive 512-sample blocks of the test partial.
fn decay_rate(a: &[[f32; 512]; 2], b: &[[f32; 512]; 2]) -> f64 {
    let amp = |x: &[[f32; 512]; 2], i: usize| amplitude([x[0][i], x[1][i]]);
    (amp(a, 0) / amp(b, 0)).ln() * RATE / 512.0
}

/// Review M1: the exchange is wait-free `rtrb` both ways. When several builds wait, the audio
/// thread takes the newest in one pass and hands every superseded one (and the old current set)
/// to the worker to free; a full ring refuses a further build (the worker keeps it) instead of
/// replacing a queued one under the audio thread.
#[test]
fn the_newest_of_several_waiting_sets_wins() {
    let mut engine = partial(C4);
    let (audio, mut incoming, mut retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    let with_sustain = |engine: &PianoEngine, sustain: f32| {
        set(
            engine,
            Settings {
                sustain,
                ..Settings::default()
            },
        )
    };
    for sustain in [1.25, 1.5, 2.0] {
        incoming.push(with_sustain(&engine, sustain)).unwrap();
    }
    block(&mut engine);
    assert_eq!(engine.core.measured().set.settings.sustain, 2.0);
    let mut freed = 0;
    while retired.pop().is_ok() {
        freed += 1;
    }
    assert_eq!(freed, 3, "two superseded sets and the old current one");
    for _ in 0..INCOMING_CAPACITY {
        incoming.push(with_sustain(&engine, 3.0)).unwrap();
    }
    assert!(incoming.push(with_sustain(&engine, 4.0)).is_err());
    block(&mut engine);
    assert_eq!(engine.core.measured().set.settings.sustain, 3.0);
}

/// Review H1: a layout swap silences what sounds but keeps the pedals, the keys that are down
/// and the dampers the sostenuto holds. Afterwards a key released under the sustain pedal rings
/// at the free (undamped) rate.
#[test]
fn layout_swap_keeps_the_pedals_and_the_keys_down() {
    use crate::dsp::QualityLevel;
    let mut engine = partial(C4);
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.event(Event::Sustain(1.0));
    engine.event(Event::Soft(1.0));
    engine.event(STRIKE); // C4 down
    engine.event(Event::Sostenuto(true)); // catches C4
    engine.core.measured_mut().keys[41].held = true; // D4 down (no modes in this model), not caught
    block(&mut engine);
    let age = engine.core.measured().keys[39].hold_samples;
    assert!(age > 0);
    incoming
        .push(set(&engine, at_level(QualityLevel::Low)))
        .unwrap();
    // the 20 ms fade-out, then the swap
    for _ in 0..4 {
        block(&mut engine);
    }
    assert_eq!(
        engine.core.measured().set.quality,
        QualityProfile::LOW,
        "swapped"
    );
    assert_eq!(
        engine.pedals(),
        Pedals {
            sustain: 1.0,
            sostenuto: true,
            soft: 1.0,
        }
    );
    assert!(
        engine.core.measured().keys[39].held && engine.core.measured().keys[39].caught,
        "C4"
    );
    assert!(
        engine.core.measured().keys[41].held && !engine.core.measured().keys[41].caught,
        "D4"
    );
    assert!(
        engine.core.measured().keys[39].hold_samples > age,
        "C4's age was reset"
    );

    // Sustain still down: C4 struck again and released rings at the free rate, not damped.
    engine.event(Event::Sostenuto(false));
    engine.event(STRIKE);
    engine.event(Event::NoteOff { key: 60 });
    assert!(engine.key_states().nth(39).unwrap().undamped);
    block(&mut engine); // the hammer contact
    let (a, b) = (block(&mut engine), block(&mut engine));
    let rate = decay_rate(&a, &b);
    assert!(
        (rate / DECAY - 1.0).abs() < 0.05,
        "released under the pedal: decay {rate}, free {DECAY}, damped {}",
        2.0 * DECAY
    );
    // and lifting the pedal damps it
    engine.event(Event::Sustain(0.0));
    block(&mut engine);
    let (a, b) = (block(&mut engine), block(&mut engine));
    let rate = decay_rate(&a, &b);
    assert!((rate / (2.0 * DECAY) - 1.0).abs() < 0.05, "up: {rate}");
}

/// Review H1: a swap to another engine rate (Off → 48 kHz cap at 96 kHz) keeps the keys down
/// and rescales their ages to the new rate (release noises keep their length).
#[test]
fn rate_swap_keeps_held_keys_and_rescales_their_ages() {
    use crate::dsp::{EngineRateCap, QualityLevel};
    let mut engine = partial(C4);
    engine.prepare_settings(96_000.0, Settings::default(), None, None, None);
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.event(Event::Sustain(1.0));
    // D4 (no modes in this model) is down but silent, so the swap is immediate (no fade)
    engine.core.measured_mut().keys[41].held = true;
    block(&mut engine);
    assert!(!engine.is_active());
    assert_eq!(engine.core.measured().keys[41].hold_samples, 512);
    let capped = Settings {
        quality: crate::dsp::QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                engine_rate_cap: EngineRateCap::Hz48000,
                ..QualityProfile::ULTRA
            },
        },
        ..Settings::default()
    };
    incoming
        .push(Arc::new(CoeffSet::new(
            &engine.core.measured().model,
            96_000.0,
            &capped,
        )))
        .unwrap();
    engine.begin_block();
    assert_eq!(engine.engine_sample_rate(), 48_000.0);
    assert!(engine.core.measured().keys[41].held);
    assert_eq!(engine.core.measured().keys[41].hold_samples, 256);
    assert_eq!(engine.pedals().sustain, 1.0);
}

/// Two-mode fixture (C4 + 5 kHz): Low's 4 kHz cap drops the upper mode, so Ultra ↔ Low
/// changes the bank layout.
fn two_mode_c4() -> PianoEngine {
    let mut keys = vec![KeyModel::default(); KEYS];
    keys[39] = KeyModel {
        has_damper: true,
        modes: vec![
            Mode {
                freq: C4,
                decay: DECAY,
                bridge_decay: 0.0,
                damped: DECAY * 2.0,
                gain: [1.0, 0.0, 0.0, -1.0],
            },
            Mode {
                freq: 5000.0,
                decay: DECAY * 2.0,
                bridge_decay: 0.0,
                damped: DECAY * 4.0,
                gain: [0.25, 0.0, 0.0, -0.25],
            },
        ],
        excite_db: vec![0.0, -6.0],
        tilt_db_per_velocity: vec![0.0, 0.0],
        contact_s: vec![0.005],
        component: vec![],
        polarisation: vec![],
        partial: vec![1, 19],
        breath_excite_db: Vec::new(),
    };
    let mut engine = PianoEngine::from_model(PianoModel {
        keys,
        layers: vec![127.0],
        below_first_db_per_velocity: 0.5,
        attack: None,
        noises: None,
        log10_b: None,
    });
    engine.prepare(RATE, 512);
    engine
}

/// Review H2: a note struck during the 20 ms fade-out sounds on the new set once it is
/// installed (the host believes the key is down and sounding).
#[test]
fn a_strike_during_the_fade_sounds_on_the_new_set() {
    use crate::dsp::QualityLevel;
    let mut engine = two_mode_c4();
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.event(STRIKE);
    engine.event(Event::NoteOff { key: 60 });
    block(&mut engine);
    incoming
        .push(set(&engine, at_level(QualityLevel::Low)))
        .unwrap();
    engine.begin_block();
    assert_eq!(engine.fade, Fade::Out, "fixture: the fade started");
    engine.render_segment(&mut [0.0; 128], &mut [0.0; 128]);
    engine.event(Event::NoteOn {
        key: 60,
        velocity: 0.8,
    });
    engine.render_segment(&mut [0.0; 128], &mut [0.0; 128]);
    engine.end_block();
    for _ in 0..3 {
        assert_no_alloc(|| engine.render(&mut [0.0; 512], &mut [0.0; 512]));
    }
    assert_eq!(
        engine.core.measured().set.quality,
        QualityProfile::LOW,
        "swapped"
    );
    assert_eq!(engine.fade, Fade::Idle);
    let ks = engine.core.measured().keys[39];
    assert!(ks.held && ks.struck && ks.active);
    let out = block(&mut engine);
    let level = out[0].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(level > 1e-3, "the strike of the fade is silent ({level})");
    // the key's release still works
    engine.event(Event::NoteOff { key: 60 });
    assert!(!engine.core.measured().keys[39].held);
}

/// Review H2: a set built for offline rendering installs at once, even while a tail rings: a
/// strike in the very next block renders at Ultra from its first sample, exactly as a fresh
/// Ultra engine would.
#[test]
fn an_offline_set_installs_without_the_fade() {
    use crate::dsp::QualityLevel;
    let mut engine = two_mode_c4();
    engine.prepare_settings(RATE, at_level(QualityLevel::Low), None, None, None);
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    engine.event(STRIKE);
    engine.event(Event::NoteOff { key: 60 });
    block(&mut engine);
    assert!(engine.is_active(), "fixture: a tail rings");
    let mut ultra = set(&engine, Settings::default());
    Arc::get_mut(&mut ultra).unwrap().offline = true;
    incoming.push(ultra).unwrap();
    engine.begin_block();
    assert_eq!(
        engine.core.measured().set.quality,
        QualityProfile::ULTRA,
        "at once"
    );
    assert_eq!(engine.fade, Fade::Idle);
    let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
    engine.event(STRIKE);
    engine.render_segment(&mut l, &mut r);
    engine.end_block();

    let mut fresh = two_mode_c4();
    fresh.event(STRIKE);
    let want = block(&mut fresh);
    for (got, want) in [l, r].iter().zip(&want) {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() <= 1e-6, "{g} vs {w}");
        }
    }
}

/// Review M2: a layout change reverted during its fade-out cancels the swap and ramps the level
/// back up over the fade instead of jumping to full level (a click).
#[test]
fn a_layout_change_reverted_mid_fade_ramps_back_without_a_click() {
    use crate::dsp::QualityLevel;
    const N: usize = 64;
    let mut engine = two_mode_c4();
    let mut control = engine.clone();
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    let ultra_hash = engine.core.measured().set.layout_hash;
    let mut heard: Vec<f32> = Vec::new();
    let mut quiet: Vec<f32> = Vec::new();
    let mut run = |engine: &mut PianoEngine, control: &mut PianoEngine, blocks: usize| {
        for _ in 0..blocks {
            let (mut l, mut r) = ([0.0; N], [0.0; N]);
            assert_no_alloc(|| engine.render(&mut l, &mut r));
            heard.extend_from_slice(&l);
            let (mut l, mut r) = ([0.0; N], [0.0; N]);
            control.render(&mut l, &mut r);
            quiet.extend_from_slice(&l);
        }
    };
    engine.event(STRIKE);
    control.event(STRIKE);
    run(&mut engine, &mut control, 8);
    incoming
        .push(set(&engine, at_level(QualityLevel::Low)))
        .unwrap();
    run(&mut engine, &mut control, 4); // about 5 ms into the 20 ms fade
    assert_eq!(engine.fade, Fade::Out, "fixture: mid fade");
    incoming.push(set(&engine, Settings::default())).unwrap();
    run(&mut engine, &mut control, 30);
    assert_eq!(engine.fade, Fade::Idle, "the level is back");
    assert_eq!(
        engine.core.measured().set.layout_hash,
        ultra_hash,
        "the old layout stayed"
    );
    assert!(
        engine.core.measured().keys[39].active,
        "the note kept sounding"
    );
    let max_step = |x: &[f32]| {
        x.windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    };
    let (got, reference) = (max_step(&heard[8 * N..]), max_step(&quiet[8 * N..]));
    assert!(
        got <= 1.1 * reference,
        "click at the reverted swap: step {got} vs {reference}"
    );
}

/// Review M4: the quality's cull level (−60 dB at Low) trims trailing chunks only; the key
/// itself rings on below it and retires at the activity threshold, as at Ultra.
#[test]
fn the_cull_level_never_retires_a_whole_key() {
    use crate::dsp::QualityLevel;
    let mut engine = partial(C4);
    engine.prepare_settings(RATE, at_level(QualityLevel::Low), None, None, None);
    engine.event(STRIKE); // held: free decay at DECAY
    // 1.2 s: e^(−9.6) ≈ −83 dB, below the −60 dB cull level, far above −110 dBFS
    for _ in 0..(1.2 * RATE / 512.0) as usize {
        block(&mut engine);
    }
    let mut bound = 0.0f32;
    for i in engine.core.measured().set.rest_spans[39].range() {
        bound += engine.core.measured().set.gain_abs[i]
            * (engine.core.measured().state.zr[i].abs() + engine.core.measured().state.zi[i].abs());
    }
    let ks = engine.core.measured().keys[39];
    assert!(
        bound < 1e-3 * ks.peak_bound,
        "fixture: {bound} not 60 dB below {}",
        ks.peak_bound
    );
    assert!(
        bound > ACTIVITY_THRESHOLD,
        "fixture: {bound} below the threshold"
    );
    assert!(
        ks.active && ks.struck,
        "the key was retired at the cull level"
    );
    assert!(block(&mut engine)[0].iter().any(|&s| s != 0.0));
}

/// Review M5: the adaptive controller observes the load once per host block, however many
/// segments the block was split into (a dense MIDI block used to count each 1-sample segment
/// as a whole, nearly free block's worth of load).
#[test]
fn adaptive_load_is_observed_once_per_host_block() {
    use crate::dsp::QualityLevel;
    let mut engine = partial(C4);
    engine.prepare_settings(RATE, at_level(QualityLevel::Low), None, None, None);
    assert!(engine.adaptive.enabled, "fixture: Low adapts");
    engine.event(STRIKE);
    let before = engine.adaptive.observations;
    // 16 segments, eight of them a single sample, 512 frames in all
    let sizes = [1, 1, 1, 1, 1, 1, 1, 1, 63, 63, 63, 63, 63, 63, 63, 63];
    assert_eq!(sizes.iter().sum::<usize>(), 512);
    let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
    assert_no_alloc(|| {
        engine.begin_block();
        let mut at = 0;
        for n in sizes {
            engine.render_segment(&mut l[at..at + n], &mut r[at..at + n]);
            engine.event(Event::Soft(0.0));
            at += n;
        }
        engine.end_block();
    });
    assert_eq!(engine.adaptive.observations, before + 1);
    // a host that leaves the block open: the next block closes it, still once
    engine.begin_block();
    for n in sizes {
        engine.render_segment(&mut l[..n], &mut r[..n]);
    }
    engine.begin_block();
    assert_eq!(engine.adaptive.observations, before + 2);
    // and `render` is one block
    block(&mut engine);
    assert_eq!(engine.adaptive.observations, before + 3);
}

/// Review M7: the ¼-rate sympathetic prefix returns to the engine rate through a windowed-sinc
/// interpolator; a 1 kHz partial's images at 11 and 13 kHz (48 kHz engine) lie more than 65 dB
/// below it (linear interpolation left them 42 dB down).
#[test]
fn quarter_rate_prefix_images_are_65_db_down() {
    use crate::dsp::{QualityLevel, SympatheticRate};
    let rate = 48_000.0;
    // a bridge-coupled 1 kHz partial: it belongs to the sympathetic prefix
    let mut model = (*partial(1000.0).core.measured().model).clone();
    model.keys[39].modes[0].bridge_decay = DECAY;
    let mut engine = PianoEngine::from_model(model);
    let quarter = Settings {
        quality: crate::dsp::QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                sympathetic_partials: 4,
                sympathetic_fmax_hz: 2000.0,
                sympathetic_rate: SympatheticRate::Quarter,
                ..QualityProfile::ULTRA
            },
        },
        ..Settings::default()
    };
    engine.prepare_settings(rate, quarter, None, None, None);
    assert_eq!(
        engine.core.measured().set.symp_rate_div,
        4,
        "fixture: the ¼-rate path"
    );
    assert!(
        !engine.core.measured().set.symp_ranges[39].is_empty(),
        "fixture: 1 kHz in the prefix"
    );
    engine.event(STRIKE);
    for _ in 0..8 {
        block(&mut engine);
    }
    let mut x = Vec::with_capacity(8192);
    while x.len() < 8192 {
        x.extend_from_slice(&block(&mut engine)[0]);
    }
    let n = x.len() as f64;
    let magnitude = |hz: f64| {
        let k = 2.0 * (2.0 * std::f64::consts::PI * hz / rate).cos();
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for (i, &v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n).cos();
            let s0 = f64::from(v) * w + k * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - k * s1 * s2).max(0.0).sqrt()
    };
    let fundamental = magnitude(1000.0);
    for image in [11_000.0, 13_000.0] {
        let down = 20.0 * (fundamental / magnitude(image).max(1e-300)).log10();
        eprintln!("¼-rate image at {image} Hz: -{down:.1} dB");
        assert!(down > 65.0, "image at {image} Hz only {down:.1} dB down");
    }
}

#[test]
fn pedal_breath_only_wakes_breath_prefix_and_preserves_ringing_keys() {
    use crate::dsp::QualityLevel;
    // Build a key with 2*PAD rest modes: 1 slow-decaying breath mode + 20 non-breath modes
    // (some slower, some faster) so breath_rest_len == PAD < rest_spans[k].len == 2*PAD.
    let mut m = (*partial(440.0).core.measured().model).clone();
    let base_mode = m.keys[39].modes[0];
    let n_modes = 24;
    m.keys[39].modes = (0..n_modes)
        .map(|i| Mode {
            freq: 100.0 * (i + 1) as f64,
            decay: 0.2 + 0.3 * i as f64,
            damped: 10.0 + 0.5 * i as f64,
            bridge_decay: 0.0,
            gain: base_mode.gain,
        })
        .collect();
    m.keys[39].excite_db = vec![-20.0; m.layers.len() * n_modes];
    m.keys[39].partial = (1..=n_modes as u16).collect();
    m.keys[39].component = vec![0; n_modes];
    m.keys[39].polarisation = vec![0; n_modes];
    // Give only the fastest-decaying mode (last before breath-first sort) breath excitation.
    m.keys[39].breath_excite_db = vec![-200.0; n_modes];
    m.keys[39].breath_excite_db[n_modes - 1] = -35.0;
    let mut noises = crate::dsp::attack::tests::noises();
    noises.pedal_breath_rise_s = 0.03;
    m.noises = Some(noises);

    let mut settings = Settings::default();
    settings.quality.level = QualityLevel::Low;

    // 1. Fresh pedal-down wakes only breath_rest_len == PAD (not full 2*PAD) and matches full render.
    let mut fast = PianoEngine::from_model(m.clone());
    fast.prepare_settings(48_000.0, settings, None, None, None);
    assert_eq!(fast.core.measured().set.rest_spans[39].len, 2 * PAD);
    assert_eq!(fast.core.measured().set.breath_rest_len[39], PAD);
    let mut full = fast.clone();
    fast.event(Event::Sustain(1.0));
    full.event(Event::Sustain(1.0));
    assert_eq!(fast.core.measured().keys[39].active_rest_len, PAD);
    full.core.measured_mut().keys[39].active_rest_len =
        full.core.measured_mut().set.rest_spans[39].len;
    for _ in 0..8 {
        assert_eq!(block(&mut fast), block(&mut full));
    }

    // 2. Pedal-down while a previously released key is still ringing preserves its active_rest_len.
    let mut ring = PianoEngine::from_model(m);
    ring.prepare_settings(48_000.0, settings, None, None, None);
    ring.event(STRIKE);
    // Advance past hammer contact, release key, confirm still ringing with full 2*PAD active.
    for _ in 0..3 {
        block(&mut ring);
    }
    ring.event(Event::NoteOff { key: 60 });
    assert!(
        ring.core.measured().keys[39].active
            && !ring.core.measured().keys[39].held
            && !ring.core.measured().keys[39].in_contact()
    );
    let before = ring.core.measured().keys[39].active_rest_len;
    assert!(
        before > PAD,
        "expected ringing rest span > PAD, got {before}"
    );
    ring.event(Event::Sustain(1.0));
    assert_eq!(
        ring.core.measured().keys[39].active_rest_len,
        before,
        "pedal_breath must not shrink an already-ringing key's active_rest_len"
    );
}

#[test]
fn dedicated_pool_overlap_matches_serial_across_quarter_rate_muted_idle_and_separate_attack() {
    use crate::dsp::QualityLevel;
    use crate::dsp::attack::AttackModel;

    let mut base_model = (*partial(440.0).core.measured().model).clone();
    for k in [36usize, 39, 43, 48] {
        base_model.keys[k] = base_model.keys[39].clone();
        base_model.keys[k].modes[0].freq = 220.0 * 2f64.powf((k as f64 - 36.0) / 12.0);
        base_model.keys[k].modes[0].bridge_decay = DECAY;
        base_model.keys[k].breath_excite_db = vec![-35.0];
    }
    let noises = crate::dsp::attack::tests::noises();
    base_model.noises = Some(noises.clone());
    // Separate attack grid (2 bands vs noises' 1 band) exercises separate_attack in overlap mode.
    let sep_attack = AttackModel {
        keys: vec![48, 72],
        bands: vec![1000.0, 4000.0],
        step_s: 0.002,
        points: 4,
        channels: 1,
        layers: 1,
        velocity_knots: vec![64.0],
        power_db: vec![-25.0; 2 * 2 * 4],
    };

    for (use_sep, level) in [
        (false, QualityLevel::Medium),
        (true, QualityLevel::Medium),
        (false, QualityLevel::Low),
    ] {
        let mut m = base_model.clone();
        if use_sep {
            m.attack = Some(sep_attack.clone());
        } else {
            m.attack = Some(AttackModel {
                bands: noises.bands.clone(),
                power_db: vec![-25.0; 2 * 4],
                ..sep_attack.clone()
            });
        }
        let mut settings = Settings::default();
        settings.quality.level = level;

        let mut serial = PianoEngine::from_model(m.clone());
        serial.prepare_settings(48_000.0, settings, None, None, None);
        let mut par = PianoEngine::from_model(m);
        par.prepare_settings(48_000.0, settings, None, None, None);
        par.set_threads(4).unwrap();
        par.set_parallel_min_work(1);

        // 1. No active keys, only pedal-up noise active (render_mode_group returns early).
        for e in [&mut serial, &mut par] {
            e.event(Event::Sustain(1.0));
            e.event(Event::Sustain(0.0));
        }
        let (a, b) = (block(&mut serial), block(&mut par));
        for ch in 0..2 {
            for i in 0..512 {
                assert!(
                    (a[ch][i] - b[ch][i]).abs() <= 1e-6,
                    "idle/pedal-up {level:?} sep={use_sep} ch={ch} i={i}: {} vs {}",
                    a[ch][i],
                    b[ch][i]
                );
            }
        }

        // 2. Chord + sustain pedal + release (active modes + active noise, incl. quarter-rate prefix on Medium).
        for e in [&mut serial, &mut par] {
            e.event(Event::Sustain(1.0));
            for key in [57u8, 60, 64, 69] {
                e.event(Event::NoteOn { key, velocity: 0.8 });
            }
        }
        for blk in 0..6 {
            if blk == 2 {
                for e in [&mut serial, &mut par] {
                    e.event(Event::NoteOff { key: 60 });
                    e.event(Event::NoteOff { key: 64 });
                }
            }
            // Muted mechanical voices on blocks 4..6 (work_estimate == 0 once attack expires).
            if blk == 4 {
                for e in [&mut serial, &mut par] {
                    e.set_release_noise_amount(0.0);
                    e.set_pedal_noise_amount(0.0);
                }
            }
            let (a, b) = (block(&mut serial), block(&mut par));
            for ch in 0..2 {
                for i in 0..512 {
                    assert!(
                        (a[ch][i] - b[ch][i]).abs() <= 1e-5,
                        "blk={blk} {level:?} sep={use_sep} ch={ch} i={i}: {} vs {}",
                        a[ch][i],
                        b[ch][i]
                    );
                }
            }
        }
        assert!(par.core.measured().noise_bank.is_some());
    }
}

mod room;
