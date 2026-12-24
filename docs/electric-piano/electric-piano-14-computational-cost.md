---
title: "Electric piano 14 — Computational cost: a few resonators and one map per key, and quality levels"
---
# Electric piano 14 — Computational cost: a few resonators and one map per key, and quality levels

> [!important] What this page is for
> A first **cost model** of the electric piano, before anything is built or measured: which parts cost CPU, which savings cost little quality, and a draft of **quality levels**. The numbers are flop counts of the structures on [[electric-piano-13-real-time-implementation|page 13]], scaled to time with the piano's measurements ([[piano-14-computational-cost|Piano 14]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]). They are **estimates**, except where [[e-006-spike-pickup-map|E-006]] measured (marked); whoever measures replaces the numbers here.

## The cost follows the notes, but each note is cheap

Like the piano's, the electric piano's cost grows with the number of **sounding keys**, since inactive keys are skipped. Unlike the piano's, each key is cheap: a handful of resonators instead of up to hundreds ([[electric-piano-01-the-clamped-bar|page 01]]), plus one map evaluation. The fixed part is the chain after the sum, which runs once whatever is played.

Per active key and sample (rough):

| Part | Flops |
| --- | --- |
| Bar modes: ~4 delta-form one-poles × ~10 flops | ~40 |
| Tip sum | ~8 |
| Pickup map, plain (a bell: one square root, one division) | ~10 |
| Damper, gain | negligible (block rate) |
| **Per key, 1×** | **~60** |
| **Per key, 2×** (resonators and map at 2×; the half-band decimator runs once, after the sum) | **~120** |

**Measured** ([[e-006-spike-pickup-map|E-006]], Ryzen 7 7800X3D, AVX-512, 64-sample blocks): four resonators and the map cost about **1 ns per key and sample** in single precision (0.66 and 0.31 ns). At 2× that is about 2 ns (*derived*), so all 73 keys at 48 kHz take **about 0.7 % of one desktop core**, without the decimator and everything after it.

Whole instrument, all keys at 2×:

| Scenario | Keys | Keys part | Chain | Total | GFLOP/s at 48 kHz |
| --- | --- | --- | --- | --- | --- |
| Typical: comping, no pedal | ~10 | ~1.2k | ~0.6k | ~1.8k | **~0.09** |
| Pedalled ballad | ~30 | ~3.6k | ~0.6k | ~4.2k | **~0.2** |
| Worst case: all 73 keys ringing | 73 | ~8.8k | ~0.8k | ~9.6k | **~0.46** |

The chain consists of the differentiator and passive network (~0.03k), the preamp (behavioural, 2×: ~0.15k), the power amplifier (4×: ~0.3k), tremolo (~0.02k) and the speaker impulse responses (~0.1–0.2k). The Suitcase's stereo speaker doubles the last two.

For comparison: the piano's High level averages ~1 GFLOP/s with a ~2.4 GFLOP/s peak ([[piano-14-computational-cost|Piano 14]]), and the Hammond's estimate is ~0.2–0.3 GFLOP/s, flat ([[hammond-organ-14-computational-cost|Hammond organ 14]]). **The electric piano is the cheapest of the physical instruments in typical playing**, and its worst case is a quarter of the piano's peak.

**Rough times** (to be measured): on a desktop core, under 1 % typical and a few percent in the worst case. On a **Raspberry Pi 3**, the resonators run at the measured ~2.25 ns per resonator-sample ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]), so a pedalled ballad costs under 2 % of a core in resonators. The maps vectorise across keys like the resonators; at an assumed 10–20 ns per key-sample they add a few percent (not yet measured on a Pi). The chain is serial, the kind of code the Pi runs poorly ([[hammond-organ-14-computational-cost|Hammond organ 14]]), at roughly 3–10 %. In total, **roughly 5–15 % of one Pi core in pedalled playing, up to ~30 % in the worst case**. The whole instrument at a high level fits one Pi core, if these estimates hold.

## The savings, ranked by quality lost per CPU saved

1. **Activity culling** (no loss). Skip keys whose modes are all below the cut-off, as the piano does. A decayed tine is near-linear in its pickup, so nothing nonlinear is lost.
2. **1× instead of 2×** (little loss at host rates from 88.2 kHz: with a strong upper mode in the top octave clean up to a swing of one bell width instead of four; at 48 kHz audible aliases are possible in the top two octaves, fewer if upper modes above ~12 kHz are left out; [[electric-piano-13-real-time-implementation|page 13]]).
3. **Fewer bar modes in the treble** (small loss). Treble keys need the fundamental and perhaps one upper mode; modes above ~10 kHz go, as the piano's partials do.
4. **Behavioural amplifiers** instead of circuit-level ones (probably inaudible except near clipping; [[electric-piano-08-preamp-amplifier-and-speaker|page 08]]).
5. **Shorter speaker impulse responses**, or a low-order speaker filter.
6. **Engine rate cap.** At a 96 kHz host rate, run at 48 kHz and upsample once, as for the piano.

**Not worth saving**: the pickup map (it *is* the timbre), the Rhodes tonebar pair where a fit shows it (one extra resonator), the dampers' ramps.

## Quality levels (draft)

| Setting | Ultra | High | Medium | Low |
| --- | --- | --- | --- | --- |
| Bar modes | all below 16 kHz | below 10 kHz | fundamental (pair) + 1 upper | fundamental + 1 upper, pair merged |
| Pickup anti-aliasing (host rates from 88.2 kHz: 1× at every level) | 2× for all active keys | 2× for all active keys | 2× for all active keys | 1×, no bar modes above 12 kHz |
| Hammer | coupled | coupled for repeated notes, pulses otherwise | pulses | pulses |
| Amplifiers | circuit-level where built, 4× | behavioural, 2× + ADAA | behavioural, ADAA | behavioural, ADAA |
| Speaker | full impulse responses, 2 mics | 512 taps, 2 mics | 256 taps, 1 mic | low-order filter |

**Load** in a pedalled ballad (estimates): Ultra ~0.3 GFLOP/s, High and Medium ~0.2, Low ~0.1. On the Raspberry Pi 3 target ([[standalone-and-remote-control|Standalone and remote]]), probably **High or Ultra on one core**. A run of [[e-006-spike-pickup-map|E-006]]'s benchmark on the Pi will show it.
