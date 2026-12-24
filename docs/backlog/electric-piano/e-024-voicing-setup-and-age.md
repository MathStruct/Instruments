---
title: "E-024 — Voicing, setup and age as controls"
---
# E-024 — Voicing, setup and age as controls

**Status:** open (proposed) · **Scope:** rust, gui, julia, epiano · **Depends on:** [[e-014-parameters-editor-and-presets|E-014]], [[e-016-fit-the-rhodes|E-016]], [[e-017-fit-the-wurlitzer|E-017]], [[e-018-fit-the-clavinet|E-018]]

**Read for that:** [[electric-piano-11-models-relatives-and-ageing|Electric piano 11]] (*Ageing and setup*), [[electric-piano-04-the-rhodes-pickup|Electric piano 04]] (*Voicing*), [[t-047-editor-inspector|T-047]], [[t-090-note-settings-from-a-right-click-on-a-key|T-090]].

**What:** Voicing globally and per key (the rest position at the pickup), hammer tip hardness, tonebar detuning for the Rhodes, string and yarn condition for the Clavinet; an *age* control that draws per-key deviations from the fitted spread, fixed by a seed saved with the project.

**Done when:** At neutral settings the output is bit-identical to the model; the same seed gives the same instrument after reload; level stays within a stated range over the voicing travel; per-key edits work in the inspector.
