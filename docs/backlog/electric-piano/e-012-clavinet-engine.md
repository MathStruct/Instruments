---
title: "E-012 — Rust engine stage 1: a playable Electric Clavichord"
---
# E-012 — Rust engine stage 1: a playable Electric Clavichord

**Status:** open (proposed) · **Scope:** rust, dsp, epiano · **Depends on:** [[e-010-clavinet-reference-model|E-010]], [[e-011-bar-pickup-engine|E-011]], T-122

**Read for that:** [[e-007-spike-clavinet-string|E-007]] and [[e-010-clavinet-reference-model|E-010]] (outcomes), [[e-011-bar-pickup-engine|E-011]], [[plugin-formats|Plugin formats]] (audio-thread rules).

**What:** The Clavinet's core with strings, tip, release, yarn, pickups, switches and mute, sharing the pickup and network code of [[e-011-bar-pickup-engine|E-011]]. It is an instrument of its own, beside the *Electric Piano* (D2 of [[e-004-electric-piano-spec|E-004]], accepted). The sustain pedal has no counterpart on the instrument: ignored by default, and whether to offer it as an extra is the spec's choice.

**Done when:** The golden vectors match within the stated tolerance; stable under fast repeated notes and switch changes, without clicks from the switches; block-size independent; no allocation on the audio thread; CPU measured on the desktop and the Pi 3.
