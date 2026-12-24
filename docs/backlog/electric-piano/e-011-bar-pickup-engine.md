---
title: "E-011 — Rust engine stage 1: a playable Tine Piano and Reed Piano through a DI"
---
# E-011 — Rust engine stage 1: a playable Tine Piano and Reed Piano through a DI

**Status:** open (proposed) · **Scope:** rust, dsp, epiano · **Depends on:** [[e-006-spike-pickup-map|E-006]], [[e-009-bar-pickup-reference-model|E-009]], T-122

**Read for that:** [[electric-piano-model-file|Electric piano model file]], [[electric-piano-13-real-time-implementation|Electric piano 13]], [[e-006-spike-pickup-map|E-006]] (outcome), [[overview|Overview]], [[plugin-formats|Plugin formats]] (audio-thread rules), [[t-016-parameter-changes-and-coefficient-swap|T-016]].

**What:** A new instrument crate on the shared parts that T-122 moves out of `crates/piano`: one state per key, modal bars, hammer pulses by velocity, the pickup map with the anti-aliasing of [[e-006-spike-pickup-map|E-006]], dampers and half-pedalling, one differentiator, the passive network, tuning. Mono core, no voice stealing; restrikes continue from the bar's current motion.

**Done when:** The golden vectors of both models match within the stated tolerance per stage; output independent of block size; correct at 44.1, 48 and 96 kHz; no allocation on the audio thread; CPU measured on the desktop and the Pi 3.
