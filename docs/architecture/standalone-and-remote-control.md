---
title: "Standalone and remote control — the instrument without a DAW, adjusted from a phone"
---
# Standalone and remote control — the instrument without a DAW, adjusted from a phone

> [!info] Status
> [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] (accepted). The headless app ([[t-026-standalone-app|T-026]]), the Pi 3 setup ([[t-028-raspberry-pi-3|T-028]]), and the egui web remote ([[t-027-egui-web-remote|T-027]]) are built.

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
| `crates/standalone` | Binary for all instruments ([[adr-0009-one-plugin-and-one-app-for-all-instruments\|ADR-0009]]), so far `--instrument piano` and `pipe-organ`: audio via `cpal`, MIDI via `midir` and BlueZ BLE MIDI (`ble_bluez.rs`), the engine on the audio callback, and an `axum` HTTP + `/ws` server serving the embedded (or `--web-dir`) WebAssembly remote with pairing code auth and immutable gzipped asset caching ([[t-027-egui-web-remote\|T-027]]). Where there is a screen it opens the editor in an eframe window (`--gui auto`, cargo feature `window`, [[t-112-standalone-as-a-desktop-app\|T-112]] B): the remote's own `RemoteApp`, connected to the server through an in-process channel (`web::Remote::connect_local`) and paired from the start. The web server starts by itself only where there is no screen or over SSH (`--web auto`, `settings::headless`), else with `--web on`, `--port N` or another web option. Audio through cpal's PipeWire, PulseAudio, JACK or ALSA host (`--audio-system`, T-112 A); settings in `standalone.toml` (T-026), the *Setup* page's keys written back by the app (T-112 C). |
| `crates/remote-protocol` | Versioned JSON WebSocket message types (`ClientMessage`, `ServerMessage`, `ParamSpec`, `PianoInit`, `MAX_MESSAGE_BYTES = 256 KiB`) shared by `crates/standalone` and `crates/remote-ui`. Held keys travel as a `KeySet`, one bit per key code (0–255). |
| `crates/remote-ui` | The editors of all instruments built for the browser (`eframe` web target, WebAssembly, `--profile wasm-release` + `wasm-opt -Oz`). The shell (`RemoteApp`) knows no instrument; `views.rs` lists one view per instrument, which `Hello`'s `instrument_id` selects ([[o-008-organ-in-the-window-and-web-remote\|O-008]]). Parameters are mirrored over `/ws`, with a phone layout (`WidthClass::Phone`) and lazy-loaded CJK font; built by `scripts/build-web-remote.sh` and embedded into `crates/standalone` via `INSTRUMENTS_WEB_DIR`. |

## Control protocol (v6)

Versioned JSON over `/ws` (`crates/remote-protocol`, `PROTOCOL_VERSION = 6`, `MAX_MESSAGE_BYTES = 262_144`): on connect the server sends `Hello` with the parameter list (from `crates/params`), current values, transpose, piano metadata/edits, and the content-hashed CJK font URL, then broadcasts `ParamChanged`/`ParamsChanged`, `TransposeChanged`, `PianoEditsChanged`, and active `Telemetry` (held/sounding keys, pedals, peaks) from any source (UI, MIDI CC, other clients). Lagged broadcast clients resync automatically without dropping the socket. Paired clients send `SetParam`, `GestureBegin`/`GestureEnd` (server echoes authoritative value on `GestureEnd`), `SetTranspose`, `SetNoteEdits`/`SetStringEdits`, and `NoteOn`/`NoteOff`/`ReleaseAllNotes` (velocity 0 treated as release; disconnect releases every held note). Since v3 ([[t-112-standalone-as-a-desktop-app|T-112]] C) paired clients also send `GetSetup` and `SetSetup { choice }` and get `SetupChanged { setup }`: the *Setup* page's audio system, device, rate, buffer, MIDI input, BLE MIDI and real-time priority, applied by the thread that owns the stream (a new engine at the new rate, the old stream kept when the new one fails) and saved in `standalone.toml`. The window speaks the same messages through its in-process channel. Since v5 ([[o-008-organ-in-the-window-and-web-remote|O-008]]) held and sounding keys are sets of 256 key codes ([[adr-0011-keyboards-as-key-codes-controls-as-parameters|ADR-0011]]), `NoteOn` and `NoteOff` take any key code the instrument has, and `ModelsChanged` carries the new title. `Instrument::midi_address` gives the MIDI channel and key of a code, so that a remote's keys reach the engine as MIDI like every other note. Since v6 ([[t-143-midi-assignment-in-the-standalone|T-143]] A) paired clients send `SetPedalInverted { pedal, inverted }`; `Hello` and `InvertedPedalsChanged` carry the polarities, which are saved in the user's MIDI map file off the runtime thread. The audio thread never touches the socket or mutexes: parameter writes use `ParamCell::set_from_host` / `take_host_change`, and remote virtual keyboard notes cross the same lock-free `rtrb` MIDI ring buffer as hardware/BLE MIDI ([[piano-13-real-time-implementation|Piano 13]]).

**Security:** peer IP middleware restricts HTTP and `/ws` to loopback, RFC 1918, link-local, and IPv6 ULA/link-local addresses (public IPs get `403`); `/ws` verifies same-origin `Origin` vs `Host` (CSWSH guard); a 6-digit CSPRNG pairing code is generated on first start, persisted with `0600` permissions in `$XDG_CONFIG_HOME/instruments/pairing-code` (or set via `--pairing-code`), and printed to stderr. Pairing uses constant-time comparison and per-IP rate limiting (5 failures / 30 s; rate-limit refusals preserve a phone's saved `localStorage` code). Unpaired clients are strictly read-only and every mutating message is rejected with `unauthorized`. Static `/assets/*` files are byte-whitelisted and served pre-gzipped (with transparent gunzip fallback) and `Cache-Control: public, max-age=31536000, immutable`.

**A further instrument on the remote needs:**

1. its line in `InstrumentChoice` and an `impl RemoteInstrument` (title, and `publish_telemetry` with its keys by key code) in `crates/standalone/src/instruments.rs`;
2. a view in `crates/remote-ui/src/views/` and its line in `KNOWN`. The view wraps the instrument's editor, which must be buildable without the instrument (as `PipeOrganEditor::with_model`), because the browser has no model;
3. `Instrument::midi_address` if it uses key codes above 127.

The test `every_instrument_has_a_view` fails when step 2 is missing.

## Raspberry Pi

- **Hardware:** Raspberry Pi 3 (4 × Cortex-A53 @ 1.2 GHz, 1 GB RAM) with a USB audio interface or an audio HAT; the built-in audio output is not good enough.
- **Latency:** measured on the Pi 3 with a Steinberg UR22 ([[t-028-raspberry-pi-3|T-028]] step 3): ~5.0–5.5 ms MIDI-to-analog-out at 64 frames and ~6.0–7.0 ms at 128 frames, but `cpal`'s 2-period ALSA buffering misaligns 64/128 frames with 1 ms (48-frame) USB URBs; **192 frames** (4.0 ms buffer, ~8–10 ms end-to-end) aligns with both USB URBs and `MAX_BLOCK = 64`. The stock `kernel8.img` (`SMP PREEMPT`) with CPU governor `performance` outperforms `PREEMPT_RT` on multi-threaded USB audio because `PREEMPT_RT` threads Pi 3's 8 kHz `dwc_otg_sim-fiq` IRQ ([[t-055-profiling-on-the-raspberry-pi-3|T-055]] part B).
- **Scheduling (Linux, [[t-142-standalone-crackle-under-load|T-142]]):** where `SCHED_FIFO` is refused (no `rtprio` limit), a thread of its own (`rtkit::Keeper`) asks RealtimeKit for the audio callback thread and the DSP workers, on every audio system; `rt_priority = 0` turns it off. Desktop default: 2 threads from 4 logical CPUs. The physical pianos at *Ultra* cost most of one core of a 2017 laptop CPU, so on such machines many keys need both, or *Medium* quality.
- **CPU:** measured on the Pi ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] §4, [[t-055-profiling-on-the-raspberry-pi-3|T-055]]): standalone `aarch64` defaults to **Low** quality, **3 threads** (leaving 1 core for USB/OS), **192 frames**, and **room off** ([[t-028-raspberry-pi-3|T-028]] step 4; 0 xruns over 30 min of Chopin Etude on stock `kernel8.img`). [[problem-log|P-004]].
- **Network:** joins a Wi-Fi network, or runs its own NetworkManager hotspot (`Instruments-Pi`, `10.42.0.1/24`, `autoconnect-priority -100`, `scripts/pi-hotspot.sh`) when there is none.
- **Build:** cross-compile for `aarch64-unknown-linux-gnu` (Nix cross or `cross`), or build on the Pi — a full release build of the workspace OOMs on 1 GB RAM, so on the Pi build only the needed crates with `CARGO_BUILD_JOBS=2` ([[t-028-raspberry-pi-3|T-028]] D1); a Nix package output for the standalone binary.

## Bluetooth

Only **Bluetooth LE MIDI**: phones and BlueZ speak it, so a phone MIDI app (or a BLE MIDI keyboard) can play notes and send controllers, which map to parameters through MIDI learn ([[t-082-midi-mapping-per-control|T-082]]). On Linux, `instruments-standalone` advertises as a BLE MIDI peripheral over BlueZ D-Bus (`ble_bluez.rs`, enabled by default on `aarch64`, `--ble-midi on|off`, `--ble-name TEXT`) for phones, while BlueZ's built-in `profiles/midi/midi.c` bridges paired BLE MIDI keyboards (Central mode, `scripts/pi-ble-midi.sh`) to ALSA sequencer ports. Settings and anything beyond controllers go through the web UI.

## Not planned

- An Android or iOS app (ADR-0008): a phone is a browser remote.
- Exposing the instrument to the internet.
