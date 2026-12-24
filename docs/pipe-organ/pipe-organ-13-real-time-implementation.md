---
title: "Pipe organ 13 — Real-time implementation: from self-oscillating pipes to a CLAP plugin"
---
# Pipe organ 13 — Real-time implementation: from self-oscillating pipes to a CLAP plugin

> [!tip] Builds on
> all pages before, and the piano's engine: [[piano-13-real-time-implementation|Piano 13]] (fixed per-key states, parameter changes through a coefficient worker, threads, the real-time rules). Cost and quality levels: [[pipe-organ-14-computational-cost|Pipe organ 14]]. Code would live in `crates/dsp` ([[adr-0002-dsp-core-independent-of-the-plugin-framework|ADR-0002]]), the plugin on clack ([[adr-0001-clap-first-with-clack|ADR-0001]]).

> [!warning] Planning material
> Written before the engine; it lays out the choices. The first version uses waveguide pipes throughout, with no measured pipes: [[o-004-organ-engine|O-004]].

## Methods for one pipe

| Method | How | Strengths | Weaknesses |
| --- | --- | --- | --- |
| **Waveguide + exciter** ([[pipe-organ-02-the-pipe-as-a-waveguide\|02]], [[pipe-organ-04-the-flue-jet-and-labium\|04]], [[pipe-organ-06-the-reed-pipe\|06]]) | bore as a delay loop with one loop filter; jet delay and nonlinearity, or the reed junction, at the source end | cost **independent of the number of harmonics**; pipes are nearly harmonic, so the waveguide's weakness on the piano (dispersion filters for inharmonicity, [[piano-13-real-time-implementation\|Piano 13]]) hardly arises; the jet's delay is a delay line anyway | the loop filter's fit to measured $Q_n$ is indirect; tuning depends on the exciter (below) |
| **Modal bore + exciter** | the bore as a bank of resonators (its impedance at the mouth as a sum of modes), driven by the same exciter | fitted $f_n$, $Q_n$ plug in directly; same resonator kernel as the piano | cost ∝ number of resonances: a 16′ pipe has hundreds below 10 kHz; the exciter couples to all of them every sample |
| **Finite differences** of the air flow | discretise the flow around the mouth (2-D/3-D, lattice Boltzmann) | the jet and vortices from first principles | far too expensive for real time; a research tool for checking the lumped jet model |
| **Measured: harmonic bank or wavetable** ([[pipe-organ-12-fitting-to-recordings\|12]], *A measured organ first?*) | the fitted steady spectrum played as a periodic waveform, with parametric attack and noise | cheapest; exact steady spectrum; no fit of a self-oscillator | no physics: no wind sag, no coupling, pallet speed only through a parametric attack |

**The likely choice** (for the spec to confirm): **waveguide + exciter** for the physical pipes, and the **measured** pipe as both the first stage and the cheap fallback in the quality levels ([[pipe-organ-14-computational-cost|page 14]]). The modal bore stays the reference for checking the waveguide's loop filter against fitted $Q_n$.

## Fixed pipe states, not voices

As the piano has 88 key states rather than a voice pool ([[piano-13-real-time-implementation|Piano 13]]), the organ has **one fixed state per pipe** (rank × key), created at `activate` and never allocated again. A pipe is physical: replaying a note while it rings re-drives the same air column; a pipe whose stop is drawn while its key is held starts within that held note ([[pipe-organ-10-action-swell-and-noises|page 10]]).

```text
PipeState
  bore            two delay lines (or one loop), loop-filter state, fractional-delay state
  exciter         flue: jet delay line, noise generator; reed: tongue (x, ẋ)
  foot            foot pressure (from the channel through the toe hole)
  radiation       one or two output filters (mouth, top)
  active          false when the pallet or slider is closed and the energy is below the cut-off → skipped
Division
  wind network    reservoir, trunk, chest, a channel per key, tremulant (a few states each)
  swell           shutter position, filter state (enclosed divisions)
```

Memory is small: the delay lines of all pipes together are a few hundred thousand samples for a large organ (an 8′ C loop is ~730 samples at 48 kHz, most pipes are far shorter), i.e. a few megabytes.

**Activity.** Only pipes whose stop is drawn and whose key is down — plus those still ringing after release — are computed. A full-organ chord activates hundreds of pipes; a soft flute melody a dozen. Cost follows registration, not polyphony ([[pipe-organ-14-computational-cost|page 14]]).

## Tuning a self-oscillator

A waveguide string's pitch is its loop length. A pipe's pitch is **where the whole loop's phase closes** — bore, end corrections, jet delay, the exciter's phase — and it moves with wind pressure ([[pipe-organ-04-the-flue-jet-and-labium|page 04]]). To hit a target frequency, each pipe gets a **tuning correction** computed off the audio thread: run (or solve by harmonic balance, [[pipe-organ-12-fitting-to-recordings|page 12]]) the pipe at its nominal pressure, measure its frequency, adjust the loop length, repeat a few times. That is a *recompute* in the sense of [[piano-13-real-time-implementation|Piano 13]] (*Changing parameters while playing*): the coefficient worker builds the new set, the audio thread swaps it in between blocks. Temperament, pitch standard, temperature and MTS-ESP all go this way; a sounding pipe's delay length then glides to the new value rather than jumping.

## The nonlinearity at audio rate

The exciters generate harmonics above Nyquist, which **alias** back as inharmonic tones:

- The **flue** jet's $\tanh$ is smooth; its harmonics fall off quickly, and most of the aliasing is filtered by the bore's own losses. Antiderivative anti-aliasing (ADAA) for static nonlinearities, or 2× oversampling for the highest pipes, are the candidates to measure.
- The **reed**'s beating closure is a hard nonlinearity with a dynamic state: **oversample reed pipes** (2–4×), at least in the treble.
- Both must be **parametrised in physical units** (seconds, metres, pascals) so that a different host sample rate gives the same instrument: delays and filters are recomputed per rate, the exciter's constants are not ([[problem-log|Problem log]], P-001).

## Testing a chaotic-looking system

The piano's golden vectors compare Julia's and Rust's output sample by sample ([[testing-and-evaluation|Testing and evaluation]]). A self-oscillating pipe is deterministic, but tiny rounding differences (`f32` against `f64`, a different summation order) shift its phase and grow over thousands of periods. Golden vectors for the organ therefore compare **short** segments sample by sample (the attack's first milliseconds, with the noise generator seeded identically), and longer ones by **frequency and harmonic amplitudes** within tolerances, not by samples.

## Threads and coupling

Pipes are independent within a block except for the **wind** (all pipes of a division) and the **near-field coupling** (neighbours, [[pipe-organ-09-coupled-pipes|page 09]]):

- The slow wind (sag, tremulant) can be updated per block and read by all pipes: no sample-level dependency.
- The channel's audio-rate coupling ties the pipes of **one key**: those stay on one thread.
- Acoustic coupling between neighbours has a physical delay (sound needs ~1.5 ms for 0.5 m) of the order of a block; feeding it with one block's delay is close to physical and lets pipes run in parallel within the block.

So the organ parallelises **by key** (or by division) as the piano does by key ([[t-024-multithreading-across-keys|T-024]]): CLAP's thread-pool extension in the plugin, own real-time threads in the standalone app.

## Structure in its own crate (sketch, as `crates/piano`)

```text
organ/
  model.rs        ranks, pipes, layout, wind networks, from the organ model file
  coeffs.rs       per-sample-rate coefficients incl. tuning corrections; built off the audio thread
  pipe.rs         PipeState, activity
  bore.rs         delay loop, fractional delay, loop filter, radiation filters
  flue.rs         jet delay, tanh drive, vortex loss, noise
  reed.rs         tongue, flow junction, oversampling
  measured.rs     harmonic bank / wavetable pipe with parametric attack (stage 1, fallback)
  wind.rs         reservoir, trunk, chest, channels, pallets, tremulant
  coupling.rs     sparse neighbour coupling
  swell.rs        swell boxes
  output.rs       pipe positions → virtual mics; early reflections
  engine.rs       key, stop and coupler events at sample offsets, block processing
```

The real-time rules of [[plugin-formats|Plugin formats]] apply unchanged.

## Stages

1. **Stage 1 — "it sounds like an organ":** measured pipes (fitted steady spectrum, parametric attack and noise), a disposition with stops and couplers, pallet ramps from velocity, swell boxes, pipe positions and virtual microphones. Comparable with sample-based organs, from a small model file.
2. **Stage 2 — "it breathes":** physical flue pipes (waveguide + jet) fitted to stage 1's data; the wind network per division with sag and tremulant; the attack from the pallet's real pressure rise.
3. **Stage 3 — reeds and interaction:** physical reed pipes; channel and near-field coupling (locking, celestes); action and stop noises; the room option chosen by the spec ([[pipe-organ-11-placement-radiation-and-room|page 11]]).
