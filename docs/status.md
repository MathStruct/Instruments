---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-119-midi-and-clap-conformance|T-119]] (2026-12-22): All Notes Off (CC 123 to 127) lifts the keys and leaves the pedals, by the maintainer's decision; CC 88 refines the next note's velocity; the plugin reports an infinite tail; a choke also ends the key's phantom resonators. On the branch `claude/pensive-pascal-1ow2lu`, not on `main`. Before it [[t-132-green-gates-on-every-machine|T-132]] and [[t-118-notes-across-engine-swaps|T-118]], merged with pull request 30. **The independent reviews of all three and of the [[repository-audit-2026-12-22|repository audit]] are with the maintainer; no findings are recorded yet.**

## Next task

**First:** the independent review of T-132, T-118 and T-119 (the last two change real-time code: two families): triage its findings, and see CI green on `main`. **Then suggested:** [[t-120-standalone-midi-timing|T-120]] (proposed; needs the maintainer's go-ahead, as do the other new tasks).

**Maintainer:**
1. Push `main` and `release-test` over SSH to verify `.github/workflows/release.yml` (`.deb` and Arch container checks, Windows/macOS builds), and perform the first AUR upload of `mathstruct-instruments-bin` ([[t-113-distribution-packages|T-113]]).
2. Record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].
3. Take at least one prepared blinded listening test ([[testing-and-evaluation|Testing and evaluation]]): no result is recorded for any of them, and it should decide between the piano tasks.
4. Decide next open piano task from [[backlog|Backlog]] (e.g. [[t-109-missing-string-energy|T-109]] remaining C8 whole-note & review, or propose/accept one of the T-085/T-086/T-097–T-106 plans).
5. For T-119: bounce a pedalled ending in a CLAP and a VST3 host and listen for a cut tail; say whether the plugin's URL, the README and the site should name `MathStruct/Instruments` instead of `DanielBoigk/Instruments`.

**Read for that** — the *Result* sections of T-132, T-118 and T-119, [[repository-audit-2026-12-22|the audit]] (*In short*, *Bugs*), the task's page, [[backlog|Backlog]]; for the maintainer's points also [[t-113-distribution-packages|T-113]] (*Result*) and [[t-115-literature-pianos-listening-and-scores|T-115]].

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- Tests that need the coefficient worker's result call `SettingsRequests::refresh_sync` (plugin tests: `testing::settle_last_instance`), never a fixed sleep.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Live hardware/CI/DAW checks pending with the maintainer: T-113 `release-test` & first AUR upload; T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
