---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[e-001-check-the-series-figures|E-001]] (2026-12-23): the electric piano series checked against service manuals, the 200A schematic and papers; results on [[electric-piano-15-parameters-and-sources|Electric piano 15]], series pages corrected. Before it, the electric piano's tasks E-001 to E-028 were written ([[backlog-electric-piano|Electric piano tasks]]); the split into *Electric piano* (Rhodes, Wurlitzer) and *Clavinet* is accepted, the rest of [[e-004-electric-piano-spec|E-004]] is a proposal. Documentation only. Last code task: [[t-109-missing-string-energy|T-109]].

## Next task

**Maintainer:**
1. Confirm CI stays green on `main` across 3 consecutive pushes to close [[t-132-green-gates-on-every-machine|T-132]] (this push is #2 after `6176fa5`) and verify `.github/workflows/release.yml` / first AUR upload of `mathstruct-instruments-bin` ([[t-113-distribution-packages|T-113]]).
2. Record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].
3. Take at least one prepared blinded listening test ([[testing-and-evaluation|Testing and evaluation]]) and choose the next open proposed task from [[backlog|Backlog]] (e.g. [[t-120-standalone-midi-timing|T-120]], [[t-122-engine-structure-before-new-kinds|T-122]]/[[t-121-reverb-crate|T-121]], or [[t-129-exact-block-wise-bridge|T-129]]).
4. Live DAW checks for T-118 (swap under pedal) and T-119 (CLAP/VST3 bounce tail).
5. Get two papers for the electric piano if possible: Gabrielli et al. 2020 and Pfeifle & Münster 2017 ([[electric-piano-15-parameters-and-sources|Electric piano 15]], *Sources*).

**Next electric-piano task:** [[e-002-clavinet-explanatory-pages|E-002]] (Clavinet pages), or [[e-003-data-survey-and-licences|E-003]]; [[e-006-spike-pickup-map|E-006]] is the first one with code. *Read for that:* the task's page and what it names.

**Read for that** — [[t-109-missing-string-energy|T-109]], [[t-132-green-gates-on-every-machine|T-132]], [[repository-audit-2026-12-22|Audit 2026-12-22]] (*In short*), [[backlog|Backlog]]; for pending releases/listening also [[t-113-distribution-packages|T-113]] and [[t-115-literature-pianos-listening-and-scores|T-115]].

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- Tests that need the coefficient worker's result call `SettingsRequests::refresh_sync` (plugin tests: `testing::settle_last_instance`), never a fixed sleep.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Pre-existing T-029 note surfaced during T-109 review: in `Medium` quality (`symp_rate_div = 4`), `QuarterRateUpsampler` adds a 31.5-sample delay to the sympathetic prefix relative to undelayed `slow`/`fast` rest modes.
- Live hardware/CI/DAW checks pending with the maintainer: T-132 3 green CI pushes; T-118/T-119 DAW listen/bounce; T-113 `release-test` & first AUR upload; T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
