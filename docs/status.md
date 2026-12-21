---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-117-literature-pianos-synthetic-knock-and-noises|T-117]] (2026-12-21): completed [[t-096-piano-from-published-physical-measurements|T-096]] D3 by adding first-principles MIT-licensed synthetic knock (`[attack]`, 5 ms step, 28 third-octave bands: Hunt–Crossley force pulse through board transfer + direct hammer–capo click + $(m_H v_H)^2$ key-bottom thump peaking at 7.5–7.9 ms) and mechanical noises (`[noises]`, 10 ms step: action-return/damper-landing release, board-coloured pedal down/up thumps, silent `pedal_breath`) in `LiteraturePiano.jl` (zero recordings read); exported the four MIT models to `2026-12-21-r2` (2.4 MB each, removing superseded `2026-12-21`, keeping `salamander-c5-literature/2026-12-21` untouched), added `export mit` and `noises.wav` clips in `data/t115/`, verified Rust golden parity (`2.3e-6`–`3.4e-6` across 1/64/513) and allocation-free *Key release noise* / *Pedal noise* controls across all four MIT designs. Independently reviewed by Codex `gpt-6.2-sol` and Claude Opus 5.5; all confirmed findings fixed, gates green.

## Next task

**Maintainer:** record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].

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
- Live hardware/DAW checks pending with the maintainer: T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
