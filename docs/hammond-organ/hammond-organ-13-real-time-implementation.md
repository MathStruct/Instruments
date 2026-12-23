---
title: "Hammond organ 13 — Real-time implementation: a wheel bank, contact events, circuit stages and a Leslie in the plugin"
---
# Hammond organ 13 — Real-time implementation: a wheel bank, contact events, circuit stages and a Leslie in the plugin

> [!tip] Builds on
> all pages before, and the piano's engine: [[piano-13-real-time-implementation|Piano 13]] (fixed states, parameter changes through a coefficient worker, the real-time rules). Cost and quality levels: [[hammond-organ-14-computational-cost|Hammond organ 14]]. Code would live in its own engine crate on the shared crates ([[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]]), framework-free ([[adr-0002-dsp-core-independent-of-the-plugin-framework|ADR-0002]]), in the one plugin and app.

> [!warning] Planning material
> Written before the engine. What was built, and how, is in [[h-002-engine-stage-1|H-002]]; where the two differ, the code holds.

## The shape of the engine: a fixed pipeline, not voices

The piano has 88 key states; the pipe organ one state per pipe ([[pipe-organ-13-real-time-implementation|Pipe organ 13]]). The Hammond has **neither voices nor per-note oscillators**: it has one generator, three keyboards of contacts, and a chain of stages, all created at `activate` and never allocated again.

```text
Generator       91 wheel phases (+ flutter, eccentricity states), leakage matrix (sparse), hum sources
Manual × 2      61 keys × 9 contacts: state (open / bouncing / closed), conductance G_c(t), scheduled events
                9 busbars: Σ G_c·ẽ_w and Σ G_c, drawbar gains (two sets, smoothed), percussion busbar + envelope
Pedal           25 keys × contacts into two mixture busbars
Vibrato         scanner phase; delay line or LC-ladder states; per manual (or shared, as on the console)
Preamp          expression filter, valve stage states, oversampling filters
Leslie          amplifier states; crossover; horn and drum: angle, speed, motor state; per output: delay lines, directivity filters
Output          virtual mics → stereo; bypass path (dry organ)
```

## The generator: exact, drift-free phases

91 oscillators running forever must not drift: a wheel's frequency is a ratio of integers ([[hammond-organ-01-the-tonewheel-generator|page 01]]), and the instrument's beats depend on those ratios. Each wheel's phase is therefore a **fixed-point accumulator** (a `u32` or `u64` advancing by a constant increment per sample; wrap-around is the period), not an `f32` that accumulates rounding error over minutes. The waveform $w(\phi)$ of each wheel ([[hammond-organ-02-the-tonewheel-and-its-pickup|page 02]]) is a small table or a short harmonic sum. Leakage ([[hammond-organ-03-leakage-crosstalk-and-noise|page 03]]) is a sparse matrix–vector product over the wheel outputs, once per sample, independent of the keys. Global speed changes (*tune*, motor start, mains drift) scale all increments together, through the coefficient worker for static tuning and directly for the start ramp.

**Tuning.** The Hammond's temperament is its gears; a player who wants equal temperament, another pitch standard, Scala or MTS-ESP ([[t-049-mts-esp-and-scala|T-049]]) changes the **wheel increments** — the wheels, not the keys, carry pitch. Retuning a key that shares wheels with others retunes them too, as it would on a real generator; per-key microtuning would need per-key wheels, which the spec may allow as a non-authentic option.

## Contacts as events

Key events arrive at sample offsets within a block ([[piano-13-real-time-implementation|Piano 13]]). A key-down schedules its nine (or the pedal's) contact closures at times drawn from the fitted distributions ([[hammond-organ-05-key-contacts-and-key-click|page 05]]); between events, a busbar's sum changes only when a contact changes. The busbar mix is then:

- per sample, $\sum_c G_c\,\tilde e_{w(c)}$ over the **closed** contacts of each busbar (a short list, updated at events), divided by the precomputed $G_\text{load} + \sum G_c$;
- at a switching instant, a **band-limited correction** for the jump (BLEP/BLAMP residuals added into a short buffer), or the busbar computed oversampled while a contact is bouncing.

The random draws (contact timing, bounce, dirty contacts) come from a seeded generator so renders and golden vectors are reproducible.

## The stages at audio rate

| Stage | Behavioural form | Circuit form | Aliasing |
| --- | --- | --- | --- |
| Vibrato ([[hammond-organ-07-vibrato-and-chorus-scanner\|07]]) | modulated fractional delay (cubic Lagrange) + position-dependent low-pass | LC ladder as WDF / state space, scanner as time-varying coupling | small: linear; the ladder's top sections may want 2× |
| Preamp and expression ([[hammond-organ-08-preamp-expression-and-overdrive\|08]]) | filter → static curve → filter, bias follower | valve stages, Newton per sample | ADAA at 1–2×, or 2–4× oversampling |
| Leslie amplifier ([[hammond-organ-10-the-leslie-cabinet-and-microphones\|10]]) | as the preamp, plus supply sag | power stage and output transformer | as the preamp |
| Rotors ([[hammond-organ-09-the-leslie-rotors\|09]]) | per output: K modulated delays + directivity filters | measured: angle-interpolated time-varying FIR + Doppler delay | none from the rotation; interpolation quality matters |

All are parametrised in physical units (seconds, hertz, volts), recomputed for the host's sample rate off the audio thread ([[problem-log|Problem log]], P-001). Oversampled sections share one up- and one down-sampler where they are adjacent (preamp → Leslie amplifier).

## Controls while playing

Drawbars, expression, the Leslie speed and the vibrato selector are moved constantly in performance, so none of them may cause a recompute that blocks or a jump that clicks:

- **drawbars**: a table lookup per step, crossfaded over a few ms (the real tap's switching noise optional);
- **expression**: a smoothed parameter that moves a precomputed family of filters (interpolated coefficients, or a structure whose coefficients are cheap to compute per block);
- **Leslie speed**: changes only the motors' targets; the rotors' dynamics (page 10) do the rest;
- **preset keys and percussion tablets**: switch at a block boundary, with a short crossfade where the real switch would click (an option).

## Testing

Unlike the self-oscillating pipe organ ([[pipe-organ-13-real-time-implementation|Pipe organ 13]], *Testing*), the Hammond is a **driven, non-chaotic** system: with the random generator seeded identically, Julia and Rust renders should agree sample by sample within the tolerance of the floating-point formats, nonlinear stages included. Golden vectors ([[testing-and-evaluation|Testing and evaluation]]) can therefore be taken per stage (wheel bank, busbar mix with click, scanner, preamp, Leslie) and for the whole chain, as for the piano.

## Threads

The whole instrument is a few thousand flops per sample ([[hammond-organ-14-computational-cost|page 14]]) and its stages are a chain: on a desktop it runs on one thread. If the Raspberry Pi needs more, the natural split is **pipeline parallelism**: the generator and manuals on one thread, the Leslie on another, with one block of latency between them in the standalone app (the plugin's thread-pool runs tasks within one block and cannot pipeline, so there the split would be the Leslie's outputs or rotors as parallel tasks).

## Structure of the engine crate (sketch)

```text
hammond/
  model.rs        generator table (wheels, gears, foldback, key → wheel maps), fitted parameters, from the model file
  coeffs.rs       per-sample-rate coefficients; built off the audio thread
  generator.rs    wheel phases, waveforms, leakage, hum
  contacts.rs     key → contact events, bounce, conductances, band-limited corrections
  manual.rs       busbars, drawbars, mixing network, preset keys
  percussion.rs   trigger logic, envelope, 1′ handling, compensation
  scanner.rs      vibrato/chorus (behavioural and circuit forms)
  valve.rs        valve stages (shared by preamp and Leslie amplifier), ADAA / oversampling
  preamp.rs       expression, preamp chain
  rotary.rs       amplifier, crossover, motors, rotors, paths, mics, bypass
  engine.rs       events at sample offsets, block processing
```

Shared crates it would use: params, tuning, the model-file reader, oversampling filters, a reverb for the room perspective (ADR-0009).

## Stages

1. **Stage 1 — "it sounds like a Hammond":** measured generator (gear table, wheel waveforms, leakage), drawbars with the mixing network, the contact click with bounce and band-limited steps, percussion, behavioural scanner, behavioural preamp and Leslie amplifier, parametric Leslie with fitted speeds and a few paths, two or three mics, bypass.
2. **Stage 2 — "it is a particular Hammond":** fitted per-instance variation and an age control; the measured-IR Leslie as an option; expression and overdrive refined against measurements.
3. **Stage 3 — circuits where they are heard:** circuit-level scanner and valve stages, each kept only if a listening comparison with stage 1's form shows a difference ([[t-070-model-variants-and-selector|T-070]]'s method).
