---
title: "T-139 — The electric grand in the plugin: model choice, controls and editor"
---
# T-139 — The electric grand in the plugin: model choice, controls and editor

**Status:** open (proposed) · **Scope:** rust, gui, plugin, piano · **Depends on:** [[t-137-pickup-output-in-the-piano-engine|T-137]], [[t-138-electric-grand-preamp-and-tremolo|T-138]]

**Read for that:** [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[spec-003-piano-editor|Spec 003]], [[t-070-model-variants-and-selector|T-070]], [[t-107-model-selector-and-comparison-toolbox|T-107]], [[t-080-short-labels-and-hover-descriptions|T-080]], [[t-081-localisation|T-081]].

**What:** The electric grand appears in the piano's model selector. New parameters (tone controls, tremolo) join the piano's list with ids of their own; they are disabled for acoustic models with the reason, as soundboard and microphone controls are for this one. The room is off by default for it. Check what presets, saved projects and the web remote do when the model changes, and what happens to keys outside the range if the 73-key version is offered.

**Done when:** Switching between an acoustic and the electric model keeps no hanging notes and loses no settings; old projects open and sound as before; labels are translated and free of brand names; `clap-validator`, `vst3-validator` and the GUI smoke test pass; the maintainer has tried it.
