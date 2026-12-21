---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-114-golden-parity-without-culling|T-114]] (2026-12-21): allowed `disable_culling` through `QualityProfile::sanitized()` on `Custom` at 1× rate (clearing `adaptive_quality`; default `Ultra` and `SettingsRequests`/CLAP unchanged); updated all 11 committed piano golden tests to measure parity with culling off at `1e-4` across block sizes 1/64/513 (`2.3e-6`–`3.4e-6` on the five literature models), tightened the four MIT `manifest.toml` files and `t096_literature_piano.jl` back to `1e-4`, and added per-model Ultra culling-cost tests (`4.1e-5`–`1.01e-4` MIT, `7.8e-6` hybrid, `1.9e-6` `salamander-c5-physical`). Independently reviewed by Codex `gpt-6.2-sol` and Claude Opus; all confirmed findings fixed, gates green.

## Next task

**Maintainer:** record per-design verdicts for the `2026-12-21` literature pianos in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]] (initial listening feedback 2026-12-21: "definitely better").

**Triage the T-095 review** (Mistral, on the maintainer's other machine; diff `git diff 718b637 3c57166`), then triage the T-112 review (`data/t112/REVIEW-from-claude.md`; #5 done by T-095), then [[t-113-distribution-packages|T-113]].

**Read for that** — [[t-115-literature-pianos-listening-and-scores|T-115]] and [[t096-literature-pianos|the evaluation page]]'s *Listening clips*; for T-095: its *Design* and *Implementation*, the review file.

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Live hardware/DAW checks pending with the maintainer: T-115 (`2026-12-21`); T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
