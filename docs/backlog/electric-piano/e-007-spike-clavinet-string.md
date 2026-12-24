---
title: "E-007 — Spike: a string with a moving termination for the Clavinet"
---
# E-007 — Spike: a string with a moving termination for the Clavinet

**Status:** open (proposed) · **Scope:** julia, rust, dsp, epiano · **Depends on:** [[e-002-clavinet-explanatory-pages|E-002]]

**Read for that:** the Clavinet pages of [[e-002-clavinet-explanatory-pages|E-002]], [[t-042-hammer-contact-onset|T-042]], [[t-098-digital-waveguide-piano|T-098]], [[t-058-physical-strings|T-058]].

**What:** The Clavinet's string changes length when the tip lands and when it leaves, which the piano's fixed modes do not cover. Compare in Julia, against a fine finite-difference reference:

1. **Two modal sets** (held and released) with a projection of the state at each change;
2. a **digital waveguide** with a switched termination (Gabrielli et al. 2013);
3. held modes with a **fitted excitation**, and a fitted release transient.

Judge the attack, the release, repeated notes, stability and energy at the switch, and the cost in Rust.

**Done when:** A recommendation with error, stability and cost figures for all three, and what it means for the model file ([[e-008-model-file-formats|E-008]]).
