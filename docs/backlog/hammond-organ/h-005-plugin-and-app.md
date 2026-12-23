---
title: "H-005 — The organ in the plugin and the app"
---
# H-005 — The organ in the plugin and the app

**Status:** open · **Scope:** rust, plugin, standalone · **Depends on:** [[t-122-engine-structure-before-new-kinds|T-122]], [[t-123-events-for-the-next-instruments|T-123]], H-003

**What:** Implement `Instrument` and `Engine` for the organ, with parameters, state, presets and an editor. What it needs from T-123: the manual (or MIDI channel) of a note; expression (CC 11); drawbars, tablets and Leslie speed as automatable parameters; a note's velocity as contact speed only. `Engine`'s sustain methods have no meaning here; the sustain pedal could switch the Leslie.

The [[h-008-settings-to-experiment|settings]] become parameters too, most of them on a page for experts.

**Names and notices, before anything is released:** "Hammond" and "Leslie" are trademarks. Product, plugin, presets, logo and web address use neutral words (*tonewheel organ*, *rotary speaker*); the real names appear at most in descriptions, with a note that the project is not affiliated with their owner. The organ is called **Tonewheel Organ** (maintainer, 2026-12-23): crate `instruments-tonewheel-organ`, type `TonewheelOrgan`. Its speaker is the **Rotary Speaker** (`RotarySpeed`, `RotaryOn`, `RotaryBalance`). These pages keep the real names, because they describe the real instrument. Whether "B-3" is registered was not found out. `NOTICE` names the papers and collections whose measurements the model uses.

**Done when:** The organ plays from `Instruments.clap`, the VST3 and the standalone app, and all plugin gates pass.
