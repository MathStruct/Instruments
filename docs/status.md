---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

Codex review of [[t-111-output-headroom-and-safety-limiter|T-111]] and [[t-112-standalone-as-a-desktop-app|T-112]] (2026-12-19), triaged on T-112's page. The fixes are in `043d65c`: exact device match first, saving into inline and dotted tables, *Setup* merges per field against the page's base, a stream counts as started only once its callback runs, the automatic order tries the next system when a start fails, the player is waited for, re-selecting a busy ALSA device stops the stream first. T-111: the limiter's 40 ms hold is now in D2 (D2a) with a test. Two findings are cpal's own (PulseAudio's callback mutex, JACK's realloc on buffer-size change), recorded, not fixed.

## Next task

**First: Gemini review of `043d65c`** (T-112 review fixes) once agy's weekly quota resets (2026-12-20 18:00 UTC): no model other than Codex, which wrote them, had quota on 2026-12-19. Brief: the six requirements F1–F6 in T-112's *Review and triage*; defects only. Then [[t-113-distribution-packages|T-113]] (D1–D7 accepted, ready to build), or what is left of [[t-109-missing-string-energy|T-109]].

**Read for that** — T-112's *Review and triage* (for the review); T-113's page.

## Hints for the next session

- On this PC, install the app for the desktop menu with `nix profile install .#instruments` (replaces the `~/.local/bin/instruments-standalone` stop-gap that runs the binary under the system's loader).
- Push over SSH: the HTTPS token has no `workflow` scope (rejects commits touching `.github/workflows`), and GitHub redirects the repository to `MathStruct/Instruments`.
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or set `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh the living desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime). The window needs no web build.
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --no-default-features --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-112 window + *Setup* on the desktop and phone; T-111 re-record the live MIDI performance (scratching gone?); T-079 *Room engine* in a DAW; T-107 interactive Models/A-B/telemetry check; T-110 VST3 DAW check; T-109 and T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
