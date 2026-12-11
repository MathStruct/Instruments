---
title: "T-072 — Hammond organ series: the explanatory pages on modelling a tonewheel organ and its Leslie"
---
# T-072 — Hammond organ series: the explanatory pages on modelling a tonewheel organ and its Leslie

**Status:** done (2026-12-11) · **Area:** docs, organ · **Depends on:** —

**Read for that:** [[piano-00-overview|Piano 00]] and [[pipe-organ-00-overview|Pipe organ 00]] (the series to mirror), [[roadmap|Roadmap]] (T-032's steps), [[conventions|Conventions]].

**What:** the *explanatory series* step of [[backlog-hammond-organ|T-032]], written ahead of the rest at the maintainer's request (2026-12-11): pages 00–14 in `docs/hammond-organ/`, in the structure of the piano and pipe organ series — tonewheel generator, tonewheel and pickup, leakage and noise, drawbars and the mixing network, key contacts and click, percussion, vibrato/chorus scanner, preamp and overdrive, Leslie rotors, Leslie cabinet and microphones, manuals/models/ageing, fitting, real-time implementation, cost and quality levels. Planning material only: no spec, no code, nothing decided.

**Done when:** the pages exist, link to each other and to the piano and pipe organ pages they build on instead of repeating them, and name the choices the Hammond spec has to make.

## Outcome

Fifteen pages, [[hammond-organ-00-overview|Hammond organ 00]] to [[hammond-organ-14-computational-cost|14]], linked from the [[index|index]]; Hammond terms in the [[glossary|Glossary]]. The choices for the spec are collected on page 00 (*Questions for the Hammond spec*): which instrument (B-3/C-3 + Leslie 122 as the reference, spinets as variants), whether the Leslie is built in (likely: yes, with a bypass), which data (no Hammond data checked against [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]; much of the instrument can be measured stage by stage rather than fitted, page 12), behavioural vs circuit-level stages, a clean vs aged instrument, and what runs on the Pi.

Main points the pages make: the Hammond is a fixed pipeline, not voices — 91 always-running wheels with exact gear-ratio frequencies (fixed-point phases), keys only switch them; its "harmonics" are tempered wheels (1⅗′ is 14 cents sharp); chords do not simply add (resistive busbar network); the click is the switching of running sines, computed with band-limited steps; the stages after the keys are deterministic, so Julia/Rust golden vectors work sample by sample (unlike the pipe organ). Page 14's cost is an estimate: ~0.2–0.3 GFLOP/s, nearly independent of the number of notes, but mostly serial code — so the first thing to measure when T-032 starts is the engine on the Raspberry Pi 3. Figures marked *about* (wheel filters, contact timing, drawbar law, scanner and Leslie speeds, percussion decay) must be checked against the service manuals and a measured instrument first (page 00, last box).
