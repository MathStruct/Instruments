---
title: "T-127 — Dampers that move: release speed, position and felt"
---
# T-127 — Dampers that move: release speed, position and felt

**Status:** open (proposed) · **Scope:** julia, rust, piano · **Depends on:** T-123 (release velocity)

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Dampers*), [[piano-09-dampers-pedals-sympathetic|Piano 09]], [[t-010-pedals|T-010]], [[t-039-release-fit|T-039]].

**What:** A damper is a switch today: at note-off every partial's decay changes at once to its damped value, and in the half-pedal zone it blends linearly between the two. The same travel applies to every key and partial, and the note-off velocity is ignored. In a real piano the felt comes down over some milliseconds, damps partials with a node at the damper less, and rattles on loud bass strings; the page on dampers already states that a half pedal damps high partials more than low ones.

1. Damper motion: a landing time from the release velocity (fixed default without one).
2. Damping per partial from the damper's position and width, also for partial travel.
3. Small fixed differences of the pedal's bite point between keys.

Measure first on the Salamander release samples and MAESTRO's `after_release` and `half_pedal` contexts (`after_release` is one of the two largest excess errors, +2.0 dB for the measured model): which of the three explains anything?

**Done when:** The measurement decides which parts are built and is written here; `after_release` improves on MAESTRO without a worse isolated release; a slow and a fast release differ; default behaviour without release velocity stays within the golden tolerance or gets a new model version.
