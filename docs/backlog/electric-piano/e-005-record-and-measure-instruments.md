---
title: "E-005 — Record and measure real instruments"
---
# E-005 — Record and measure real instruments

**Status:** open (proposed) · **Scope:** data, epiano · **Depends on:** [[e-003-data-survey-and-licences|E-003]], [[e-004-electric-piano-spec|E-004]]

**Read for that:** [[electric-piano-12-fitting-to-recordings|Electric piano 12]] (*Data*), [[electric-piano-10-di-microphones-and-the-acoustic-sound|Electric piano 10]], [[electric-piano-15-parameters-and-sources|Electric piano 15]] (*To be measured*), [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]].

**What:** **Needs the maintainer and access to instruments**; [[e-003-data-survey-and-licences|E-003]] found free data for a first Rhodes fit only, so the **Clavinet and the Wurlitzer come first**. Write the protocol first, then record:

1. DI of every key at 8–12 velocities, full decay and release, with a velocity reference (the instruments send no MIDI); key-up and pedal events alone; chords and repeated notes for validation. For the Clavinet: every pickup combination on some keys, tone switches, mute slider. Also from the instrument itself, since nothing is published: **how hard a held key presses its string**, the tip's travel, and the strings' lengths, tensions and masses on some keys ([[e-010-clavinet-reference-model|E-010]]).
2. The electronics stage by stage, with test signals at the harp, plate or pickup output.
3. If possible: bar motion on a few keys (vibrometer or high-speed camera) and the static pickup curve, which fix the amplitude scale the recordings leave open.

State the licence of our own recordings; keep them out of the repository.

**Done when:** The protocol is in the vault; for each instrument recorded, the data is stored with metadata and checksums, some notes per register are held out for validation, and what could not be measured is listed.
