---
title: "H-005 — The organ in the plugin and the app"
---
# H-005 — The organ in the plugin and the app

**Status:** open · **Scope:** rust, plugin, standalone · **Depends on:** [[t-122-engine-structure-before-new-kinds|T-122]], [[t-123-events-for-the-next-instruments|T-123]], H-003

**What:** Implement `Instrument` and `Engine` for the organ, with parameters, state, presets and an editor. What it needs from T-123: the manual (or MIDI channel) of a note; expression (CC 11); drawbars, tablets and Leslie speed as automatable parameters; a note's velocity as contact speed only. `Engine`'s sustain methods have no meaning here; the sustain pedal could switch the Leslie.

**Done when:** The organ plays from `Instruments.clap`, the VST3 and the standalone app, and all plugin gates pass.
