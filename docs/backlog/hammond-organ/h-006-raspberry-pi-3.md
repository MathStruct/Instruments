---
title: "H-006 — Measure on the Raspberry Pi 3"
---
# H-006 — Measure on the Raspberry Pi 3

**Status:** open · **Scope:** rust, performance · **Depends on:** H-002

**What:** The `render` example and a real-time run on the Pi 3. Likely savings if needed: f32 instead of f64 in the valve stages, fewer reflections, leakage of the strongest neighbours only ([[hammond-organ-14-computational-cost|Hammond organ 14]]).

**Done when:** Load, buffer size, sample rate and missed deadlines are recorded, and the quality levels follow from them.
