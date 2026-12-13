---
title: "Standalone and remote control — the instrument without a DAW, adjusted from a phone"
---
# Standalone and remote control — the instrument without a DAW, adjusted from a phone

> [!info] Status
> [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] (proposed). The headless app is built ([[t-026-standalone-app|T-026]]: how to run it is there); the web remote ([[t-027-egui-web-remote|T-027]]) and the Pi (T-028) are open.

## The picture

```text
 MIDI keyboard ──USB──┐                         ┌── phone / tablet / laptop (browser)
                      ▼                         │      egui editor (WebAssembly)
             ┌─────────────────────┐  Wi-Fi     │
             │ standalone          │◀──WebSocket┘
             │  midir  → engine ─→ cpal ──▶ audio interface ──▶ speakers
             │  web server (UI files + /ws)
             │  crates/params (same as plugin)
             └─────────────────────┘
               PC  or  Raspberry Pi 3            phone (optional): Bluetooth LE MIDI → notes, CCs
```

## Crates

| Crate | What |
| --- | --- |
| `crates/params` | The parameter description shared by every front end: id (stable forever), name, range, unit, default, group, smoothing/recompute class, text formatting. Also the state format. No UI, no CLAP. |
| `crates/dsp` | Shared DSP, driven by events ([[adr-0002-dsp-core-independent-of-the-plugin-framework\|ADR-0002]]). |
| `crates/instrument`, `crates/piano` | The instrument interface, and the piano behind it: engine, parameters, model, presets; no CLAP, and egui only with the feature `editor`. |
| `crates/plugin` | The CLAP plugin, generic over the instrument. |
| `crates/standalone` | Binary, meant for all instruments ([[adr-0009-one-plugin-and-one-app-for-all-instruments\|ADR-0009]]), so far the piano only (`--instrument piano`): audio via `cpal`, MIDI via `midir`, the engine on the audio callback. Headless; settings in a file (T-026); later optionally the egui editor in an eframe window where there is a screen. Later (T-027) a small web server (e.g. axum) serving the UI and a WebSocket. |
| `crates/remote-ui` (planned) | The egui editor built for the browser (eframe web target, WebAssembly) with a WebSocket-backed parameter interface; embedded in the standalone binary. Dioxus only if the [[t-027-egui-web-remote\|T-027]] spike fails on touch. |

## Control protocol (sketch)

JSON over one WebSocket: the server sends the parameter list (from `crates/params`) and current values on connect, then every change from any source (UI, MIDI CC, other clients); clients send `set` messages (and gesture begin/end). The audio thread never touches the socket: changes go through the same lock-free paths as the plugin's GUI ([[piano-13-real-time-implementation|Piano 13]]).

**Security:** listen on the local network only; a short pairing code shown on first start (or in the log) before a client may change anything; no internet exposure.

## Raspberry Pi

- **Hardware:** Raspberry Pi 3 (4 × Cortex-A53 @ 1.2 GHz, 1 GB RAM) with a USB audio interface or an audio HAT; the built-in audio output is not good enough.
- **Latency:** with a USB interface and small buffers (64–128 frames at 48 kHz) a few milliseconds of output latency are realistic; a real-time kernel (PREEMPT_RT, mainline since Linux 6.12) and CPU governor `performance` help.
- **CPU:** measured on the Pi ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] §4): ~2.25 ns per resonator-sample for the bare banks, ~5.35 for the whole engine ([[t-055-profiling-on-the-raspberry-pi-3|T-055]]): on one core only **Medium** fits at peak (High ~126 %, Ultra ~3 cores), so multithreading across keys (T-024) or a quality cap is required there. [[problem-log|P-004]].
- **Network:** joins a Wi-Fi network, or runs its own hotspot when there is none.
- **Build:** cross-compile for `aarch64-unknown-linux-gnu` (Nix cross or `cross`), or build on the Pi — a full release build of the workspace OOMs on 1 GB RAM, so on the Pi build only the needed crates with `CARGO_BUILD_JOBS=2` ([[t-028-raspberry-pi-3|T-028]] D1); a Nix package output for the standalone binary.

## Bluetooth

Only **Bluetooth LE MIDI**: phones and BlueZ speak it, so a phone MIDI app (or a BLE MIDI keyboard) can play notes and send controllers, which map to parameters through MIDI learn. Settings and anything beyond controllers go through the web UI.

## Not planned

- An Android or iOS app (ADR-0008): a phone is a browser remote.
- Exposing the instrument to the internet.
