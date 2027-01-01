---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**2027-01-01** — [[t-144-dull-literature-pianos|T-144]] is in progress. Compared all five literature pianos with recordings and repeated the swaps. Matched partials show excessive 2–4 kHz loss. Regenerating with stiff-string coupling alone missed the held-out 3 dB criterion on every design. Shipping models and licences are unchanged.

**Standalone** — [[t-142-standalone-crackle-under-load|T-142]] and [[t-143-midi-assignment-in-the-standalone|T-143]] step A integrated on main. RealtimeKit, two desktop threads by default and pedal inversion are in place. Switching models while notes ring works in the standalone (maintainer, 2026-12-23).

**Assembly** — [[t-133-assemble-the-instruments|T-133]] brought six instruments together. The overdriven tonewheel still aliases at 48 kHz. Tine Piano has Bright and Warm presets ([[backlog-electric-piano|electric piano]]). [[t-130-strike-to-strike-variation|T-130]] is built and reviewed.

## Next task

**Piano** — Investigate frequency-dependent bridge loading and radiation alongside the string loss law. Preserve MIT provenance by using recordings only for validation. Reserve fresh keys before testing another candidate. **Read for that** — [[t-144-dull-literature-pianos|T-144]], [[t-126-bridge-and-radiation-per-key|T-126]] and [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]].

**Standalone** — Recheck Ultra crackle under load. Medium was clean in the previous session. Decide separately on MIDI learn and additional targets in T-143 B and C. **Read for that** — [[t-142-standalone-crackle-under-load|T-142]], [[standalone-and-remote-control|Standalone and remote control]].

**Maintainer** — Desktop installation and release tag ([[t-113-distribution-packages|T-113]]), [[t-115-literature-pianos-listening-and-scores|T-115]] listening, T-118/T-119 and electric piano DAW checks, damper decision ([[t-127-damper-motion-and-release-velocity|T-127]]), ADR-0011 and T-130 listening. Electric piano papers still sought are Gabrielli et al. 2020 and Pfeifle & Münster 2017.

## Hints for the next session

- Build the release renderer and use the local Salamander V3 samples for `julia --project=training training/test/t144_bands.jl`. The decay comparison uses committed T-006 tables and runs in the Julia suite.
- Resume engine structure at [[t-122-engine-structure-before-new-kinds|T-122]] step 3 with [[t-121-reverb-crate|T-121]]. The prior handover at `ed7c08f` lists the remaining platform and listening checks.
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- Tests that need the coefficient worker's result call `SettingsRequests::refresh_sync` (plugin tests: `testing::settle_last_instance`), never a fixed sleep. Tests that compare two engines below Ultra give both a fixed load (`observe_block_load`), because the adaptive quality culls by wall-clock load.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- Faster full test run with the same checks (debug assertions stay on): `CARGO_PROFILE_DEV_OPT_LEVEL=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo nextest run`, 4 instead of 31 minutes on four cores.
