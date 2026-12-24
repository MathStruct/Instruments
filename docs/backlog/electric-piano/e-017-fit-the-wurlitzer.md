---
title: "E-017 — Fit the Wurlitzer"
---
# E-017 — Fit the Wurlitzer

**Status:** open (proposed) · **Scope:** julia, data, epiano · **Depends on:** [[e-009-bar-pickup-reference-model|E-009]], [[e-015-note-analysis-bars-and-pickups|E-015]], [[e-003-data-survey-and-licences|E-003]] (Sullivan's EP200), [[e-005-values-from-published-sources|E-005]]

**Read for that:** [[electric-piano-12-fitting-to-recordings|Electric piano 12]], [[electric-piano-05-the-wurlitzer-reed|Electric piano 05]], [[electric-piano-06-the-wurlitzer-pickup|Electric piano 06]], [[e-016-fit-the-rhodes|E-016]] (outcome).

**What:** Published values carry this model. The one free set, 42 notes of an EP200-series instrument at 20 pitches (CC BY), can correct them where it is reliable: overtone ratios and early decay of the reeds, and how the harmonics evolve. Its chain is unknown and may contain the built-in amplifier, the notes are normalised, cut off early and partly looped, so the pickup curve, levels and long decays stay as published or estimated. First find out from the files what they can determine, and hold some notes back.

The same pipeline for the reeds: no tonebar, a map with a floor, the high-pass of the bias network. Check from the schematic and the data whether the plate couples the reeds audibly ([[electric-piano-06-the-wurlitzer-pickup|Electric piano 06]]) and whether torsion shows in the attack ([[electric-piano-05-the-wurlitzer-reed|Electric piano 05]]). Many recordings contain the built-in amplifier; use them only once its model exists ([[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]]) and is fitted separately.

**Done when:** As for [[e-016-fit-the-rhodes|E-016]], plus a verdict with figures on plate coupling and torsion.
