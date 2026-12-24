---
title: "Plugin formats — CLAP first, VST3 alongside, AU through a wrapper"
---
# Plugin formats — CLAP first, VST3 alongside, AU through a wrapper

> [!info] As of November 2026
> Formats and frameworks move. Re-check this page before decisions that depend on it.

## Formats

| Format | Licence | Hosts | Fit for Rust |
| --- | --- | --- | --- |
| **CLAP** | MIT, open | Bitwig, Reaper, FL Studio, Studio One, MultitrackStudio, many others; **not** Ableton Live or Logic | Excellent: a plain C ABI, no C++ classes, threading rules written into the spec. Polyphonic modulation and per-note expression are first-class — valuable for instruments. |
| **VST3** | MIT since SDK 3.8 (Oct 2025); GPLv3/proprietary dual licence before | Nearly every DAW on Windows/macOS/Linux except Logic | Good via bindings. The licence change removes the old GPL problem — but check which bindings a framework uses (older `vst3-sys` is GPL; the newer `vst3` crate is MIT). |
| **AU v2 / AUv3** | Apple | Logic Pro, GarageBand, (MainStage), iOS hosts | No mature native Rust path. Use the CLAP → AU wrapper (`clap-wrapper`). |
| **LV2** | ISC | Linux hosts (Ardour, Carla, Qtractor) | Possible (`lv2` crates) but little maintained; CLAP and VST3 already cover Linux. |
| **VST2** | No new licences since 2018 | legacy | Do not use. |
| **Standalone** | — | none | Free with nih-plug/nice-plug (JACK/ALSA/CoreAudio/WASAPI via cpal); handy for testing and for playing without a DAW. |

## Rust frameworks

| Framework | Formats | Notes |
| --- | --- | --- |
| **nih-plug** (robbert-vdh) | CLAP, VST3, standalone | The de-facto standard; GUIs via egui, iced or vizia; `cargo xtask bundle`. **Upstream is in maintenance mode** and points to community forks. |
| **nice-plug** (Codeberg, community) | CLAP, VST3, standalone | The community continuation of nih-plug, same API style; uses the MIT `vst3` bindings. Not used: see ADR-0001. |
| **clack** (prokopyl) | CLAP (plugin and host) | Safe, low-level CLAP bindings: CLAP's interfaces with Rust lifetimes and thread-safety types. **Chosen** ([[adr-0001-clap-first-with-clack\|ADR-0001]]); clack-host also gives us a test host. |
| **Coupler** | CLAP, VST3 | A newer framework, designed cleanly; less mature. Watch. |
| **clap-wrapper** (free-audio, C++) | wraps a CLAP into VST3, AUv2, standalone | Build the CLAP in Rust, then wrap it for Logic (AUv2). The established route to AU for CLAP-first projects. |

## Answer: what to use

1. **CLAP first, written directly against CLAP with clack** ([[adr-0001-clap-first-with-clack|ADR-0001]], accepted). No framework between the plugin and the host; the plugin crate implements the CLAP extensions for parameters, state, ports, GUI and timer.
2. **VST3 through `clap-wrapper`** (`crates/vst3`, `Instruments.vst3`, via the MIT/Apache-2.0 `clap-wrapper` Rust crate embedding `free-audio/clap-wrapper` and Steinberg's MIT-licensed VST3 SDK 3.8; [[t-110-vst3-wrapper|T-110]]); **AU later** through `clap-wrapper` once Logic users matter.
3. The DSP core stays free of CLAP types ([[adr-0002-dsp-core-independent-of-the-plugin-framework|ADR-0002]]).
4. The GUI is egui, embedded in the host's window through egui-baseview ([[adr-0006-gui-with-egui|ADR-0006]]).

Why not C for the core: no latency gain (latency is the host buffer plus the algorithm; Rust and C compile through LLVM to the same code), and Rust checks at compile time what crashes C plugins — CLAP's thread rules, host-pointer lifetimes, audio↔GUI data races, parsing of state and model files.

Validation tools: `clap-validator` (CLAP) and Steinberg's MIT-licensed `vst3-validator` (VST3), both built in the flake and run in CI; `pluginval` (VST3/AU) optional.

## Real-time rules for `process`

- No heap allocation, no locks, no I/O, no logging that can block. Preallocate in `initialize`/`reset` (`assert_no_alloc` in debug builds).
- The block size varies; never assume the maximum is the actual size.
- The sample rate is known only at `initialize`; anything depending on it (filter coefficients, SSM discretisation, see [[model-pipeline|Model pipeline]]) is recomputed there.
- Flush denormals (FTZ/DAZ) on the audio thread; nih-plug/nice-plug do this.
- Parameter changes are smoothed; GUI ↔ audio communication only through lock-free structures.
- **Recompute-class parameters** (piano *Sustain*, *A4*, *Tuning*, *Stretch*, *Temperament* and *Root*) are block-accurate: a worker rebuilds the coefficients and the audio thread swaps them in at the start of the next block, ~10 ms after the change; automation ramps become steps of that size ([[t-016-parameter-changes-and-coefficient-swap|T-016]]).

## Output stage

Both front ends, the plugin and the standalone (which the web remote controls), render through `AudioEngineSlot` (`crates/instrument/src/swap.rs`). Its last stage, after the instrument's smoothed *Gain* and the model-switch fades, is the safety limiter `instruments_dsp::limiter::OutputLimiter`. It works with zero latency, links both channels, has an instant attack, 40 ms hold, 100 ms release and a **−1 dBFS ceiling**, and passes samples untouched below it. The piano's *Gain* defaults to **−6 dB** to leave headroom, so in normal playing the limiter does nothing and only catches dense fortissimo peaks. Without it, the summed keys reached +7 dBFS and clipped wherever the output became fixed-point ([[t-111-output-headroom-and-safety-limiter|T-111]]). The demo renderer drives `PianoEngine` directly and keeps its own gain and −1 dBFS cap ([[t-040-demo-renders|T-040]]).

### Notes across an engine swap

A quality or engine-rate change (20 ms fade-out inside `PianoEngine`) and a model switch (15 ms, `AudioEngineSlot`) both silence what sounds. Notes struck during the fade-out are struck again on the successor by one shared type, `instruments_dsp::fade_strikes::FadeStrikes`: with the soft pedal of their strike, held by the sostenuto if it caught them, and silently released again (`Engine::release_silent`, without duplicate key-release noise) if they were released but ring on. The engine decides what rings on (`Engine::rings_released`: no damper, sostenuto, or a sustain pedal above the start of its half-pedal zone). A new engine starts at the set gain without a glide (`Engine::set_gain`) and receives the current sustain position and hysteresis engagement silently (`Engine::sustain_engaged`, `Engine::set_sustain`, without phantom pedal-down noise or breath). A new instrument must implement these methods. ([[t-118-notes-across-engine-swaps|T-118]])

## MIDI channel messages and the tail

The plugin, the standalone app and the demo renderer treat these alike ([[t-119-midi-and-clap-conformance|T-119]]); all act on the whole instrument, whatever their channel:

- **CC 120** (all sound off): silence at once, the room included, the pedals up, and any pending CC 88 velocity prefix cleared. The panic button.
- **CC 123 to 127** (all notes off, also implied by the omni and mono/poly messages): a note-off for every held key. The pedals stay, and what they hold rings on.
- **CC 121:** the pedals up and any pending CC 88 velocity prefix cleared.
- **CC 88:** the low seven bits of the next note's velocity, on its channel only (`(velocity + low / 128) / 127`, saturating at `1.0` for MSB 127 so unprefixed 7-bit velocities stay exact). The demo renderer ignores it.

The CLAP `tail` is always infinite (`i32::MAX` via a constant aliasing-safe callback in `crates/plugin/src/tail.rs` that never borrows the audio processor); `ProcessStatus::Sleep` ends the processing. Do not make it follow the sound: clap-wrapper turns `tail.changed` into a VST3 latency restart.

## Piano parameter state

The plugin writes the state in an envelope that names the instrument: `INST`, version byte 1, id length, id (`piano`), then the instrument's own state; another instrument's state is refused, and the piano also accepts its older bare state ([[t-071-one-plugin-for-all-instruments|T-071]] D3). The piano's own state is the sectioned state v4 with `PARM` records for stable `u32` parameter ids and plain `f32` values, plus `MODL` for the model identity. Unknown ids are skipped and missing ids reset to table defaults. Earlier v1–v3 state still loads. Presets and state use the same snapshot application path. [[t-019-state-and-presets|T-019]]

The parameter table supplies CLAP metadata and editor controls. Stepped parameters expose labels to the host and use combo boxes in the editor. Host, editor and snapshot writes round to an integer index in range, which state and presets store as an `f32`. [[t-025-crates-params|T-025]], [[t-018-velocity-and-tuning|T-018]]

The optional version-1 `MIDI` section holds a project's own map when enabled in the editor. By default the plugin and standalone player read the shared user map at startup. On save, the main thread merges the instance's edited IDs into the latest user map under a file lock, writes it atomically, and adopts the merged map. The CLAP processor takes prebuilt mapping tables through a lock-free ring, returns retired tables to the main thread, and emits mapped values as live parameter events at the controller timestamp. The user map file also holds the pedals the player inverted (`[pedals]`), which the audio thread reads as one atomic per block; they are not part of the project's map. [[t-082-midi-mapping-per-control|T-082]], [[t-143-midi-assignment-in-the-standalone|T-143]]
