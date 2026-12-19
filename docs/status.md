---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-096-piano-from-published-physical-measurements|T-096]] (2026-12-19), merged: generator `training/src/piano/LiteraturePiano.jl` + `training/scripts/t096_literature_piano.jl export <name>|all`, five models in `models/piano/` (German Classical, Japanese Jazz, Parlour Grand, Studio Upright under MIT; `salamander-c5-literature` under CC BY 4.0). Reviewed by Claude Opus headless (10 findings, all fixed; triage on the page). Listening clips in `data/t096/<name>/`. Still open in T-096: listening (dead-spot keys listed in `docs/evaluation/t096-literature-pianos.md`), the hybrid's T-022/T-066 scores; the culling/parity question became [[t-114-golden-parity-without-culling|T-114]] (engine unchanged, test changes).

Claude Opus also reviewed `043d65c` (T-112 fixes), not yet triaged; review at `data/t112/REVIEW-from-claude.md`.

## Next task

**Triage and fix the T-112 review** (`data/t112/REVIEW-from-claude.md`): fix with a failing test first #1 (wrong system's error shown; per-system messages lost), #3 (*Setup* merge pairs a device with another system: merge system+device as one unit), #4 (exact device match case-sensitive), #5 (bump `PROTOCOL_VERSION`), #9 (tests for `wait_for_start` success, restore path, build-failure wait); record #2, #6, #7, #8 on T-112's page as known limits. Then [[t-114-golden-parity-without-culling|T-114]] (small) and [[t-113-distribution-packages|T-113]].

**Read for that** — T-112's *Review and triage*; the review file.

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
