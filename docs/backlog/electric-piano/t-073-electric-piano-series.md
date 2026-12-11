---
title: "T-073 — Electric piano series: the explanatory pages on modelling the Rhodes and the Wurlitzer"
---
# T-073 — Electric piano series: the explanatory pages on modelling the Rhodes and the Wurlitzer

**Status:** done (2026-12-11) · **Area:** docs, epiano · **Depends on:** —

**Read for that:** [[piano-00-overview|Piano 00]] and [[hammond-organ-00-overview|Hammond organ 00]] (the series to mirror), [[roadmap|Roadmap]] (T-031's steps), [[conventions|Conventions]].

**What:** the *explanatory series* step of [[backlog-electric-piano|T-031]], written ahead of the rest at the maintainer's request (2026-12-11): pages 00–14 in `docs/electric-piano/`, in the structure of the piano, pipe organ and Hammond series. They cover the clamped bar, the Rhodes tine and tonebar, the hammer, the Rhodes pickup, the Wurlitzer reed and pickup, dampers and noises, preamp, amplifier and speaker, tremolo and stereo vibrato, DI and microphones, models, relatives and ageing, fitting, real-time implementation, and cost and quality levels. The maintainer also asked whether a Yamaha CP-70/80 belongs to the family; page 00 answers that. Planning material only: no spec, no code, nothing decided.

**Done when:** the pages exist, link to each other and to the piano and Hammond pages they build on instead of repeating them, and name the choices the electric-piano spec has to make.

## Outcome

Fifteen pages, [[electric-piano-00-overview|Electric piano 00]] to [[electric-piano-14-computational-cost|14]], linked from the [[index|index]]; electric-piano terms are in the [[glossary|Glossary]]. The choices for the spec are on page 00 (*Questions for the electric piano spec*):

- which instruments: Rhodes Mark I Stage 73 and Wurlitzer 200A as references, one engine with two models;
- where the CP-70/80 belongs;
- whether the amplifier is built in: DI always, built-in chains bypassable;
- which data: none checked; our own DI recordings and stage measurements are best;
- whether voicing is a control;
- behavioural or circuit-level stages;
- a clean or an aged instrument;
- what runs on the Pi.

**The CP-70/80** is physically a piano (grand action, felt hammers, strings, piezo bridge pickups, no soundboard to speak of): electric only in how it is heard. It is proposed as a **piano variant** (Spec 001's engine with a pickup output instead of the soundboard), reusing this series' amplifier pages; the maintainer decides (page 00, question 2; page 11).

Main points the pages make:

- The bar (tine or reed) is a nearly linear modal system with **inharmonic** modes, the second at about 6.3 times the fundamental, more with a tip mass. It needs only 2–6 resonators per key.
- The timbre comes from a **nonlinear pickup map per key**: flux or capacitance against position, which is bell-shaped, voiced by the rest position. It must be applied per key before the sum. The output is the derivative of the summed maps, so ADAA fits the problem.
- Velocity changes timbre mostly through **amplitude into the pickup** (bark, growl), and a decaying note scans its own pickup curve, which page 12 uses to fit it.
- The engine reuses the piano's key states, resonators, hammers, dampers and coefficient swap, plus Hammond-style circuit stages.
- Cost is an estimate on page 14: ~0.07 GFLOP/s typical, ~0.18 pedalled, ~0.6 worst case. It is the cheapest physical instrument in typical playing and probably fits one Pi core at High or Ultra.

Figures marked *about* (tip hardness, decays, pickup geometry and voltage, tremolo rates, model years) and the e-piano literature entries must be checked against service manuals, the papers and a measured instrument first (page 00, last box).
