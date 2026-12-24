---
title: "Repository audit 2026-12-22 — where the piano takes shortcuts, what is slow or broken, what to restructure"
---
# Repository audit 2026-12-22 — where the piano takes shortcuts, what is slow or broken, what to restructure

> [!info] What this is
> A review of commit `06c6330` by one reviewer, with no code changed. **Not yet reviewed by a second family.** Each finding says how it is known: **reproduced** (a temporary test or benchmark showed it), **read** (follows from the code or a model file) or **estimate**. The tasks T-118 to T-132 come from here; all are proposals.

## In short

- **The shipped piano is a fitted replay, not a simulation.** The measured model reproduces the recorded notes well (4.61 dB) but has no hammer, no moving damper and one fixed phase per partial. The physical model has the mechanisms and is further from the recordings (6.00 dB), above all because **all 88 keys push on one point of the soundboard**.
- **Nobody has judged it by ear in a documented test.** Six blinded packs are prepared; the vault holds no result for any of them. This is the cheapest missing information and it should decide the order of everything below.
- **Two bugs are audible today:** notes lost under the pedal during a quality change, and notes up to 34 dB too loud after a model switch.
- **CI is red** on `main`, because of two tests, not because of the product.
- **Speed:** the shipped model is cheap. The coupled physical engine is the problem, because it solves the bridge in every sample.
- **Refactoring:** yes, but only inside the piano crate, and before the next model kind or instrument. The outer structure holds.

**Since then:** bugs 1–4 and 7 are fixed and dual-family reviewed ([[t-118-notes-across-engine-swaps|T-118]], [[t-119-midi-and-clap-conformance|T-119]]); bug 6 is fixed and dual-family reviewed ([[t-132-green-gates-on-every-machine|T-132]], closed after 3 green CI pushes on `main`). The text below describes `06c6330`.

**Suggested order:** T-132, T-118, T-119 (small, bugs) → the listening tests → T-122 with T-121 (structure and reverb) → T-129 → T-126 → the rest.

## Bugs

| # | Finding | Known by | Task |
| --- | --- | --- | --- |
| 1 | A note struck and released under the pedal within the 20 ms fade of a quality or engine-rate change is silent afterwards, on both cores. `Event::NoteOff` clears its pending strike (`crates/piano/src/dsp/engine.rs`, `fade_strikes`). Held notes survive (−16.5 dB) | reproduced | [[t-118-notes-across-engine-swaps\|T-118]] |
| 2 | After a model switch the new engine starts at gain 1 and glides to the set *Gain* over 20 ms, while the notes of the fade are struck again (`crates/instrument/src/swap.rs`, `install`). Peak against the loudest block before: +3.8 dB at *Gain* −6 dB, **+34 dB at −40 dB** | reproduced | [[t-118-notes-across-engine-swaps\|T-118]] |
| 3 | CC 123 (All Notes Off) cuts all sound and lifts the pedals like CC 120; CC 124–127 and CC 88 are ignored | read | [[t-119-midi-and-clap-conformance\|T-119]] |
| 4 | No CLAP `tail` extension, and the VST3 wrapper then reports no tail: hosts may cut the ringing at the end of a bounce. No host was tried | read | [[t-119-midi-and-clap-conformance\|T-119]] |
| 5 | The standalone app plays all MIDI at block boundaries: up to 2.7 ms of jitter at 128 frames, 4 ms at 192 | read | [[t-120-standalone-midi-timing\|T-120]] |
| 6 | CI red at `06c6330`: a Julia test compares a Float64 exactly that differs in the last bit between CPUs (also here), and a Rust test gives a worker thread 50 ms | reproduced / CI log | [[t-132-green-gates-on-every-machine\|T-132]] |
| 7 | A note choke on the physical engine leaves the key's phantom resonators ringing for up to half a second, below the board's own ring | reproduced, minor | [[t-119-midi-and-clap-conformance\|T-119]] |

## Where the sound is approximated

Ordered by how much I expect it to matter. Apart from the cited scores, that order is a judgement.

### Soundboard

- **One bridge point (physical).** `soundboard.bridge_mu` has one value per board mode, `out_gain` one per microphone and mode; neither depends on the key. Colour, coupling and stereo position cannot follow the key, and there is no bass bridge. [[t061-validation|T-061 validation]] names this as a main cause of the remaining gap; no task existed. → [[t-126-bridge-and-radiation-per-key|T-126]]
- **Few reacting modes.** Only 11 of 334 board modes (3–5 in the literature pianos) react on the strings; the others are driven one way. → T-126
- **60 partials per string (physical).** The measured model got up to 105 in [[t-109-missing-string-energy|T-109]], because A0–D#1 lacked 8–21 dB above 2 kHz. The physical models still stop at 60, 2.2 kHz at A0. Add this to T-109's remaining work.
- **No lid, no microphone position,** although Spec 001 asks for both. The measured model has Salamander's microphones and room baked in. → [[t-128-lid-and-microphone-position|T-128]]

### Strings and hammer

- **Measured model: linear and frozen.** Each partial has fixed decays and a fixed complex gain. Between six recorded velocities only levels are interpolated. Loudness does not change decay or pitch, there are no phantom partials, and the soft pedal is a lower velocity rather than two strings instead of three.
- **Physical model:** linear strings, phantom partials one way (at most four modes per key), a hammer without shank. No pitch glide, no duplex scale. Their size in the recordings is unknown. → [[t-131-duplex-scale-and-pitch-glide|T-131]]
- **Attack.** Everything the partials miss is third-octave noise with 10 ms steps, the two channels uncorrelated. It has the right power but not the waveform of a knock.
- **Repetition.** Two equal strikes from rest are identical: their difference is −221 dB (measured) and −216 dB (physical). → [[t-130-strike-to-strike-variation|T-130]]

### Dampers

- Damping switches at once on note-off, a half pedal blends every partial by the same rule, all keys' dampers act together, and the note-off velocity is dropped. `after_release` is among the largest excess errors on MAESTRO (+2.0 dB measured, +2.6 dB physical). → [[t-127-damper-motion-and-release-velocity|T-127]]
- *Sympathetic resonance* on the measured model uses a coupling constant (0.25) that was set, not fitted, on partials 1–16 below 4 kHz.

### Room

- **Mono input.** The room gets $(L+R)/2$. At velocity 80, over one second per key, that sum lies below the stereo energy by:

| Model | least | median | most |
| --- | ---: | ---: | ---: |
| measured (shipped) | 0.4 dB | 2.3 dB | 13.8 dB |
| physical | 0.2 dB | 1.4 dB | 11.2 dB |

In the shipped model F6–G6, D7–E7 and G#7–A#7 lose 11–14 dB, the keys beside them 0–5 dB: single keys nearly drop out of the room, and out of any mono playback. *Reproduced.*

- A single synthetic room, static, without size, decay or pre-delay; the fit missed 18 of 48 limits on its last holdout, 12 of 16 for clarity ([[t-076-room-response|T-076]]). It comes on top of the room in the recordings.
- → [[t-121-reverb-crate|T-121]]: a reverb crate of its own, in stereo, for all instruments.

### Checked and not a problem

- **The live hammer.** Ultra without oversampling against Reference, 15 notes from C2 to C8: within about 1 dB in most octave bands from 0.5 to 16 kHz, at most 2.4 dB in the 500 Hz band of C7, where there is little energy.
- **Hammer speeds.** The fitted range 0.38–6.36 m/s is plausible.
- **Repeated strikes.** I expected the measured model to pile up energy because no hammer damps the string. After 16 strikes 120 ms apart it gains at most 4.4 dB (C2), the physical model up to 6.8 dB. MAESTRO's `restrike` context shows no excess error either.

## Evaluation

- **No listening result.** Packs exist for T-022, T-061, T-070, T-091, T-092 and T-094, and `docs/evaluation/` contains no listening report. Spec 001's acceptance (*judged "piano" in blind listening*) is open.
- **The scores do not see everything.** The spectral distance adds the power of both channels and ignores phase; the partial scores use the louder channel of each recording. Notes are scored for 2 s. Chords and repetition are judged only on MAESTRO, which is another piano in another room.
- **The shipped model's 4.61 dB is flattering:** its five "held-out" keys were in its fit ([[modelling-toolbox|Modelling toolbox]] says so in a footnote).
- **No regression check** on sound or speed; golden vectors only prove that Rust equals Julia. → [[t-125-sound-and-speed-regression-check|T-125]]

## Performance

Measured on a **shared cloud VM** (Intel Xeon 2.3 GHz, 4 vCPU), not on target hardware: 48 kHz, 64-sample blocks (budget 1.333 ms), Ultra, 40-key pedalled passage of 3 s, one thread. Two runs, or three where the mean is concerned. Worst blocks include the VM's own interruptions. The desktop figures are in [[modelling-toolbox|Modelling toolbox]]; the Pi 3 was not available.

| Model | Mean block | Worst block | First block of a 10-note chord, median / p98.5 |
| --- | ---: | ---: | ---: |
| measured (shipped) | 65–68 µs | 0.4–2.8 ms | 0.17 / 0.22 ms |
| physical | 590–596 µs | 2.4–3.4 ms | 1.10 / 1.34 ms |
| physical, uncoupled | 165–188 µs | 1.2 ms | 0.37 / 0.59 ms |

- **The per-sample bridge is the bottleneck.** The coupled engine visits 15,930 partials twice in every sample. Four threads helped on the desktop (RTF 0.282 → 0.164); here they **doubled** the mean block (595 → 1119 µs, worst 15 ms, one run), because the threads meet in every sample. An exact solution per block should remove both problems (*estimate*). → [[t-129-exact-block-wise-bridge|T-129]]
- **Not problems, measured:** ten note-ons 9–18 µs; a complete rebuild of the coefficients 6–7 ms, on the worker thread; the convolver 242 ns per sample (1.2 % of a core) for a 1.5 s room.
- **Adaptive quality** depends on the measured load, so High, Medium and Low do not render the same samples twice while playing live. Offline rendering is not affected.
- **Both room engines are built** even with the room off: memory and activation time only. → T-121
- **The gates are slow:** 1163 Rust tests took 17.7 minutes on three threads, in debug builds and with release builds inside one test. Cheap to improve with `opt-level = 1` for the DSP crates in the dev profile (*estimate*).

## Refactoring

**Good as it is:** the `Instrument`/`Engine` traits, model manager and swap slot, `crates/params`, the generic editor shell, one plugin for all, and Julia and Rust sharing only model files.

**In the way of the next kinds and instruments:**

| Where | Problem | Task |
| --- | --- | --- |
| `piano/src/dsp/engine.rs` (2086 lines) | Both kinds in one type; 28 methods ask `self.physical`. Up to ten planned kinds (T-097–T-106) would multiply that | [[t-122-engine-structure-before-new-kinds\|T-122]] |
| `attack.rs` (2877), coefficient exchange, adaptive quality | Useful to every instrument, but inside the piano | T-122 |
| Room inside `PianoEngine`, room constants in the `Instrument` trait | Contradicts ADR-0010, item 2 | T-121, T-122 |
| `model_file.rs` (2230 lines) | Generic reader and piano format mixed | T-122 |
| Fade and strike replay twice (`engine.rs`, `swap.rs`) | Bugs 1 and 2: each copy has one of them | T-118 |
| `instruments_dsp::Event` | Piano only: no pitch bend, pressure, release velocity, manuals or expression | [[t-123-events-for-the-next-instruments\|T-123]] |
| MIDI translation twice (plugin, standalone) | Has to be changed in two places | T-123 |

Do T-122 before the first of T-097–T-106 or T-031. A larger rewrite is not worth it: the electric piano, Hammond and pipe organ have no spec yet, so a general framework would be guesswork.

## Features that were missing from the backlog

- **Reverb crate** with stereo, impulse-response files, size and decay: [[t-121-reverb-crate|T-121]].
- **Recording, MIDI playback and offline render** in the standalone app: [[t-124-standalone-recorder-and-player|T-124]].
- **Release velocity, note expressions, MPE:** [[t-123-events-for-the-next-instruments|T-123]], [[t-127-damper-motion-and-release-velocity|T-127]].
- **Lid, microphones, separate outputs:** [[t-128-lid-and-microphone-position|T-128]].

Considered and left out as too small or too early: undo in the editor, an equaliser, a guided velocity calibration (*Hardest touch* and the MAESTRO preset cover most of it).

## What was run

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: clean. `cargo nextest run`: 1163 passed, 8 skipped. Julia `Pkg.test()`: 175,734 passed, **1 failed** (bug 6).
- Not run: bundle and validators (no plugin code changed), the GUI test, a DAW, the Pi 3, the T-022 and T-066 scores (their numbers are quoted) and any listening.
- Read only in part: the Julia fitting code, the web remote, the editor and the packaging. This audit says nothing about their correctness.
- The temporary tests are not in the repository; the tasks describe each case well enough to rebuild it as a regression test.
