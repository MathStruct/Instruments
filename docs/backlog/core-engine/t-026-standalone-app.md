---
title: "T-026 — Standalone app: the piano from a MIDI keyboard to the audio output, without a DAW"
aliases: ["backlog/platform/t-026-standalone-app"]
---
# T-026 — Standalone app: the piano from a MIDI keyboard to the audio output, without a DAW

**Status:** done (2026-12-11) · **Area:** rust · **Depends on:** T-025, T-008

**Read for that:** [[standalone-and-remote-control|Standalone and remote control]], [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]], [[t-024-multithreading-across-keys|T-024]] (*Result*: worker priority), [[t-028-raspberry-pi-3|T-028]].

**What:** a headless program `piano-standalone` (`crates/standalone`): audio out through `cpal`, MIDI in through `midir`, the engine in the audio callback, a settings file. Linux first (PC and Raspberry Pi). No web UI (T-027), no MIDI learn (T-028).

## Decisions

| | Question | Choice |
| --- | --- | --- |
| **D1** | Where the parameter table and the preset code live, so that the standalone needs neither CLAP nor egui (a Pi 3 has 1 GB RAM: rustc ran out of memory on egui and clack) | A new crate `crates/piano-core` (`instruments-piano-core`): the parameter and field tables, `SharedParams`, the Scala slot, velocity shaping, the built-in model, reading and writing presets, the framework-free part of applying a snapshot. `crates/piano` uses it; its behaviour does not change |
| **D2** | MIDI to the audio thread | One bounded lock-free ring per connected port (`rtrb`), drained at the start of each audio callback; events take effect at the start of that buffer (jitter at most one buffer). If a ring overflows, the audio thread releases that port's notes, so that a lost note-off cannot leave a note hanging |
| **D3** | Which MIDI ports | By default every input except ALSA's *Midi Through*; or those whose name contains a given text. Rescanned every 2 s, so a keyboard may be plugged in later; notes of a port that disappears are released |
| **D4** | Real-time priority (T-024's hint) | `rt_priority` (default 70, 0 = off): the engine's workers and the audio thread all get `SCHED_FIFO` at that priority, so a worker is not preempted while the audio thread waits for it. The coefficient worker stays at normal priority. If the system refuses: one warning, then normal priority |
| **D5** | Settings | TOML, `$XDG_CONFIG_HOME/instruments/standalone.toml` (or `--config FILE`), read only; command-line options override it. Parameter values come from a preset (`preset = "…"`, the plugin's `.inpiano` format), so there is one format for sounds. Unknown keys are errors |
| **D6** | Failures | No audio device, or the device disappears: exit with an error message and status 1 (a service manager restarts it). No MIDI port: keep running and wait |
| **D7** | Measuring, for T-055 part B | `--stats SECONDS` prints, at that interval and at the end, the callbacks' time against their deadline (histogram, worst), xruns, the buffer size; counted with atomics, nothing allocated or printed on the audio thread |

## Done when

- `piano-standalone` plays the built-in model from a MIDI keyboard on the PC, with sustain, sostenuto and soft pedal; a preset and a model directory can be given.
- Its audio callback is tested to not allocate, and its MIDI handling and settings are covered by tests.
- `crates/standalone` does not depend on clack, egui or baseview.
- The plugin's tests and `clap-validator` pass unchanged.

## Using it

(The binary is `instruments-standalone` since [[t-071-one-plugin-for-all-instruments|T-071]]; `--instrument` or the key `instrument` chooses the instrument, default and only one so far `piano`.)

```sh
cargo run --release -p instruments-standalone -- --list        # audio outputs, MIDI inputs
cargo run --release -p instruments-standalone -- --stats 5     # play; callback times every 5 s
cargo run --release -p instruments-standalone -- --help
```

Settings file `~/.config/instruments/standalone.toml` (every key is optional; the values shown are the defaults or examples):

```toml
gui = true                        # the editor in a window; default: where there is a screen (T-112)
preset = "werckmeister-iii"       # a factory preset's key, or a path to an .inpiano file
model = "/path/to/a/model"        # default: the built-in model
quality = "high"                  # ultra, high, medium, low; overrides the preset's Quality.
                                  # Standalone default: low on aarch64 (when omitted by preset, T-028),
                                  # instrument default (ultra) elsewhere
[room]                            # Standalone default off on aarch64, on elsewhere (T-078)
enabled = true                    # false = off; a --preset that sets Room wins over the default
tail = "full"                     # full, 60db, 40db (late tail cut at −60/−40 dB), or
                                  # ssm (feedback delay network, opt-in, T-079); default:
                                  # full elsewhere, 40db when enabled on aarch64
[audio]
system = "pipewire"               # pipewire, pulseaudio, jack, alsa; default: PipeWire, then
                                  # PulseAudio if running, then ALSA (T-112)
device = "pipewire"               # part of a name or id in --list; default: the system's output
rate = 48000
buffer = 128                      # default: 192 on aarch64 (4 ms, USB-URB & block aligned), 128 elsewhere
threads = 1                       # default: 3 on aarch64 (leaves 1 Pi 3 core for USB/OS), else 2 from 4 CPUs, 1 below (T-142)
rt_priority = 70                  # 0 = off (use 40 on Pi 3 PREEMPT_RT to avoid USB IRQ starvation)
[midi]
input = "keys"                    # part of a port's name; default: every input
ble = true                        # Linux BlueZ BLE MIDI peripheral; default: true on aarch64, false elsewhere (T-028)
ble_name = "Instruments"          # advertised BLE name (1..=29 bytes, no control chars)
```

`--room off|on|full|60db|40db|ssm` overrides `[room]`: `on` and `off` set only the switch, a tail also switches the room on. The plugin's *Room* stays off by default; its convolution always uses the full tail, and *Room engine* switches to the SSM room ([[t-079-ssm-reverb|T-079]]).

Since [[t-112-standalone-as-a-desktop-app|T-112]], the app opens its editor in a window on a desktop (`--gui auto|on|off`), and the *Setup* page in the window and on a paired phone changes `[audio]`, `[midi]`, `gui` and `[web] enabled` while it runs and writes them back into this file, keeping its other keys and comments; a value given on the command line wins for that run and is saved only when changed on the page.

Real-time priority needs the right to it, as on the Pi ([[t-028-raspberry-pi-3|T-028]], *Pi setup*: `@audio - rtprio 95`); without it the app says so once and runs at normal priority.

## Result (2026-12-11)

Built by Codex from D1–D7; Claude read the diff and changed two things:

- **A worker under `SCHED_FIFO` would have held its core all the time.** T-024's workers spin 2 ms before they park; at 64 or 128 frames the next callback comes sooner, so they never parked. At real-time priority that keeps everything else off the core, or the kernel's real-time limit stops the worker while the audio thread waits for it. They now spin 200 µs (`IDLE_SPIN` in `parallel.rs`).
- **The default audio device could not be opened on the maintainer's PC**: PipeWire holds the sound card, and ALSA's own default does not lead to PipeWire. If the default fails, the app now tries `alsa:pipewire` and `alsa:pulse`, and says so.

**Checked on the maintainer's PC:** plays through PipeWire at 64 and 128 frames with no xruns in short runs, so far in silence; MIDI from a virtual keyboard, also pulled and reconnected, into ALSA's `null` output. **Not checked:** the sound by ear, a real keyboard, real-time priority (not granted on that PC), a sound card pulled while playing, the Pi.

**Limits:**

- At most eight MIDI ports at a time; more are reported and ignored.
- MIDI events take effect at the start of a buffer (D2), so large buffers make the timing coarser.
- CC 120, 121 and 123 to 127 from one keyboard act on the whole instrument, as in the plugin. Since [[t-119-midi-and-clap-conformance|T-119]] CC 123 to 127 lift the keys only.

## Review triage (Codex, second run)

| # | Point | Right? | Done |
| --- | --- | --- | --- |
| 1 | `--device null` never sleeps, so at real-time priority it would hold a core | yes | No real-time priority on `alsa:null` |
| 2 | A keyboard replugged between two scans keeps its id: dead connection, hanging note | yes | The scan also checks the ALSA subscription; tried with a virtual keyboard |
| 3 | A lost sound card that does not wake ALSA's poll goes unnoticed | yes by reading | Poll timeout of 1 s, after which cpal checks; not reproduced |
| 4 | An overrun of ALSA's own sequencer buffer loses events unseen (midir only logs it) | yes by reading | Recorded: needs a change in midir |
| 5 | 200 µs worker spin exceeds a period of 32 frames at 192 kHz | yes | Left: not a setting we use |
| 6 | CC 120/121/123 reset other keyboards too | yes | Intended, see *Limits* |
| 7 | Pedal up on one keyboard lifts the pedal held on another | yes | The pedal furthest down counts; test |
| 8 | An error that ends the stream is freed on the audio thread | yes | Left: the sound has ended anyway |
| 9 | Device fallback only when probing, not when the stream is built | yes | Left: the app exits with an error and is restarted |
| 10 | A ninth port is ignored | yes | Intended, see *Limits* |
| 11 | An option cannot replace an invalid value in the file | yes | Checked after the options are applied; test |
| 12 | A printed statistics line can be a few callbacks out of step | yes | Left: negligible |
