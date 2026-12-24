---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

Closed [[t-109-missing-string-energy|T-109]] (2026-12-23): replaced `CoeffSet::levels`'s incoherent $t = 0$ sum (`crates/piano/src/dsp/coeffs.rs`) with the coherent 0.1 s modal-energy integral per partial on an adaptively bisected velocity grid (55 knots on `2026-12-18`, 0.027 dB worst interpolation error across all 88 keys × 498 velocities, linear-power interpolation/exact inverse across `−∞` knots), fixing the T-062/T-109 soft-pedal depth side effect across A1–C8 (`−2.95…−3.03 dB` full, `−9.06 dB` at C4 depth 9) and tightening `piano.rs`/`host.rs` back to `< 0.5 dB`. Diagnosed C8's remaining −3.0 dB whole-note gap (82% sub-3.5 kHz knock/4-layer soft-velocity extrapolation; 72–93% `< 100 Hz` room rumble at 0.3–1 s) and A0 2–3 kHz (partials +0.0 dB median; 54–59% between-partial energy), keeping `2026-12-18` unchanged. Completed Gemini Neon's second-family review of prior T-109 commits (`09cc1d0..c0b35c7`) and dual-family reviews/rechecks of the `CoeffSet` fix by Codex (`gpt-6.3-astra`/`gpt-6.2-sol`) and Claude 5.6 (`opus`/`sonnet`); all gates green.

Also [[t-132-green-gates-on-every-machine|T-132]] closed and the packages of [[t-113-distribution-packages|T-113]] checked (2026-12-23): CI was green on `main` for `6176fa5`, `c669cb5` and `dc62db9` in a row; one more random test failure (thread comparisons culling by wall-clock load) is fixed. The first full `release-test` run failed at `lintian` for unstripped binaries, so release builds now strip symbols (no function names in release backtraces); the second run passed for every archive, `.deb` and the Arch package. Both changes are in [pull request 32](https://github.com/MathStruct/Instruments/pull/32), merged without an independent review.

## Next task

**T-142 first** ([[t-142-standalone-crackle-under-load|T-142]], formerly T-133 and T-118 locally): RealtimeKit priority and a 2-thread default are implemented and committed, **not pushed**. A first review found that the overload fallback could not work and the app could be killed; fixed, reviewed by Codex, reworked after it, reviewed by Codex again and tested with real overruns (2026-12-24). The last small fixes wait for two reviewing families. The maintainer heard no crackle at *Medium* but still some at *Ultra* (2026-12-23). [[t-143-midi-assignment-in-the-standalone|T-143]] step A (invert a pedal: right click in the dock) is implemented and committed too, its review findings fixed, and waits for the same review; the maintainer's pedal works with it (2026-12-24). Then decide T-143 B and C (MIDI learn in the standalone, more targets).

**Maintainer:**
1. Install a package on a real desktop (window and sound), decide on the next release tag, then the first AUR upload of `mathstruct-instruments-bin` ([[t-113-distribution-packages|T-113]]).
2. Record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].
3. Take at least one prepared blinded listening test ([[testing-and-evaluation|Testing and evaluation]]) and choose the next open proposed task from [[backlog|Backlog]] (e.g. [[t-120-standalone-midi-timing|T-120]], [[t-122-engine-structure-before-new-kinds|T-122]]/[[t-121-reverb-crate|T-121]], or [[t-129-exact-block-wise-bridge|T-129]]).
4. Decide [[t-144-dull-literature-pianos|T-144]] (the literature pianos sound dull; cause measured). Switching models while notes ring works in the standalone (maintainer, 2026-12-23).
5. Live DAW checks for T-118 (swap under pedal) and T-119 (CLAP/VST3 bounce tail).

**Read for that** — [[t-109-missing-string-energy|T-109]], [[repository-audit-2026-12-22|Audit 2026-12-22]] (*In short*), [[backlog|Backlog]]; for pending releases/listening also [[t-113-distribution-packages|T-113]] and [[t-115-literature-pianos-listening-and-scores|T-115]].

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- Tests that need the coefficient worker's result call `SettingsRequests::refresh_sync` (plugin tests: `testing::settle_last_instance`), never a fixed sleep. Tests that compare two engines below Ultra give both a fixed load (`observe_block_load`), because the adaptive quality culls by wall-clock load.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Pre-existing T-029 note surfaced during T-109 review: in `Medium` quality (`symp_rate_div = 4`), `QuarterRateUpsampler` adds a 31.5-sample delay to the sympathetic prefix relative to undelayed `slow`/`fast` rest modes.
- Live hardware/CI/DAW checks pending with the maintainer: T-118/T-119 DAW listen/bounce; T-113 installed package on a desktop & first AUR upload; T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
