---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-112-standalone-as-a-desktop-app|T-112]] review triage (2026-12-21): triaged `data/t112/REVIEW-from-claude.md` (#1–#9) and audited `043d65c` (Gemini Neon), fixing #1 (prefer start error over earlier selection error + per-system stderr logging), #3 (coupled `(system, device)` in `setup::merge`/`to_save`, refusing stale device edits after a system switch), #4 (3-tier exact-CS → exact-CI → substring-CI device matching), #6 (honour `priority::STOP` across `poll_until`, lazy selection/fallback, switch, and restart with clean `Ok(())` exit), #7 (one-shot `restart_with_retry` on `RETRY_NORMAL` when player is returned), #8 (retry post-stop when an earlier preferred system was skipped, and reject uncompiled systems before `stop()`), and #9 (missing regression tests); #2 kept as first-callback + 2 s timeout by design, #5 already done in T-095. Dual-family reviewed and rechecked by Codex (`gpt-6.2-sol`) and Claude (`opus`/`sonnet`); all gates green (`fmt`, `clippy`, Pi/Linux feature builds, workspace `nextest`, `gui-smoke-test.sh`).

## Next task

**Maintainer:** record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].

**Implement [[t-113-distribution-packages|T-113]]** (`.deb`, AUR `-bin` PKGBUILD, flake outputs & docs; D1–D7 accepted 2026-12-18).

**Read for that** — [[t-113-distribution-packages|T-113]] and the pages it names; for T-115: [[t-115-literature-pianos-listening-and-scores|T-115]] and [[t096-literature-pianos|the evaluation page]]'s *Listening clips*.

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Live hardware/DAW checks pending with the maintainer: T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
