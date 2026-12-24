---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**Pipe organ, first version** ([[spec-005-pipe-organ|Spec 005]], O-001 to O-006, 2026-12-23), on branch `claude/confident-hawking-ylervj`, not merged. Two manuals and pedal, 15 stops, 874 self-oscillating pipes from published physics (no recordings), wind, tremulant, swell box, room. It is the second plugin of the bundle, with its own editor, and plays in the standalone from MIDI. New shared behaviour: `Instrument::route_key` (MIDI channel to keyboard), `Instrument::EXPRESSION` (controller 11), key tables of 256 codes. The piano's tests are unchanged and pass.

**Not done:** the independent review by two model families that AGENTS.md requires for numerical and real-time code; listening; any comparison with real pipes; Pi 3, DAW and hardware checks.
[[e-001-check-the-series-figures|E-001]] (2026-12-23): the electric piano series checked against service manuals, the 200A schematic and papers; results on [[electric-piano-15-parameters-and-sources|Electric piano 15]], series pages corrected. Before it, the electric piano's tasks E-001 to E-028 were written ([[backlog-electric-piano|Electric piano tasks]]); the split into *Electric piano* (Rhodes, Wurlitzer) and *Clavinet* is accepted, the rest of [[e-004-electric-piano-spec|E-004]] is a proposal. Documentation only. Last code task: [[t-109-missing-string-energy|T-109]].

## Next task

**Organ:** independent review of the branch (O-002 to O-006), then the maintainer's listening ([[o-007-compare-with-real-pipes|O-007]]) and [[o-008-organ-in-the-window-and-web-remote|O-008]]. **Read for that** — [[spec-005-pipe-organ|Spec 005]] and the task's page.

**Maintainer:**
1. Install a package on a real desktop (window and sound), decide on the next release tag, then the first AUR upload of `mathstruct-instruments-bin` ([[t-113-distribution-packages|T-113]]).
2. Record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].
3. Take at least one prepared blinded listening test ([[testing-and-evaluation|Testing and evaluation]]) and choose the next open proposed task from [[backlog|Backlog]] (e.g. [[t-120-standalone-midi-timing|T-120]], [[t-122-engine-structure-before-new-kinds|T-122]]/[[t-121-reverb-crate|T-121]], or [[t-129-exact-block-wise-bridge|T-129]]).
4. Live DAW checks for T-118 (swap under pedal) and T-119 (CLAP/VST3 bounce tail).
5. Get two papers for the electric piano if possible: Gabrielli et al. 2020 and Pfeifle & Münster 2017 ([[electric-piano-15-parameters-and-sources|Electric piano 15]], *Sources*).

**Next electric-piano task:** [[e-002-clavinet-explanatory-pages|E-002]] (Clavinet pages), or [[e-003-data-survey-and-licences|E-003]]; [[e-006-spike-pickup-map|E-006]] is the first one with code. *Read for that:* the task's page and what it names.

**Read for that** (piano) — [[t-109-missing-string-energy|T-109]], [[repository-audit-2026-12-22|Audit 2026-12-22]] (*In short*), [[backlog|Backlog]]; for pending releases/listening also [[t-113-distribution-packages|T-113]] and [[t-115-literature-pianos-listening-and-scores|T-115]].

## Hints for the next session

- After a change to `training/src/organ/PipeOrgan.jl`: `o002_pipe_organ.jl report` (15 s) shows tuning, speech and spectrum; `export VERSION` (30 s) writes the model file. Commit the Julia code first, since the manifest records the commit.
- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- Tests that need the coefficient worker's result call `SettingsRequests::refresh_sync` (plugin tests: `testing::settle_last_instance`), never a fixed sleep. Tests that compare two engines below Ultra give both a fixed load (`observe_block_load`), because the adaptive quality culls by wall-clock load.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Pre-existing T-029 note surfaced during T-109 review: in `Medium` quality (`symp_rate_div = 4`), `QuarterRateUpsampler` adds a 31.5-sample delay to the sympathetic prefix relative to undelayed `slow`/`fast` rest modes.
- Live hardware/CI/DAW checks pending with the maintainer: T-118/T-119 DAW listen/bounce; T-113 installed package on a desktop & first AUR upload; T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
