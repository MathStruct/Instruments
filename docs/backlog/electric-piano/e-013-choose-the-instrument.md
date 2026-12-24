---
title: "E-013 — Choose the instrument in the plugin, the standalone app and the web remote"
---
# E-013 — Choose the instrument in the plugin, the standalone app and the web remote

**Status:** open (proposed) · **Scope:** rust, plugin, standalone, gui, epiano · **Depends on:** [[e-011-bar-pickup-engine|E-011]], T-122

**Read for that:** [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], [[t-071-one-plugin-for-all-instruments|T-071]] (D2), [[t-107-model-selector-and-comparison-toolbox|T-107]], [[t-118-notes-across-engine-swaps|T-118]], [[t-027-egui-web-remote|T-027]].

**What:** The piano is still the only instrument, so nothing can switch. Add the choice to the plugin, the standalone app (also on its command line) and the web remote:

- the instrument is part of the state and of every preset; old projects open as the piano;
- parameter ids follow T-071 D2, and CLAP and VST3 hosts are told about the changed list correctly;
- only the chosen engine and model are built in memory; the switch happens off the audio thread, without hanging notes;
- the keyboard shows the instrument's own key range.

The *Electric Piano* comes first; the *Electric Clavichord* is added once [[e-012-clavinet-engine|E-012]] is done. Useful for the Hammond and the pipe organ as well.

**Done when:** Switching works in both plugin formats, the app and the remote; state and presets survive save and reload, including those from before; `clap-validator`, `vst3-validator` and the GUI smoke test pass; a DAW check by the maintainer is listed.
