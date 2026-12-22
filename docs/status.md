---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[repository-audit-2026-12-22|Repository audit]] (2026-12-22): review of `06c6330` for shortcuts in the sound, bugs, performance and structure; no code changed. New proposed tasks T-118 to T-132. Two audible bugs reproduced (T-118), CI red on `main` because of two tests (T-132). **The report has not been reviewed by another family.**

## Next task

**Suggested:** [[t-132-green-gates-on-every-machine|T-132]] (CI green again), then [[t-118-notes-across-engine-swaps|T-118]]. Both need the maintainer's go-ahead, as do the priorities of the other new tasks.

**Maintainer:**
1. Push `main` and `release-test` over SSH to verify `.github/workflows/release.yml` (`.deb` and Arch container checks, Windows/macOS builds), and perform the first AUR upload of `mathstruct-instruments-bin` ([[t-113-distribution-packages|T-113]]).
2. Record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].
3. Take at least one prepared blinded listening test ([[testing-and-evaluation|Testing and evaluation]]): no result is recorded for any of them, and it should decide between the piano tasks.
4. Decide next open piano task from [[backlog|Backlog]] (e.g. [[t-109-missing-string-energy|T-109]] remaining C8 whole-note & review, or propose/accept one of the T-085/T-086/T-097–T-106 plans).

**Read for that** — [[repository-audit-2026-12-22|the audit]] (*In short*, *Bugs*), the task's page, [[backlog|Backlog]]; for the maintainer's points also [[t-113-distribution-packages|T-113]] (*Result*) and [[t-115-literature-pianos-listening-and-scores|T-115]].

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Live hardware/CI/DAW checks pending with the maintainer: T-113 `release-test` & first AUR upload; T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
