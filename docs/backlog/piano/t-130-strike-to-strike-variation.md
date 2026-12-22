---
title: "T-130 — No two strikes alike"
---
# T-130 — No two strikes alike

**Status:** open (proposed) · **Scope:** rust, piano · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Repetition*), [[t-063-parametric-attack|T-063]], [[t-066-performance-error-measure|T-066]].

**What:** Two equal strikes from rest give the same samples: the difference measures −221 dB (measured model) and −216 dB (physical) relative to the note, noise included, because the generators restart. Every note of a key also starts with the same phases. Trills and repeated notes can sound mechanical.

Add small random changes per strike: strike position and felt stiffness (physical), level per partial and phase (measured), the noise's seed. Sizes from data, not by taste: MAESTRO has many repeated notes of similar velocity on one instrument; Salamander has only one take per layer.

The seed belongs to the engine and is reset with the transport, so that a bounce is repeatable. Golden vectors run with the variation off.

**Done when:** Spread of repeated notes measured in recordings and matched within 20 % per octave band; the same project bounces twice to the same samples; amount 0 is bit-identical to today; blinded comparison of a trill prepared for the maintainer.
