---
title: "T-138 — Electric grand: preamp, tone controls, tremolo and stereo output"
---
# T-138 — Electric grand: preamp, tone controls, tremolo and stereo output

**Status:** open (proposed) · **Scope:** julia, rust, dsp, piano · **Depends on:** [[t-134-electric-grand-sources-and-decisions|T-134]], [[t-137-pickup-output-in-the-piano-engine|T-137]]; shares its stages with [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]]

**Read for that:** [[electric-piano-08-preamp-amplifier-and-speaker|Electric piano 08]], [[electric-piano-09-tremolo-and-stereo-vibrato|Electric piano 09]], [[electric-piano-10-di-microphones-and-the-acoustic-sound|Electric piano 10]], [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]].

**What:** The part between pickups and outputs, from the manual or the schematic: tone controls, tremolo with rate and depth, stereo or not as the manual says, and the direct signal without them. The stages belong in `crates/dsp` and are shared with the electric pianos; whichever task comes first builds them. An amplifier is not part of the instrument: use the electric pianos', if one is built ([[e-021-external-valve-amplifier|E-021]]). The effects loop is left out, as the host has one.

**Done when:** Frequency responses match the published ones, or are marked as estimates; tremolo rate and depth as published; everything switched off is bit-identical to the pickup signal; no clicks when a control moves; golden vectors per stage.
