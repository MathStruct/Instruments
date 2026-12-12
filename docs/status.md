---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-078-room-in-the-products|T-078]] part B adds the T-076 room to the piano engine, with *Room* (default off) and *Room level* parameters. It adds no latency, because the wet kernel is shifted 24 samples earlier. Switching uses 20 ms ramps, and bypass is bit-identical. On the desktop at 48 kHz and 128 frames the room peaks at 0.062 ms. The standalone app has the room too, but off by default for now.

## Next task

[[t-078-room-in-the-products|T-078]] part C: the room on by default in the standalone app, with a preset chosen from callback measurements with the piano on the desktop and the Pi 3.

The plan is in T-078's *Part C plan*. It waits for the maintainer's answers to C1–C3 and for the Pi's ssh access (prerequisite 1).

**Read for that:** [[t-078-room-in-the-products|T-078]] (*Part B design*, *Part B implementation*, *Part C plan*), [[t-026-standalone-app|T-026]], [[t-055-profiling-on-the-raspberry-pi-3|T-055]], [[t-029-quality-levels-and-cost-settings|T-029]].

## Hints for the next session

- The Pi is measured over ssh with a cross-built test binary. Nothing is built on the Pi and no agent runs there; the steps are in *Part C plan*.
- The room lives in `crates/piano/src/dsp/room.rs`. Reduced presets (second-order early part, late tail truncated at −60 dB) need a kernel builder variant next to `RoomSetup::octave_wet_kernel`.
- The cost measurement is `cargo test --release -p instruments-piano --lib room_cost -- --ignored --nocapture`.
- The standalone default is a settings question, because the parameter default stays off for the plugin. See how the standalone loads its defaults in `crates/standalone/src/settings.rs`.
- Pending piano listening and model-selection decisions are under *Left over* in [[backlog|Backlog]].
