---
title: "E-026 — Quality levels and measured cost"
---
# E-026 — Quality levels and measured cost

**Status:** open (proposed) · **Scope:** rust, epiano · **Depends on:** [[e-012-clavinet-engine|E-012]], [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]], [[e-020-rhodes-suitcase-chain|E-020]]

**Read for that:** [[electric-piano-14-computational-cost|Electric piano 14]], [[t-029-quality-levels-and-cost-settings|T-029]], [[t-093-physical-reference-tier-and-live-budget|T-093]].

**What:** Map Ultra, High, Medium and Low to the real savings: number of modes, anti-aliasing per key, amplifier oversampling, speaker length. Use the shared adaptive quality and the offline upgrade to Ultra. Measure typical, pedalled and worst-case playing for all three instruments on the desktop and the Pi 3.

**Done when:** The tables on [[electric-piano-14-computational-cost|Electric piano 14]] hold measurements, with hardware, buffer size, sample rate, workload and missed deadlines; the default level meets the spec's budget; switching levels does not click.
