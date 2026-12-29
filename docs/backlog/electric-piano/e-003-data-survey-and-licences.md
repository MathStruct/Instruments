---
title: "E-003 — Survey recordings of the three instruments and their licences"
---
# E-003 — Survey recordings of the three instruments and their licences

**Status:** done (2026-12-24) · **Scope:** data, docs, epiano · **Depends on:** —

**Read for that:** [[electric-piano-10-di-microphones-and-the-acoustic-sound|Electric piano 10]], [[electric-piano-12-fitting-to-recordings|Electric piano 12]] (*Data*), [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-014-dataset-download-scripts|T-014]].

**What:** No electric-piano or Clavinet dataset has been checked. Search for free recordings of single notes, and for each record: instrument and model, licence from its official source, signal (DI, line or miked amplifier), keys and velocity layers, length and releases, effects, noise floor.

Rank them by use: fitting (DI, dry, several layers), validation only, unusable. Add a download script with checksums for those chosen. Recordings are never committed.

**Done when:** A table of candidates with licence and verdict per instrument; download scripts for the chosen sets; a clear statement for each instrument whether free data suffices or [[e-005-values-from-published-sources|E-005]] is needed.

## Outcome (2026-12-24)

The table of candidates with licences and verdicts is on [[electric-piano-12-fitting-to-recordings|Electric piano 12]] (*Data*), first measurements on [[electric-piano-15-parameters-and-sources|Electric piano 15]].

- **Rhodes:** free data suffices for a first fit (jRhodes3d, CC BY 4.0): bars, decays, pickup curve. Not for the absolute spectrum, the velocity law, releases and noises.
- **Wurlitzer:** free data does not suffice for a full fit; the rest comes from published values ([[e-005-values-from-published-sources|E-005]]).
- **Clavinet:** no usable recording at all; it stands on Gabrielli et al. 2013 and [[e-005-values-from-published-sources|E-005]].
- **Second search** (2026-12-24, after the maintainer ruled out own recordings): nothing new for either. Divine Samples' Wurlitzer 200A is free of charge, but its terms forbid passing the samples on and it needs a login; Keyboard Legacy's D6 states no licence. The set of Greg Sullivan also has a CP80, now used for the electric grand ([[t-135-electric-grand-data-and-measurements|T-135]]).

The licence of jRhodes3d was read from the repository's `LICENSE` and its history. Its author changed it from CC BY-NC to CC BY on 2026-11-22; the catalogue page at sfzinstruments.github.io still says NC. The download is pinned to the commit that made the change.

**For the maintainer:** ask Benjamin Dehli (Midnight Wurli) whether models may be fitted to his 200A samples; get the Freesound pack 3957 with a login if a second Rhodes is wanted; search date is December 2026, and only sites open to a script were read.
