---
title: "O-003 — Reed pipes with a beating tongue"
---
# O-003 — Reed pipes with a beating tongue

**Status:** in progress (built 2026-12-23; reviewed by two other model families 2026-12-29, [[t-133-assemble-the-instruments|T-133]]) · **Scope:** julia, rust, dsp · **Depends on:** O-001

**Read for that:** [[spec-005-pipe-organ|Spec 005]], [[pipe-organ-06-the-reed-pipe|Pipe organ 06]].

**What:** Trumpet, Oboe and Posaune: a tongue that closes against its shallot, on a conical resonator.

**How:** the tongue is a mass and spring at twice the sample rate with a stiff contact. The flow through its opening and the pressure of the cone are solved together as a quadratic in every sample. A half-band filter returns to the engine's rate.

**Checked:** golden vectors over the onset, then level within 1 %: the beating contact magnifies rounding differences, so two correct implementations drift apart sample by sample after the onset. All reed pipes speak at the right pitch at both rates.

**Changed on the way:** the oboe's treble first jumped to an overtone. Its resonator now narrows more slowly towards the treble, with a slimmer throat and wider bell; the values are from the middle of a wide stable region, not from a measured oboe.

**Left:** tongue and resonator dimensions are estimates ([[o-007-compare-with-real-pipes|O-007]]).
