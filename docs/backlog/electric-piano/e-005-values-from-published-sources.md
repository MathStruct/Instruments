---
title: "E-005 — Missing values from published sources, instead of own measurements"
---
# E-005 — Missing values from published sources, instead of own measurements

**Status:** open (proposed) · **Scope:** data, docs, epiano · **Depends on:** [[e-001-check-the-series-figures|E-001]], [[e-003-data-survey-and-licences|E-003]] (done)

**Read for that:** [[electric-piano-21-what-the-sources-contain|Electric piano 21]] (what has been read and what not), [[electric-piano-15-parameters-and-sources|Electric piano 15]] (*Missing values*), [[electric-piano-12-fitting-to-recordings|Electric piano 12]] (*Data*), [[electric-piano-18-the-clavinet-pickups-and-preamp|Electric piano 18]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]].

**What:** The maintainer cannot record or measure real instruments (2026-12-24). Everything has to come from what is freely available. Until then this task was a recording plan. Now it goes through the list of missing values and finds, for each, a published figure, a derivation from published figures, or a marked estimate with a range.

Sources to work through first:

- **Wurlitzer:** Pfeifle's DAFx-17 paper (the server returned no PDF on 2026-12-24 either; try the authors' pages and other archives); reed dimensions on ep-forum.com, topic 8418 (measured on a 140B); the documentation of [OpenWurli](https://github.com/hal0zer0/openwurli), a model of the 200A under GPL-3.0. Its code and tables are **not** taken over; what counts is where its figures come from, and those sources are cited.
- **Clavinet:** Gabrielli et al. 2013, the service manual and schematics, patents, string makers' tables for lengths and gauges. How hard a held key presses its string has no source so far: derive a range from the key's weight and lever, and say how much the sound depends on it ([[e-010-clavinet-reference-model|E-010]]).
- **All:** patents and manuals for hammers, dampers, pickup geometry; schematics for circuits, simulated instead of measured.

Recordings under unclear or closed terms (videos, commercial libraries, packs without a licence) are not downloaded or fitted. Playing that is free to listen to may be compared by ear.

**Done when:** Every row of the list has a figure with its source, a derivation, or an estimate with a range and its effect on the sound; the parameter tables say which is which; what stays unknown is a control in the editor or a stated assumption, not a silent guess.
