---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-112-standalone-as-a-desktop-app|T-112]] (2026-12-18), in three commits. **A:** cpal's native PipeWire, PulseAudio and JACK hosts (cargo features, on by default; `--audio-system`, auto PipeWire → PulseAudio → ALSA), so a binary built in `nix develop` plays on a non-NixOS PipeWire system; the Linux release archive leaves out the native PipeWire host and plays through PulseAudio. **B:** where there is a screen the app opens the editor in an eframe window (`--gui`, feature `window`): the web remote's `RemoteApp` over an in-process channel, paired from the start; `.desktop` entry and icon. **C:** a *Setup* page (window and paired phone, protocol 3) switches audio system, device, rate, buffer, MIDI input and BLE while it plays (the old stream stays if the new one fails) and saves them to `standalone.toml`, keeping its comments. Desktop and phone checks by the maintainer are pending (T-112, *Left to check*).

## Next task

Outcome of the Codex review of [[t-111-output-headroom-and-safety-limiter|T-111]] (fix what it finds), then what is left of [[t-109-missing-string-energy|T-109]] (C8's whole note −3 dB, the soft pedal's depth with the fast component), or another proposed piano task, e.g. [[t-096-piano-from-published-physical-measurements|T-096]].

**Read for that** — T-111's page (for the review), T-109's page, [[piano-notes|Piano notes]].

## Hints for the next session

- Push over SSH: the HTTPS token has no `workflow` scope (rejects commits touching `.github/workflows`), and GitHub redirects the repository to `MathStruct/Instruments`.
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or set `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh the living desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime). The window needs no web build.
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --no-default-features --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-112 window + *Setup* on the desktop and phone; T-111 re-record the live MIDI performance (scratching gone?); T-079 *Room engine* in a DAW; T-107 interactive Models/A-B/telemetry check; T-110 VST3 DAW check; T-109 and T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
