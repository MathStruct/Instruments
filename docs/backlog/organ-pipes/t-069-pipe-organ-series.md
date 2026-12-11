---
title: "T-069 — Pipe organ series: the explanatory pages on the physical modelling of a pipe organ"
aliases: ["backlog/pipe-organ/t-069-pipe-organ-series"]
---
# T-069 — Pipe organ series: the explanatory pages on the physical modelling of a pipe organ

**Status:** done (2026-12-11) · **Area:** docs, organ · **Depends on:** —

**Read for that:** [[piano-00-overview|Piano 00]] (the series to mirror), [[roadmap|Roadmap]] (T-033's steps), [[conventions|Conventions]].

**What:** the *explanatory series* step of [[backlog-organ-pipes|T-033]], written ahead of the rest at the maintainer's request (2026-12-11): pages 00–14 in `docs/pipe-organ/`, in the piano series' structure — air column, waveguide, losses and radiation, flue jet, speech and voicing, reed pipe, ranks and scaling, wind system, coupled pipes, action and swell, placement and room, fitting, real-time implementation, cost and quality levels. Planning material only: no spec, no code, nothing decided.

**Done when:** the pages exist, link to each other and to the piano pages they build on instead of repeating them, and name the choices the organ spec has to make.

## Outcome

Fifteen pages, [[pipe-organ-00-overview|Pipe organ 00]] to [[pipe-organ-14-computational-cost|14]], linked from the [[index|index]]; organ terms in the [[glossary|Glossary]]. The choices for the organ spec are collected on page 00 (*Questions for the organ spec*): which organ (style, disposition, action), which data (no organ dataset has been checked against [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]] yet), a measured organ before the physical one, whether the room belongs to the instrument, and how many pipes fit on the Raspberry Pi. Page 13 calls waveguide + exciter the likely method for physical pipes, with measured pipes as first stage and fallback; page 14's costs are flop-count estimates scaled from T-011, to be replaced by a spike's measurements. Two things are worth checking first when T-033 starts: fitting a self-oscillator (page 12, step 3: harmonic balance against short attack simulations) and the per-pipe cost of the kernel (page 14).
