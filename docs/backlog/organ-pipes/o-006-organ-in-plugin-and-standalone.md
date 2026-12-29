---
title: "O-006 — The organ in the plugin and the standalone app"
---
# O-006 — The organ in the plugin and the standalone app

**Status:** in progress (built 2026-12-23; reviewed by two other model families 2026-12-29, [[t-133-assemble-the-instruments|T-133]]) · **Scope:** rust, plugin, standalone, gui · **Depends on:** O-004, O-005

**What:** *Instruments Pipe Organ* as the second CLAP plugin of the bundle (also in the VST3), an editor, seven presets, and `--instrument pipe-organ` in the standalone app.

**How:** Play has the stops as pills per division, couplers, expression, tremulant and gain. Edit has wind, pipes, tuning and room. Below are the three keyboards, playable with the mouse. Texts are in English and German.

**Checked:** in-process host tests (`crates/plugin/tests/pipe_organ.rs`), an X11 test that draws the editor and plays its keyboard, both plugin validators.

**Left:** a DAW, a real MIDI keyboard. The window and the web remote came with [[o-008-organ-in-the-window-and-web-remote|O-008]], the Chinese texts with [[o-009-chinese-texts|O-009]].
