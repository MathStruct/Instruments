---
title: "E-014 — Parameters, editor and presets for the electric pianos"
---
# E-014 — Parameters, editor and presets for the electric pianos

**Status:** open (proposed) · **Scope:** rust, gui, epiano · **Depends on:** [[e-004-electric-piano-spec|E-004]], [[e-012-clavinet-engine|E-012]], [[e-013-choose-the-instrument|E-013]]

**Read for that:** Spec 006 ([[e-004-electric-piano-spec|E-004]]), [[spec-003-piano-editor|Spec 003]], [[t-025-crates-params|T-025]], [[t-080-short-labels-and-hover-descriptions|T-080]], [[t-081-localisation|T-081]], [[t-019-state-and-presets|T-019]].

**What:** Two parameter lists, one for the *Electric Piano* (Tine Piano and Reed Piano) and one for the *Electric Clavichord* (D2 of [[e-004-electric-piano-spec|E-004]]). Plan the ids of each for all its kinds at once (ADR-0010), including those that come later (amplifier, tremolo, voicing, age), then build the views from the existing editor shell. Players expect the real panels: Rhodes volume, bass boost and Suitcase vibrato; Wurlitzer volume and tremolo depth; the Clavinet's pickup and tone switches and mute slider. A control that a model does not have is shown disabled with the reason. Labels, descriptions and translations, without the originals' names (*Names* in Spec 006); a few factory presets per instrument.

**Done when:** Every parameter is automatable, mapped to MIDI, translated and saved; the GUI smoke test and both validators pass; the maintainer has read the labels and tried the editor.
