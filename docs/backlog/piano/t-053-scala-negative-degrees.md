---
title: "T-053 — Accept negative Scala mapping degrees"
---
# T-053 — Accept negative Scala mapping degrees

**Status:** done · **Area:** rust

[GitHub issue #24](https://github.com/MathStruct/Instruments/issues/24) follows up on [[t-049-mts-esp-and-scala|T-049]].

## Scope

Support signed mapping entries and formal octave degrees, with regression coverage for repeated mappings.

## Outcome

Scala keyboard maps accept signed 32-bit degrees in the pattern and formal octave. The degree calculation uses 64-bit arithmetic. A 12-TET regression test checks frequencies in the pattern and in repeats on both sides of the middle note.
