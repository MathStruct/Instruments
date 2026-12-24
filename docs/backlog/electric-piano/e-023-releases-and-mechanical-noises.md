---
title: "E-023 — Releases and mechanical noises"
---
# E-023 — Releases and mechanical noises

**Status:** open (proposed) · **Scope:** julia, rust, epiano · **Depends on:** [[e-011-bar-pickup-engine|E-011]], [[e-012-clavinet-engine|E-012]], [[e-015-note-analysis-bars-and-pickups|E-015]], T-122 (step 2), T-123 (release velocity)

**Read for that:** [[electric-piano-07-dampers-pedal-and-noises|Electric piano 07]], [[t-057-mechanical-noises|T-057]], [[t-039-release-fit|T-039]].

**What:** Damped rates per mode from release recordings, with the Rhodes tonebar's tail if there is one; the damper's thump as the pickup hears it; key and pedal noises on the pickup path, and optionally an acoustic path at low level; the Clavinet's tip release and key click. Reuse the noise filterbank that T-122 makes shared. Measure whether undamped neighbours sound at all; if not, leave sympathetic resonance out.

**Done when:** Release envelopes match held-out recordings within a stated error; noises have level controls, and at zero the output is bit-identical to none; the verdict on sympathetic resonance is recorded with figures.
