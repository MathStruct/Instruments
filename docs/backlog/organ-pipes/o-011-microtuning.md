---
title: "O-011 — Scala and MTS-ESP tuning for the organ"
---
# O-011 — Scala and MTS-ESP tuning for the organ

**Status:** open · **Scope:** rust · **Depends on:** O-006

**What:** the organ has A4 and five temperaments. The piano also reads Scala files and follows an MTS-ESP master ([[t-049-mts-esp-and-scala|T-049]]). Use `crates/tuning` for the organ too. Pipes are retuned by scaling their coefficients; measure how far that stays in tune beyond the 415–466 Hz tested so far.

**Done when:** a Scala scale and an MTS-ESP master retune sounding pipes, with a test of the pitch.
