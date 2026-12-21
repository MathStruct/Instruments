---
title: "T-112 — The standalone app as a normal Linux desktop application: sound on any distribution, its own window where there is a screen, audio and MIDI set in the app"
---
# T-112 — The standalone app as a normal Linux desktop application: sound on any distribution, its own window where there is a screen, audio and MIDI set in the app

**Status:** done (2026-12-18; D1–D6 accepted; checks on the maintainer's desktop and phone pending, see *Left to check*) · **Area:** rust, standalone, gui, nix · **Depends on:** T-026, T-027, T-028

**Read for that:** [[standalone-and-remote-control|Standalone and remote control]], [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] (point 4: the egui editor in an eframe window where there is a screen), [[t-026-standalone-app|T-026]] (D5 settings, D6 failures, *Using it*), [[t-027-egui-web-remote|T-027]], [[t-028-raspberry-pi-3|T-028]] (D1: what the Pi 3 can compile), [[releases|Releases]].

**What:** the maintainer's goal is that on an ordinary Linux distribution, `instruments-standalone` behaves like any other desktop program. Three things stand in the way.

### A. No sound when built in the Nix shell on a non-NixOS distribution

Found on 2026-12-18 on the maintainer's Arch PC (PipeWire). The app quits at once with `ALSA function 'snd_pcm_open' failed with error 'No such device or address (6)'`. It can look as if it does not launch at all.

- **Cause:** a binary built in `nix develop` links Nix's `alsa-lib`, whose RUNPATH points into `/nix/store`. The system's ALSA configuration sends `default` to PipeWire through `libasound_module_pcm_pipewire.so`. Nix's `alsa-lib` looks for that plugin only in its own plugin directory, so the PCM cannot be opened. T-026's fallback to `alsa:pipewire` and `alsa:pulse` fails for the same reason.
- `ALSA_PLUGIN_DIR=/usr/lib/alsa-lib` is **not** enough. The system plugin then needs the system's `libpipewire-0.3.so.0`, which the Nix binary cannot see.
- **Checked:** `ALSA_PLUGIN_DIR=$(nix eval --raw nixpkgs#pipewire.outPath)/lib/alsa-lib` makes the Nix-built binary play. That uses Nix's own PipeWire ALSA plugin and Nix's `libpipewire`, which speaks to the system's PipeWire daemon over its socket. Nothing from Nix and the system is mixed.
- Running the binary under the system's loader (`/usr/lib/ld-linux-x86-64.so.2 --library-path /usr/lib …`) also works. That is the maintainer's current stop-gap in `~/.local/bin/instruments-standalone`. It mixes a binary built against Nix glibc with system libraries, so it is not a fix.
- The release archives are built on `ubuntu-latest` against the runner's `libasound`, so they should not have this problem. That is not yet checked on a PipeWire distribution other than Ubuntu.

### B. Its own window where there is a screen

`settings::headless` already decides whether a screen is there (`WAYLAND_DISPLAY`/`DISPLAY` set, no `SSH_CONNECTION`/`SSH_TTY`). Today that decision only switches the web remote on. In a desktop session nothing visible happens: the app runs in a terminal with no window.

- **Wanted:** with a screen, the app opens the egui editor in an eframe window, like a normal program, and closing the window quits it. Without a screen (a service, a bare console, SSH, the Pi), it serves the web remote as now. This is ADR-0008 point 4, accepted but not built.
- The editor already reaches parameters through `ParamAccess` (`crates/gui`) and `PianoBackend` (`crates/piano/src/editor.rs`). The window gets a local backend over the engine's `SharedParams`, the way the plugin does. The web remote's mirrors over `/ws` stay as they are.
- A `.desktop` file and the 𝄞 icon (`release/icon/`), so the app can be started from the desktop's menu. They ship in the Linux archive, with the install step in `release/INSTALL.txt`.

### C. Audio and MIDI settings in the app

Today audio and MIDI are chosen only in `standalone.toml` or with options (`--device`, `--rate`, `--buffer`, `--midi`, `--ble-midi`), read once at start (T-026 D5).

- **Wanted:** a *Setup* (audio and MIDI) page in the window and in the web remote. It covers:
  - the audio system: what the build offers, e.g. ALSA, PipeWire, PulseAudio, JACK (D1)
  - the output device, sample rate and buffer size
  - the MIDI inputs: every input, or chosen ports, from the live port list
  - BLE MIDI on/off and its name
  - the real-time priority
- A change rebuilds the audio stream or the MIDI connections off the audio thread. The engine and its parameters stay as they are, and held notes are released. If the new device fails, the app keeps the previous one and says why. It does not exit (T-026 D6 still applies at start).
- The choices are saved to `standalone.toml` (D4).
- **Not in the plugin:** in a DAW the host owns audio and MIDI. The page exists only in the standalone's window and its web remote.

## Decisions (accepted by the maintainer, 2026-12-18)

| | Question | Proposed choice |
| --- | --- | --- |
| **D1** | How the app reaches PipeWire / PulseAudio / JACK | cpal 0.18 has native hosts behind features: `pipewire` (`pipewire` 0.10, links `libpipewire`), `pulseaudio` (`pulseaudio` 0.3; check whether it is pure Rust) and `jack` (`jack` 0.13). Turn them on for Linux desktop builds and list them as audio systems, with **PipeWire first where its daemon answers**, then PulseAudio, then ALSA. ALSA stays for the Pi and for direct `hw:` devices. That removes the dependence on the system's ALSA plugins in every build. In the dev shell, also set `ALSA_PLUGIN_DIR` to Nix's PipeWire (+ `alsa-plugins` for pulse) plugin directory, so the ALSA path works too |
| **D2** | Window or remote: the switch | New `--gui auto\|on\|off` (key `gui`), default `auto` = window when `!headless`. `--web` keeps its meaning: `auto` = remote when headless. Both may run at once (`--gui on --web on`: window on the PC, phone as a remote) |
| **D3** | The Pi 3 build (rustc runs out of memory on egui, T-026 D1) | eframe behind a cargo feature `window`, on by default. The Pi cross-build and on-Pi builds use `--no-default-features`. Without it, `--gui on` is an error that says how to build with the feature |
| **D4** | `standalone.toml` written by the app (it is read-only today, T-026 D5) | The app writes only the keys of the *Setup* page (`[audio]`, `[midi]`, and the new `gui`/`web`), keeping the file's other keys and comments (`toml_edit`). A command-line option still wins for that run, and the page shows that the option overrides the saved value |
| **D5** | Who may change audio and MIDI from the web remote | Paired clients only, like every mutating message. New protocol messages `GetSetup`/`SetSetup`/`SetupChanged` (`PROTOCOL_VERSION` 2; a v1 client sees no *Setup* page) |
| **D6** | Where *Setup* sits in the UI | A *Setup* tab beside *Play*/*Edit* in the standalone's editor only (the plugin's editor does not show it), with the phone layout from the same widgets |

## Progress

### A — done (2026-12-18)

- `instruments-standalone` has cargo features `pipewire`, `pulseaudio`, `jack` (cpal's native hosts) and `window`, all on by default. The Pi 3 builds with `--no-default-features` (ALSA only, no window).
- New setting `audio.system` / `--audio-system auto|pipewire|pulseaudio|jack|alsa` (`settings::AudioSystem`). `auto` tries, in order, PipeWire and PulseAudio if their socket answers, then ALSA (`settings::audio_systems`, tested in `tests/settings.rs`). JACK only when chosen. A device that does not open on one system falls through to the next. `--list` lists every system's outputs.
- With a sound server, the callback no longer raises its own thread to SCHED_FIFO (the server schedules it); the worker threads keep `rt_priority`.
- Dev shell: `pipewire` in the libraries, `LIBCLANG_PATH` for bindgen, and `ALSA_PLUGIN_DIR` pointing at Nix's PipeWire + `alsa-plugins` ALSA plugins, so `--audio-system alsa` reaches the sound server too. The Nix package gets `bindgenHook`, `pipewire` and `libjack2`.
- **Release archives (deviation from D1):** the Linux archive is built with `window,pulseaudio,jack`, without the native PipeWire host (`xtask package`, `LINUX_APP_FEATURES`). Linking `libpipewire` would make the archive refuse to start where the library is missing, and the `ubuntu-22.04` builder has 0.3.48 where cpal needs ≥ 0.3.53. PulseAudio is pure Rust and reaches PipeWire through `pipewire-pulse`; JACK is loaded at run time. CI installs `libpipewire-0.3-dev`, `libjack-jackd2-dev`, `libclang-dev`.
- Checked on the maintainer's Arch PC (PipeWire): the binary built in `nix develop`, started from a plain environment without wrapper or variables, plays through PipeWire (750 callbacks / 2 s at 128 frames, 0 xruns); `--audio-system pulseaudio` plays; `--audio-system alsa` plays with the dev shell's `ALSA_PLUGIN_DIR` (and, as expected, not without it).

### B — done (2026-12-18)

- `--gui auto|on|off` / key `gui` (`Settings::window`, tested): `auto` opens the window where there is a screen (`!headless`) and the build has the `window` feature; `--gui on` without the feature is an error that says how to build. `--web` keeps its meaning; both may run at once.
- **How the window is built (deviation from *Wanted*):** the window does not get a second editor shell over `SharedParams`. It runs the web remote's editor (`instruments_remote_ui::RemoteApp`) natively with eframe (`window.rs`), connected to the remote's own server code through an in-process channel (`web::Remote::connect_local` → `LocalClient`, the same JSON messages as `/ws`). The person at the screen is trusted: the window is paired from the start (`RemoteApp::set_local` hides the pairing status and *Forget pairing*). So window and phone show the same pages and change the engine on the same path, and C's *Setup* page is written once, for both (D6). `web::Remote` runs the poller and, only when the web remote is on, the HTTP server; the window works with `--web off`. `Link` makes `connection` serve a WebSocket or the window alike.
- `main.rs`: audio, MIDI and the remote run in a scoped thread, the window on the main thread (winit). Closing the window sets `STOP`: the stream stops and the device is released. A signal or an audio failure closes the window. If the window cannot open, the app keeps playing without it.
- Language: `INSTRUMENTS_LANGUAGE`, else `LC_ALL`/`LC_MESSAGES`/`LANG`. The CJK font comes from the binary's embedded copy (`web::cjk_font`).
- `release/linux/instruments-standalone.desktop` and `instruments.png` (𝄞, 256 px) ship in the Linux archive, with the install step in `release/INSTALL.txt`; the Nix package installs them under `share/` and adds the window's libraries to the binary's RPATH.
- **Found on the maintainer's Arch PC afterwards (Intel HD 630, Wayland):** the window did not open; the app played on without it. Started outside the dev shell, winit could not load `libwayland-client` (the dev shell's `LD_LIBRARY_PATH` provides it, the package's RPATH too). Inside the dev shell, glutin found no OpenGL config: Nix's `libglvnd` looks for drivers only in `/run/opengl-driver`, which only NixOS has. Fix in `flake.nix` (`useNixMesa`): where `/run/opengl-driver` is missing and no EGL vendor is set, the dev shell's hook and a wrapper around the package's `instruments-standalone` point `libglvnd` at Nix's Mesa (EGL vendor file, DRI drivers, `libGLX_mesa` for X11). Checked: the window opens on Wayland and on X11 (XWayland). Mesa covers Intel and AMD; an NVIDIA-only display would need the user's own `__EGL_VENDOR_LIBRARY_FILENAMES`, which the snippet leaves alone. The release archive links the system's libraries and is not affected.
- Tests: `tests/web_remote.rs` `local_client_is_paired_and_changes_the_engine_without_http`; `tests/window_x11.rs` (ignored, run by `scripts/gui-smoke-test.sh` on Xvfb) starts the binary on ALSA `null`, waits for the window and closes it with SIGINT. Checked by screenshot on Xvfb: the full editor with the engine's values.

### C — done (2026-12-18)

- Protocol 3 (`crates/remote-protocol`, `setup.rs`): `GetSetup`, `SetSetup { choice: SetupChoice }` → `SetupChanged { setup: SetupWire }` (systems with their devices and whether they run, live MIDI ports, the choice, what plays, connected inputs, the command line's overrides, the last error). Paired clients only (tested: an unpaired phone gets `unauthorized`). A v2 phone sees the version mismatch, as before.
- The remote passes the requests to the thread that owns the stream (`setup::SetupHandle`, a channel; `Remote::set_setup`). That thread, between its MIDI scans: an audio change selects the new output first (a missing device leaves the stream playing), stops the stream, gives the player a new engine at the new rate and buffer (`Player::reconfigure`: instrument, parameters, MIDI inputs, transpose and telemetry stay; held notes end) and starts the new stream. If the new stream fails, the old output and engine play again and the page shows why (`output::StartError` returns the player). A MIDI input change reconnects (`Connections::clear`), a BLE change restarts the peripheral.
- Saving (D4): `setup::save` with `toml_edit` changes only the page's keys (`gui`, `[web] enabled`, `[audio] system/device/rate/buffer/rt_priority`, `[midi] input/ble/ble_name`) and keeps the file's other keys and comments; `None` removes a key. A value from the command line is saved only when changed on the page (`setup::to_save`), and the page lists which choices the command line overrides.
- *Setup* (D6) is a pill beside *Play*/*Edit* in `RemoteApp`, which only the standalone's window and its web remote use (`crates/remote-ui/src/setup.rs`); the plugin's editor has none. Choices are a draft until *Apply*; *Undo* and *Refresh* (re-reads devices and ports).
- **MIDI input** stays one filter, as `midi.input` is: every input, or the ports whose name contains the chosen port's name. Several chosen ports at once would need a list in `standalone.toml`; not done.
- Tests: `tests/setup.rs` (save keeps comments, reload, validation, command-line values), `tests/player.rs` `reconfigured_player_keeps_inputs_and_parameters` (also: renders without allocating after the switch), `tests/web_remote.rs` `setup_requests_reach_the_audio_thread`, `crates/remote-ui` `setup_page_asks_draws_and_applies`.
- Checked on the maintainer's PC through the web remote (a script as the phone): PipeWire → PulseAudio at 256 frames; ALSA with a missing device and PipeWire at 44.1 kHz were refused with the reason while PulseAudio played on; *Automatic* went back to PipeWire; the MIDI input switched to one port. The saved file kept its comment and `threads`, and did not take the run's `--gui off`/`--port`.

### Review and triage (2026-12-19)

- **Review:** Codex (`gpt-6.2-sol`, read-only) of the T-111 and T-112 commits, 10 findings; #10 belongs to T-111 (see its page).
- **Fixes:** implemented by Codex from a written brief (tests first; its sandbox could not run the gates, which the main session ran), read and corrected by Claude (a failed `reconfigure` while restoring the old output ended the app; it now plays the returned player as before). Commit `043d65c`.
  1. PipeWire's `play()` returns before the stream runs; a later failure ended the app and the failed choice was saved → right. A start counts only once the callback ran (2 s) without a fatal error (`wait_for_start`).
  2. cpal's JACK open can time out while its worker still holds the player → right. `Running::stop` and a failed build wait up to 3 s for it (`wait_for_player`).
  3. cpal's PulseAudio callback locks a mutex after each render → right, inside cpal; not fixed. PipeWire comes first in the automatic order, so PulseAudio is used only where PipeWire is missing or chosen.
  4. cpal's JACK backend reallocates its scratch buffers when the server changes its buffer size → right, inside cpal, only on that event; not fixed.
  5. Changing rate or buffer on an exclusive ALSA `hw:` device failed with EBUSY (selected while the old stream held it) → plausible, not reproducible without the device. When selecting fails while the stream plays, it stops, selects again, else restores (`switch_with_retry`). Cost: a missing device now gives a short dropout before the old output plays again.
  6. The automatic fallback stopped after the first system that offered a format, even if its stream then failed → right. Startup and switching try each system in order until one starts (`try_audio_candidates`).
  7. A stale *Setup* page undid another client's change → right. `SetSetup { base, choice }`; the server takes only the fields changed against `base` (`setup::merge`). A phone with the previous page loaded gets an error until it reloads.
  8. `alsa:hw:USB,1` could open `alsa:hw:USB,10` (substring match) → right. An exact id or name match comes first (`matching_devices`).
  9. Inline (`audio = { … }`) or dotted tables could not be saved → right. `save` writes through `TableLike`.
- Tests: `output.rs` `setup_regressions`, `main.rs` `audio_setup_regressions`, `tests/setup.rs` (three table forms, merge), `remote-protocol/tests/setup_message.rs`, the remote UI's apply test sends `base`.

### Review and triage of `043d65c` (2026-12-21)

- **Review:** Claude (`data/t112/REVIEW-from-claude.md`, 9 findings) plus Gemini Neon audit of `043d65c`.
- **Triage and fixes (Gemini Neon):**
  1. Wrong error reported (`selection_error.unwrap_or(error)`) and per-system stderr messages gone → fixed. `select_first_candidate`/`start_candidate` log `"{system}: {error}"` when multiple systems are tried (avoiding double-prefixing), and startup/switching report the failing start/reconfigure error rather than an earlier selection error.
  2. `wait_for_start` returns after the first callback rather than observing 2 s → accepted as by-design (unreproduced suspicion; waiting unconditionally 2 s would stall every healthy startup and *Setup* apply and conflict with #6). Ordering verified: `failure` wins if queued when `played` is sampled.
  3. Field-by-field `setup::merge` could pair a device from system S with system T → fixed in both directions: switching `system` replaces `(system, device)` together, and a stale `device` edit when `live.system != base.system` is refused with an error so the client refreshes first (whole request refused so nothing applies partially); `setup::to_save` also keeps `(system, device)` paired under `--audio-system`. No-op/failed audio applies no longer rewrite `standalone.toml` when nothing changed.
  4. Case-sensitive exact match fell through to case-insensitive substring match (`"usb"` opening `"USB Speakers"`) → fixed with 3-tier matching in `matching_devices` (exact case-sensitive → exact case-insensitive → substring case-insensitive).
  5. `PROTOCOL_VERSION` stayed at 3 → already bumped to 4 in T-095.
  6. Control loop blocked without checking `priority::STOP` → fixed across `poll_until` (`wait_for_start`, `wait_for_player`), `select_first_candidate`, `try_audio_candidates`, `switch_with_retry`, and `restart_with_retry`, exiting cleanly with `Ok(())` on shutdown.
  7. `RETRY_NORMAL` restart dropped returned player on `StartError` → fixed via `restart_with_retry` (retries once after 50 ms when `StartError` returns `Some(player)` and `!STOP`; old stream cannot be restored because `denied = true` mutes it).
  8. F5 busy retry only ran when every system failed selection before `stop()` → fixed: `switch_with_retry` also retries selection (explicitly dropping the pre-stop selection first) when an earlier preferred system was skipped (`skipped_earlier`); uncompiled `next.system` is rejected before `stop()` with no dropout.
  9. Missing regression tests → added tests for `wait_for_start` succeeding on a later poll, `restore_output` playing the player from a failed `reconfigure`, and `finish_stream_build` waiting for a delayed player return, plus tests for #1, #3, #4, #6, #7, #8.
- **Dual-family review and recheck of fixes:** Codex (`gpt-6.2-sol`, 2 rounds) and Claude (`opus` + `sonnet` recheck). Caught and fixed: lazy iterator `next()` advancing past `STOP` (and `STOP` raised during `next()`), `STOP` checked before `active.failure` and right after a successful switch, terminal player-loss error attributing the backend that actually kept the player, explicit `drop(stale)` before post-stop retry, and test-coverage gaps. Audio callback confirmed unchanged (zero alloc/lock/I/O). Gates green (`fmt`, `clippy`, `--no-default-features`, `--no-default-features --features window,pulseaudio,jack`, full workspace `nextest`, `scripts/gui-smoke-test.sh`).

### Left to check (maintainer)

- Start `nix develop -c cargo run --release -p instruments-standalone` on the desktop: the window opens, plays, the *Setup* page switches system and device by ear; closing the window ends the app.
- The *Setup* page from a paired phone (`--web on`).
- The Linux release archive's `.desktop` install on a PipeWire distribution (the archive plays through PulseAudio there).

## Done when

- **A:** on the maintainer's Arch PC (PipeWire), `nix develop -c cargo run --release -p instruments-standalone` plays with no wrapper and no environment variables. So do the Linux release archive and `nix build .#instruments`. A test or `xtask` check covers the choice of audio system and the fallback order.
- **B:** in a desktop session, the app opens its window with the editor; closing it ends the app and releases the audio device. Over SSH or without `DISPLAY`/`WAYLAND_DISPLAY`, it starts the web remote as today, with no window. `--gui`/`--web` follow D2, with tests for the decision. The `.desktop` entry starts it from the desktop's menu. `scripts/gui-smoke-test.sh` covers the window.
- **C:** from the window and from a paired phone, the audio system, device, rate, buffer and MIDI inputs can be switched while the app runs, and audio resumes. A device that fails to open leaves the previous one running, with a message. The choice is saved and comes back after a restart. The audio callback is still tested to not allocate.
- The Pi 3 build without the `window` feature still builds and runs headless (T-028's defaults unchanged).
- The README's *Standalone app* section, [[standalone-and-remote-control|Standalone and remote control]] and T-026's *Using it* describe the new behaviour.
