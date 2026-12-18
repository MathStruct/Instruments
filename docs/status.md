---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-111-output-headroom-and-safety-limiter|T-111]] (2026-12-18): dense fortissimo playing clipped. The summed keys reached +7 dBFS at *Gain* 0 dB, and that crackled wherever the output became fixed-point (the maintainer heard it while recording a live MIDI performance). Two changes: *Gain* now defaults to −6 dB, in the factory presets too, and a zero-latency stereo-linked peak limiter (`instruments_dsp::limiter`, −1 dBFS ceiling) is the last stage of `AudioEngineSlot`, so it covers the plugin and the standalone. Not reviewed yet; the maintainer has Codex review the commit.

## Next task

Outcome of the Codex review of T-111 (fix what it finds), then what is left of [[t-109-missing-string-energy|T-109]] (C8's whole note −3 dB, the soft pedal's depth with the fast component), or another proposed piano task, e.g. [[t-096-piano-from-published-physical-measurements|T-096]].

**Read for that** — T-111's page (for the review), T-109's page, [[piano-notes|Piano notes]].

## Hints for the next session

- The standalone built in `nix develop` gets no sound on a non-NixOS PipeWire system (T-112 A); until T-112, run it with `ALSA_PLUGIN_DIR=$(nix eval --raw nixpkgs#pipewire.outPath)/lib/alsa-lib`.
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or set `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh the living desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-111 re-record the live MIDI performance (scratching gone?); T-079 *Room engine* in a DAW; T-107 interactive Models/A-B/telemetry check; T-110 VST3 DAW check; T-109 and T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
