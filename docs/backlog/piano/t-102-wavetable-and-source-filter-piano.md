---
title: "T-102 — Plan: ultra-performant wavetable, spectral-morphing, and source–filter piano kinds"
---
# T-102 — Plan: ultra-performant wavetable, spectral-morphing, and source–filter piano kinds

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, piano · **Depends on:** [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted), [[t-093-physical-reference-tier-and-live-budget|T-093]] (done); can use [[t-096-piano-from-published-physical-measurements|T-096]] as MIT teacher

**Read for that:** [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-070-model-variants-and-selector|T-070]], [[piano-14-computational-cost|Piano 14]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]].

**Why:** the maintainer wants the toolbox to reach all the way down to **really performant variants, even if they are less flexible** (2026-12-16) — e.g. massive polyphony on weak hardware (Raspberry Pi 3, battery/mobile/WASM, or stacked DAW tracks) and fast reference baselines in the modelling toolbox. Two classical ultra-cheap signal-domain synthesisers sit at this end of the speed–flexibility frontier: **wavetable / spectral-morphing synthesis** and **source–filter (LPC / resonant-body) synthesis**.

## What

A **plan and Julia feasibility spike** for two ultra-low-CPU model kinds trained purely from `Reference`-tier physical renders (Salamander CC BY 4.0 or [[t-096-piano-from-published-physical-measurements|T-096]] MIT — zero raw recordings redistributed):

1. **Kind A — Wavetable / spectral-morphing piano (`model = "wavetable"`):**
   - Extract a compact bank of band-limited single-cycle (or short pitch-synchronous) wavetables over `(key zone, velocity, decay time)` from physical teacher renders, capturing the evolving harmonic brightness and beating without storing full audio samples.
   - Runtime per voice: 1–2 wavetable oscillators (linear/cubic interpolation across time-morph frames + optional detuned second oscillator for unison shimmer) + lightweight ADSR/two-stage decay & damper envelope + compact attack knock burst. O(1) cost per voice regardless of partial count!
   - Honest trade-off: cannot match arbitrary per-partial inharmonicity $B$ with a strictly periodic single-cycle table (explore slight dispersion allpass or dual-table split for low vs high partials), and limited per-string physical editing — explicitly documented as a speed-first trade-off.
2. **Kind B — Source–filter / LPC resonant-body piano (`model = "source-filter"`):**
   - Cheap excitation source (band-limited impulse/saw-like pulse train or low-order waveguide/FM/inharmonic carrier + hammer-knock noise) driving a compact time-varying all-pole LPC / biquad-cascade spectral-envelope filter (representing strike brightness + soundboard formants).
   - Runtime per voice: a handful of biquads + 1 oscillator per key, negligible memory (< 500 KB model file).
3. **Honest toolbox scorecard:** measure T-022 / T-066 audio error, model-file size, and desktop + Pi 3 CPU at dense polyphony against `measured-modal` and `physical-uncoupled`.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Handling piano inharmonicity in wavetables | (a) **Test plain single-cycle morphing (pure O(1) baseline) vs single-cycle + cheap 2–4th-order dispersion allpass in the spike**; (b) Ignore inharmonicity completely | **(a)**: quantifies the exact realism vs CPU gain of adding a tiny dispersion filter |
| **D2** | One task or two Rust kinds | (a) **Evaluate both `wavetable` and `source-filter` in one Julia spike; promote whichever hits a distinct Pareto point on CPU/RAM/sound (or keep both in the toolbox)**; (b) Pick only wavetable | **(a)**: both are tiny to prototype in Julia and anchor the bottom of the CPU/complexity curve |
| **D3** | Pedal & restrike handling | (a) **Continuous damper envelope modulation + voice-stealing / re-trigger crossfade; no sympathetic bridge by default (optional shared reverb/room)**; (b) Full sympathetic coupling | **(a)**: keeps per-voice cost truly minimal |
| **D4** | Teacher source & licence | (a) **Trained on T-093 `Reference` renders (CC BY 4.0 for Salamander teacher; MIT for T-096 teacher); always scored on held-out Salamander recordings (ADR-0010 §5)** | **(a)** |
| **D5** | Editor parameters | (a) **Honour Gain, Tuning/A4/Scala/MTS, Sustain, Release, Brightness, Pedals, Room; disable physical-only Note/String fields with hover explanation (ADR-0010 §3)** | **(a)** |

## Done when

- Written designs and CPU/RAM estimates for both `wavetable` and `source-filter` kinds.
- Julia prototypes trained on `Reference`-tier renders, with T-022 / T-066 scores, model sizes, listening clips, and a clear recommendation on Rust promotion.
