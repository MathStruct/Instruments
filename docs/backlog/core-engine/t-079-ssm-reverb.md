---
title: "T-079 — Plan: a state-space-model reverb as an opt-in alternative"
---
# T-079 — Plan: a state-space-model reverb as an opt-in alternative

**Status:** open (planning) · **Scope:** julia, rust, dsp · **Depends on:** [[t-076-room-response|T-076]], [[t-078-room-in-the-products|T-078]]

**Read for that:** [[t-076-room-response|T-076]] (*Design*, *Result*), [[t-078-room-in-the-products|T-078]].

**What:** A plan, not an implementation yet (maintainer, 2026-12-12): a reverb whose late part is a learned linear state-space model (diagonal or structured SSM, e.g. S4/S5-style, or a feedback-delay network as its special case) instead of convolution with a stored noise tail. Its appeal: cost independent of the decay time, no convolution latency, smooth parameter changes, and the same differentiable fitting in Julia. Offered as an **opt-in** room quality next to the convolution room, never the default until listening says so.

The plan should settle: the state dimension and structure (complex diagonal modes per band vs an FDN with absorption filters); how it is fitted (to T-076's convolution responses and band decays, with the same scores and placements); stability by construction (pole radius < 1 at every rate); stereo decorrelation; cost per sample against T-017's convolver on the reference machine and the Pi 3; and how it plugs into T-078's quality levels.

**Done when:** a written design on this page with a cost estimate and a small Julia feasibility fit against one T-076 response (band T60 and Schroeder-curve errors within T-076's limits), so the maintainer can decide whether to build it.
