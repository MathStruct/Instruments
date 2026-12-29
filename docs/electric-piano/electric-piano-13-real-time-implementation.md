---
title: "Electric piano 13 — Real-time implementation: piano key states with a pickup each"
---
# Electric piano 13 — Real-time implementation: piano key states with a pickup each

> [!tip] Builds on
> all pages before, [[piano-13-real-time-implementation|Piano 13]] (the engine this reuses), [[hammond-organ-13-real-time-implementation|Hammond organ 13]] (circuit stages). Cost and quality levels: [[electric-piano-14-computational-cost|14 Computational cost]].

The electric piano is the closest instrument to the piano in the engine. It has a fixed set of keys, each with its own mechanical state, hammers, dampers, a pedal, and modal resonators. What it adds is **a nonlinear map per key** before the sum, and a **chain of circuits** after it. Most of the piano's engine can be reused as it is, which is one argument for doing the electric piano first after the piano ([[roadmap|Roadmap]]).

## Key states, not voices

As on the piano ([[piano-13-real-time-implementation|Piano 13]], *88 key states*), the engine holds **one state per key** (73 for a Rhodes Stage 73, 64 for a Wurlitzer 200A), allocated at `activate`:

```text
EpKeyState
  modes[N_k]        delta-form complex one-poles: tine/reed modes, the Rhodes tonebar pair if needed (N_k = 2–6)
  tip weights       per mode: the mode shape at the tip, x_k = Σ w_n Re z_n
  hammer            pulse playback (stage 1) or mass + contact state (stage 2)
  damper            position 0..1 (key and pedal), extra decay per mode
  pickup            map parameters (voicing x0, width, gain, floor), ADAA state (previous x)
  active            false when all modes are below the cut-off → skipped
```

A repeated note strikes a **moving** tine and continues from its state. That matters even more here than on the piano: the pickup's output depends on the bar's total amplitude, so two strikes that add up push the note further into bark.

> [!info] As built
> [[e-011-bar-pickup-engine|E-011]] built stage 1 with three simplifications: each key's output is the map's slope times the tip's speed, so no differentiator follows the sum; the modes are real pairs of place and speed, stepped exactly; and pedal and tuning are computed on the audio thread for the sounding keys, a few numbers each, without a worker.

## The per-key pickup

Per sample and active key, the engine computes $x_k$ from the modes and evaluates the static map $P_k(x_k)$ (flux $\Phi_k$ or capacitance $C_k$). The maps are **summed**, and one **differentiator** after the sum turns flux or charge into voltage or current ([[electric-piano-04-the-rhodes-pickup|page 04]]). The map cannot move after the sum, because it is nonlinear per key: summing first would make chords intermodulate in the pickup, which a real Rhodes does not do.

**Aliasing** is a smaller problem than it looks, as the spike [[e-006-spike-pickup-map|E-006]] measured. The bell is a smooth function, so the harmonics of a swing not much wider than the bell fall off fast. At 48 kHz with plain evaluation, a pure fundamental stays below −70 dB of aliases up to the top key (2.6 kHz) at a swing of one bell width. What does alias is a loud **upper mode** (the ping) in the top octave: it lies near Nyquist, and its products with the fundamental fold back. In order of preference:

1. **2× oversampling of every active key, plain evaluation, one half-band decimator after the sum.** The sum over keys is linear, so the decimator runs once, whatever is played. Below −70 dB in the worst case measured at a swing of one bell width; a strong upper mode in the top octave at two widths needs 4×, or has to be left out.
2. **Plain evaluation at 1×** at host rates of 88.2 kHz and more: with a strong upper mode in the top octave clean up to one bell width (2× there: four). At 48 kHz only as a trade-off for weak machines, without upper modes above about 12 kHz: −46 dB was measured in a bad case.
3. **First-order ADAA** helps at 1× in the hard cases for little more than the plain curve (how much was not measured on a common scale), but does not reach 2×, dulls the treble (−2 dB at 10 kHz for 48 kHz) and delays by half a sample. It is the fallback if 2× proves too dear on the Raspberry Pi. E-006 has forms for two bell families that need no small-difference fallback.

**Vectorising.** Every key uses the same map family with different parameters, so the maps vectorise across keys (SIMD lanes = keys) exactly as the resonators do in the piano's `pulp` kernel ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]).

## The circuits after the sum

One mono signal (two for the Suitcase after its vibrato) runs through:

- the **differentiator** and the **passive network** (pickup inductance or bias network, tone control, cable): linear, a few biquads or a small state-space system;
- the **preamp** and **power amplifier**: behavioural Wiener–Hammerstein stages with ADAA or 2–4× oversampling, or circuit-level stages (DK method, wave digital filters), as for the Hammond ([[hammond-organ-13-real-time-implementation|Hammond organ 13]]);
- the **tremolo** or **vibrato**: oscillator, optical lag, gain ([[electric-piano-09-tremolo-and-stereo-vibrato|page 09]]);
- the **speaker**: a short impulse response per microphone, with uniformly partitioned convolution or a low-order fit. It is short enough that the piano's zero-latency partitioned convolution ([[piano-13-real-time-implementation|Piano 13]], *Soundboard convolution*) covers it.

## Precision, determinism, golden vectors

The resonators use the piano's `f32` delta form; maps and circuits are fine in `f32`. Nothing is random except seeded per-instance deviations (age, setup), so **Julia and Rust can be compared sample by sample** through golden vectors, as for the piano and the Hammond. One caveat: the pickup map and the overdriven amplifiers magnify tiny differences, so the tolerances are set per stage, with the strictest on the linear parts.

## Changing parameters while playing

Voicing, tone, tremolo depth and amplifier settings change coefficients. They use the piano's off-thread recompute and wait-free swap ([[t-016-parameter-changes-and-coefficient-swap|T-016]]). Smoothly varying controls (tone, depth, volume) are interpolated per sample in the audio thread; per-key voicing changes are swapped.

## Threads

The whole instrument is expected to fit on one core even on the Raspberry Pi ([[electric-piano-14-computational-cost|page 14]]), so multithreading across keys ([[t-024-multithreading-across-keys|T-024]]) should not be needed. If it is, the per-key work splits across threads exactly as the piano's does, and the chain after the sum stays on one thread.

## Structure in the code

Under the shared layout of [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]] (built in [[t-071-one-plugin-for-all-instruments|T-071]]: the instrument is a crate of its own, shared parts go to `crates/dsp`), a sketch, to be fixed by the spec:

```text
crates/dsp/src/
  common/resonator.rs    delta-form one-poles, pulp kernel   (from the piano)
  common/hammer.rs       pulses and coupled contact          (from the piano)
  common/circuit/        biquads, state space, Wiener–Hammerstein, ADAA   (shared with the Hammond)
  epiano/model.rs        model file reader: bars, hammers, pickups, chain
  epiano/key.rs          EpKeyState, activity, damper
  epiano/pickup.rs       map families and their antiderivatives, SIMD across keys
  epiano/chain.rs        differentiator, networks, amplifiers, tremolo, speaker
  epiano/engine.rs       events, key loop, sum, chain
```

## Stages

1. **Stage 1, the DI instrument.** Fitted modal bars, fitted hammer pulses per velocity, a fitted map per key with ADAA, dampers and pedal, the differentiator and the passive network. Golden vectors. This is already a playable Rhodes and Wurlitzer through a DI.
2. **Stage 2, the built-in chains.** Preamps, tremolo and vibrato, power amplifiers and speakers (behavioural), the Rhodes tonebar pair where the fit shows it, release thumps and noises.
3. **Stage 3, the details.** Coupled hammers for repeated notes, circuit-level amplifiers where a comparison shows a difference, ageing and setup, voicing in the editor, variants as model files.
