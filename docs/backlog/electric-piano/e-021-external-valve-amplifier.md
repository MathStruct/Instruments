---
title: "E-021 — An external valve amplifier for the Rhodes and the Clavinet: decide, then build"
---
# E-021 — An external valve amplifier for the Rhodes and the Clavinet: decide, then build

**Status:** open (proposed) · **Scope:** julia, rust, dsp, epiano · **Depends on:** [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]]

**Read for that:** [[electric-piano-08-preamp-amplifier-and-speaker|Electric piano 08]] (*Which chains to include*), Spec 006 ([[e-004-electric-piano-spec|E-004]], D4).

**What:** Both instruments have no amplifier of their own and many known recordings use an overdriven one. Decide with the maintainer: (a) leave it to the user's own plugins; (b) one behavioural valve amplifier with cabinet from the shared stages; (c) a circuit-level one. Recommendation: (b), after listening to the DI models through a free amplifier plugin. Name it by type, not by brand.

**Done when:** The decision is recorded in the spec. If built: as for [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]], with aliasing measured at full drive.
