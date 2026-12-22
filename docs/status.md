---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

Dual-family review & fixes for [[t-118-notes-across-engine-swaps|T-118]], [[t-119-midi-and-clap-conformance|T-119]], and [[t-132-green-gates-on-every-machine|T-132]] (2026-12-22): merged `origin/claude/pensive-pascal-1ow2lu` (`aacd5b6`) into `main`, independently reviewed Claude Opus 5.6's diffs (`06c6330..aacd5b6`) with Gemini Neon and Codex (`gpt-6.3-astra`), and fixed all confirmed findings (H1 aliasing-safe constant CLAP `tail` in `crates/plugin/src/tail.rs`; M1/N1 `exchange.rs` `unsent` delivery progress, single-snapshot `offline`, modular wraparound; M2 `Engine::release_silent`/`sustain_engaged`/`set_sustain` eliminating spurious swap release & pedal noise; L1 CC 120/121 clearing CC 88; L2 `demos` CC 121 parity; L4 strict Julia `manifest_differences`; L5 boxed `Player::midi`). Fixes dual-family rechecked by Codex (`gpt-6.3-astra`/`gpt-6.2-sol`) and Claude (`opus`/`sonnet`); all gates green. T-118 and T-119 closed; T-132 awaits 3 green CI pushes on `main`.

## Next task

**Maintainer:**
1. Push `main` over SSH to verify CI green on `main` (closes [[t-132-green-gates-on-every-machine|T-132]] after 3 green pushes) and verify `.github/workflows/release.yml` / first AUR upload of `mathstruct-instruments-bin` ([[t-113-distribution-packages|T-113]]).
2. Record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].
3. Take at least one prepared blinded listening test ([[testing-and-evaluation|Testing and evaluation]]) and decide the next open task from [[backlog|Backlog]] (e.g. [[t-120-standalone-midi-timing|T-120]], [[t-122-engine-structure-before-new-kinds|T-122]]/[[t-121-reverb-crate|T-121]], or [[t-109-missing-string-energy|T-109]]).
4. Live DAW check for T-118 (swap under pedal) and T-119 (CLAP/VST3 bounce tail).

**Read for that** — [[t-118-notes-across-engine-swaps|T-118]], [[t-119-midi-and-clap-conformance|T-119]], [[t-132-green-gates-on-every-machine|T-132]], [[repository-audit-2026-12-22|Audit 2026-12-22]] (*In short*), [[backlog|Backlog]]; for pending releases/listening also [[t-113-distribution-packages|T-113]] and [[t-115-literature-pianos-listening-and-scores|T-115]].

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- Tests that need the coefficient worker's result call `SettingsRequests::refresh_sync` (plugin tests: `testing::settle_last_instance`), never a fixed sleep.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Live hardware/CI/DAW checks pending with the maintainer: T-132 3 green CI pushes; T-118/T-119 DAW listen/bounce; T-113 `release-test` & first AUR upload; T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
