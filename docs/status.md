---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**2027-01-01:** Integrated [[t-142-standalone-crackle-under-load|T-142]] and [[t-143-midi-assignment-in-the-standalone|T-143]] step A with all six instruments. RealtimeKit priority, two desktop threads by default and pedal inversion are in place. Scheduling guard fixes and validation are recorded on T-142. [[t-144-dull-literature-pianos|T-144]] records the literature piano measurements and remains proposed.

**Six instruments in one plugin and app** ([[t-133-assemble-the-instruments|T-133]]), on `main` since 2026-12-29: piano, pipe organ, tonewheel organ, drawbar and tab combo organ, and since 2026-12-26 the *Electric Piano* ([[e-013-choose-the-instrument|E-013]]), each with its editor in the plugin, the window and the web remote, in English, German and Chinese. All branches came to `main` with pull request #34; continue from `main`. Channels choose keyboards, controllers 11 and 1 move a parameter the instrument names: [[adr-0011-keyboards-as-key-codes-controls-as-parameters|ADR-0011]], proposed. Each instrument's own handover is on its category page: [[backlog-organ-pipes|pipe organ]], [[backlog-hammond-organ|Hammond]], [[backlog-combo-organ|combo organs]], [[backlog-electric-piano|electric piano]].

**Engine structure:** one core per kind of piano behind one engine (step 1); the coefficient worker, load controller and noise bands left the piano for shared crates, sound bit-identical ([[t-122-engine-structure-before-new-kinds|T-122]], steps 1, 2 and 4: also one reader per kind of piano model).

**Review:** two other model families read everything new compared with `main`; findings, fixes and open points are in [[t-133-assemble-the-instruments|T-133]] (*Review*).

**Piano:** [[t-130-strike-to-strike-variation|T-130]] built and reviewed. Measured, nothing built: [[t-127-damper-motion-and-release-velocity|T-127]] (real dampers are about three times faster than ours), [[t-131-duplex-scale-and-pitch-glide|T-131]] (glide under 1 cent, duplex 30 dB down or more).

**Not done:** the overdriven tonewheel organ's aliases at 48 kHz (T-133, *Open*); all listening; Pi 3 and DAW checks.

## Next task

**Next:** Recheck the remaining Ultra crackle under load. Medium was clean in the previous listening session. **Read for that** — [[t-142-standalone-crackle-under-load|T-142]], [[standalone-and-remote-control|Standalone and remote control]]. Decide separately on MIDI learn and additional targets in T-143 B and C.

**Assembly:** merge what the instrument sessions push next. **Piano:** the damper decision below, then T-122 step 3 with [[t-121-reverb-crate|T-121]]. **Read for that** — T-133, T-127 (*What follows*), T-122.

**Maintainer:**
1. Install a package on a real desktop (window and sound), decide on the next release tag, then the first AUR upload of `mathstruct-instruments-bin` ([[t-113-distribution-packages|T-113]]).
2. Record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].
3. Take at least one prepared blinded listening test ([[testing-and-evaluation|Testing and evaluation]]) and choose the next open proposed task from [[backlog|Backlog]] (e.g. [[t-120-standalone-midi-timing|T-120]], [[t-122-engine-structure-before-new-kinds|T-122]]/[[t-121-reverb-crate|T-121]], or [[t-129-exact-block-wise-bridge|T-129]]).
4. Live DAW checks for T-118 (swap under pedal), T-119 (CLAP/VST3 bounce tail) and the *Electric Piano* ([[e-013-choose-the-instrument|E-013]]).
5. Decide on the dampers: listen to `data/t127/listening/` (`t127_dampers.jl listen`), choose an option in T-127. Accept or change ADR-0011. Listen to T-130 (`python3 scripts/listening-test.py data/t130/listening`, made as its page says).
6. Get two papers for the electric piano if possible: Gabrielli et al. 2020 and Pfeifle & Münster 2017 ([[electric-piano-15-parameters-and-sources|Electric piano 15]], *Sources*).
7. Decide [[t-144-dull-literature-pianos|T-144]] (the literature pianos sound dull; cause measured). Switching models while notes ring works in the standalone (maintainer, 2026-12-23).

**Electric piano** (branch `claude/electric-piano`, which contains the piano branch): Tine Piano and Reed Piano play in plugin, app and web remote ([[e-013-choose-the-instrument|E-013]]); there are two Tine Pianos, *Bright* from published values and *Warm* fitted to recordings, each with a preset ([[e-016-fit-the-rhodes|E-016]]). What can come next is on [[backlog-electric-piano|its category page]]; the sources need not be read again.

**Read for that** (piano) — [[t-130-strike-to-strike-variation|T-130]], [[repository-audit-2026-12-22|Audit 2026-12-22]] (*In short*), [[backlog|Backlog]]; for pending releases/listening also [[t-113-distribution-packages|T-113]] and [[t-115-literature-pianos-listening-and-scores|T-115]].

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
- Faster full test run with the same checks (debug assertions stay on): `CARGO_PROFILE_DEV_OPT_LEVEL=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo nextest run`, 4 instead of 31 minutes on four cores.
