---
title: "C-003 — The combo organs in the plugin and the app"
---
# C-003 — The combo organs in the plugin and the app

**Status:** open · **Scope:** rust, plugin, standalone · **Depends on:** [[t-122-engine-structure-before-new-kinds|T-122]], [[t-123-events-for-the-next-instruments|T-123]], C-002

**What:** Implement `Instrument` and `Engine` for both models, together with [[h-005-plugin-and-app|H-005]], whose rules for names and notices hold here too. Drawbars and tabs become parameters. The tone controls redraw the circuit and need a glide before they can be automated.

**Done when:** Both organs play from `Instruments.clap`, the VST3 and the standalone app, and all plugin gates pass.
