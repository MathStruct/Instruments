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
- **Latency:** measured on the Pi 3 with a Steinberg UR22 ([[t-028-raspberry-pi-3|T-028]] step 3): ~5.0–5.5 ms MIDI-to-analog-out at 64 frames and ~6.0–7.0 ms at 128 frames, but `cpal`'s 2-period ALSA buffering misaligns 64/128 frames with 1 ms (48-frame) USB URBs; **192 frames** (4.0 ms buffer, ~8–10 ms end-to-end) aligns with both USB URBs and `MAX_BLOCK = 64`. The stock `kernel8.img` (`SMP PREEMPT`) with CPU governor `performance` outperforms `PREEMPT_RT` on multi-threaded USB audio because `PREEMPT_RT` threads Pi 3's 8 kHz `dwc_otg_sim-fiq` IRQ ([[t-055-profiling-on-the-raspberry-pi-3|T-055]] part B).
- **CPU:** measured on the Pi ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] §4, [[t-055-profiling-on-the-raspberry-pi-3|T-055]]): standalone `aarch64` defaults to **Low** quality, **3 threads** (leaving 1 core for USB/OS), **192 frames**, and **room off** ([[t-028-raspberry-pi-3|T-028]] step 4; 0 xruns over 30 min of Chopin Etude on stock `kernel8.img`). [[problem-log|P-004]].
- **Network:** joins a Wi-Fi network, or runs its own NetworkManager hotspot (`Instruments-Pi`, `10.42.0.1/24`, `autoconnect-priority -100`, `scripts/pi-hotspot.sh`) when there is none.
- **Build:** cross-compile for `aarch64-unknown-linux-gnu` (Nix cross or `cross`), or build on the Pi — a full release build of the workspace OOMs on 1 GB RAM, so on the Pi build only the needed crates with `CARGO_BUILD_JOBS=2` ([[t-028-raspberry-pi-3|T-028]] D1); a Nix package output for the standalone binary.

## Bluetooth

Only **Bluetooth LE MIDI**: phones and BlueZ speak it, so a phone MIDI app (or a BLE MIDI keyboard) can play notes and send controllers, which map to parameters through MIDI learn ([[t-082-midi-mapping-per-control|T-082]]). On Linux, `instruments-standalone` advertises as a BLE MIDI peripheral over BlueZ D-Bus (`ble_bluez.rs`, enabled by default on `aarch64`, `--ble-midi on|off`, `--ble-name TEXT`) for phones, while BlueZ's built-in `profiles/midi/midi.c` bridges paired BLE MIDI keyboards (Central mode, `scripts/pi-ble-midi.sh`) to ALSA sequencer ports. Settings and anything beyond controllers go through the web UI.

## Not planned

- An Android or iOS app (ADR-0008): a phone is a browser remote.
- Exposing the instrument to the internet.
