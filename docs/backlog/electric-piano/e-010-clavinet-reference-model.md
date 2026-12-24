---
title: "E-010 — Julia reference model of the Clavinet, with a model from published values"
---
# E-010 — Julia reference model of the Clavinet, with a model from published values

**Status:** open (proposed) · **Scope:** julia, epiano · **Depends on:** [[e-002-clavinet-explanatory-pages|E-002]], [[e-007-spike-clavinet-string|E-007]], [[e-008-model-file-formats|E-008]]

**Read for that:** the Clavinet pages of [[e-002-clavinet-explanatory-pages|E-002]], [[e-007-spike-clavinet-string|E-007]] (outcome), [[t-096-piano-from-published-physical-measurements|T-096]].

**What:** The string method chosen in [[e-007-spike-clavinet-string|E-007]], tip strike and hold, release with yarn damping, mute slider, two pickups with their switch combinations, linear tone network. A first model from published values, under the same rules as [[e-009-bar-pickup-reference-model|E-009]].

**Done when:** It renders notes, releases, repeated notes and every pickup combination offline; tests cover partial frequencies against the stiff-string law, the pickup comb, and energy that never grows when the termination switches; golden vectors are written; the maintainer has clips.
