---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-116-literature-pianos-acoustics-and-coupling-fixes|T-116]] (2026-12-21): fixed five physical defects in the `2026-12-19` literature pianos (coupled pitch pulling/wolf tones, upside-down radiation tilt & 24×22 HF aliasing, missing baseline loss $b_1$ / wound→plain cliff, over-stiff hammers, hybrid over-coupling); re-exported all five models as `2026-12-21`, triaged independent Claude Opus 5.5 High review (13 confirmed findings fixed with regression tests), refreshed Rust-engine `data/t115/` listening clips (`t096_literature_piano.jl listen`), and committed refreshed hybrid T-022/T-066 scores (`t022_literature_t116*`) on [[t096-literature-pianos|the evaluation page]]. Gates green.

## Next task

**Maintainer:** listen to the refreshed `2026-12-21` clips in `data/t115/<design>/{notes,chord,phrase}.wav` (or play live in `instruments-standalone --models-dir models/piano`) and record a verdict per design in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table, then close [[t-115-literature-pianos-listening-and-scores|T-115]].

**Triage the T-095 review** (Mistral, on the maintainer's other machine; diff `git diff 718b637 3c57166`), then triage the T-112 review (`data/t112/REVIEW-from-claude.md`; #5 done by T-095), then [[t-114-golden-parity-without-culling|T-114]] and [[t-113-distribution-packages|T-113]].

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
