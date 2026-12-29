---
title: "T-130 — No two strikes alike"
---
# T-130 — No two strikes alike

**Status:** in progress: built and measured (2026-12-23), reviewed by two other model families, listening pending · **Scope:** rust, julia, piano · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Repetition*), [[t-063-parametric-attack|T-063]], [[t-066-performance-error-measure|T-066]].

**What:** Two equal strikes from rest give the same samples: the difference measures −221 dB (measured model) and −216 dB (physical) relative to the note, noise included, because the generators restart. Every note of a key also starts with the same phases. Trills and repeated notes can sound mechanical.

Add small random changes per strike: strike position and felt stiffness (physical), level per partial and phase (measured), the noise's seed. Sizes from data, not by taste: MAESTRO has many repeated notes of similar velocity on one instrument; Salamander has only one take per layer.

The seed belongs to the engine and is reset with it, so that a bounce is repeatable. Golden vectors run with the variation off.

**Done when:** Spread of repeated notes measured in recordings and matched within 20 % per octave band; the same project bounces twice to the same samples; amount 0 is bit-identical to today; blinded comparison of a trill prepared for the maintainer.

## Measured: how much real strikes differ

`training/scripts/t130_strikes.jl` takes the onset level of up to 16 partials for every isolated strike in the 50 MAESTRO pieces of T-048 (100 ms window) and compares strikes of the same piece and key at most 4 velocity steps apart. It splits the difference into a part *common* to all partials and one of each partial's *own*, and removes the error that other ringing notes add (`StrikeVariation.jl`, tested on synthetic strikes with known spreads).

> [!warning] The recordings alone mislead
> The first version gave 1.2 to 1.4 dB common and 0.8 to 1.0 dB own. The same measurement on **renders of the same MIDI without any variation** gave as much. Soft pedal, ringing notes and the attack's noise look like variation. Only the excess of the recordings over such a control counts, on the same strikes and without the soft pedal.

| Band | Pairs | Common: recordings | Common: control | Own: recordings | Own: control |
| --- | --- | --- | --- | --- | --- |
| **60 Hz–9 kHz** | 1081 | **1.03** (0.93–1.14) | 0.67 (0.55–0.76) | **0.63** (0.47–0.74) | 0.38 (0.24–0.47) |
| below 1 kHz | 90 | 0.82 (0.52–1.02) | 0.30 (0.20–0.37) | 0.0 (0.0–0.50) | 0.44 (0.14–0.58) |
| 1–2 kHz | 131 | 0.54 (0.32–0.67) | 0.54 (0.22–0.67) | 0.64 (0.47–0.80) | 0.32 (0.0–0.56) |
| 2–4 kHz | 373 | 1.08 (0.92–1.23) | 0.75 (0.56–0.90) | 0.25 (0.0–0.64) | 0.34 (0.0–0.56) |
| 4–9 kHz | 487 | 1.47 (1.27–1.60) | 0.90 (0.74–1.05) | 0.18 (0.0–0.72) | 0.0 (0.0–0.0) |

dB, with 16 and 84 % bootstrap bounds over keys; `training/results/maestro/t130_spread.csv`.

Excess of the recordings over the control, all bands: **common 0.78 dB** ($\sqrt{1.03^2 - 0.67^2}$), **own 0.50 dB** ($\sqrt{0.63^2 - 0.38^2}$, plausible from about 0.3 to 0.6). Pianos: competition Disklaviers, not the Salamander's Yamaha C5. MAESTRO's whole-number velocities are part of the common value (0.29 steps), so it is rather an upper bound.

## Checked on another dataset: MAPS

Measured on 2026-12-24 by the electric piano's session, which has MAPS: `ISOL/RE` (one key struck 15 times at one velocity, nothing else sounding), strikes more than 0.3 s after the one before whose remainder is below −20 dB, the same split into common and own.

| Band | Common: ambient mics | Common: close mics | Own: ambient | Own: close |
| --- | --- | --- | --- | --- |
| **60 Hz–9 kHz** | **0.55** (0.44–0.66) | **0.83** (0.50–0.99) | **0.72** (0.59–0.81) | **0.69** (0.55–0.86) |
| below 1 kHz | 0.70 (0.59–0.79) | 1.08 (0.72–1.37) | 0.74 (0.48–0.91) | 0.58 (0.22–0.76) |
| 1–2 kHz | 0.43 (0.26–0.62) | 1.33 (0.77–1.65) | 0.73 (0.47–0.95) | 0.41 (0.00–0.81) |
| 2–4 kHz | 0.70 (0.31–0.92) | 0.65 (0.43–0.79) | 0.62 (0.27–0.80) | 0.56 (0.21–0.73) |
| 4–9 kHz | 0.63 (0.51–0.67) | 0.53 (0.44–0.60) | 0.46 (0.17–0.64) | 0.52 (0.29–0.63) |

dB; 142 strikes in 25 files and 161 strikes in 30 files; script `t130_maps.jl` and table `t130_maps.csv` on the electric piano's branch, corrected there after a review by another model family. **The sizes from MAESTRO (0.78 and 0.50 dB) are of this order:** *common* lies between the two microphone sets, *own* is about 0.2 dB smaller than here. This is one more piano, not two. There is no control with identical strikes, and the effect of the shrinking interval between strikes is still inside, so these numbers are neither bounds nor a calibration. Fast repeats (0.1 to 0.3 s) vary more, which the engine does not do. The sizes in the engine were not changed after this.

## Built

`crates/piano/src/dsp/variation.rs`, for both engines:

| | Measured model | Physical model | Size at 100 % | Origin |
| --- | --- | --- | --- | --- |
| Common | hammer velocity | hammer velocity | 2.4 velocity steps | set so that renders vary by the measured 0.78 dB |
| Own | level per partial, the same for its strings | strike position | 0.23 dB; 0.03 % of the string | what the measured 0.50 dB leaves after the hammer velocity's part, which also differs between partials; the position is fitted to give 0.23 dB on the median key |

- Parameter **Strike variation** (id 34, group *Resonance & noises* on the Edit tab, 0 to 200 %, default 100 %). A saved project without it gets the default, like every parameter added later.
- The draws depend only on the number of strikes since the last reset, so a bounce repeats sample by sample. `PianoEngine` alone starts at 0; golden vectors, scores and `measure` run without it, the demo set with 100 %.
- The noise needs no new seed: its generators run on from strike to strike within a performance.
- Draws and noise restart when the host resets or activates the plugin and with *All sound off* (controller 120), not when the host's transport starts or jumps. The noise also restarts when the coefficient layout changes.
- Not varied: the partials' phases (not measured) and the felt's stiffness (its effect cannot be told from the velocity's in this data).

## Checked against the recordings

The same 50 pieces rendered with 100 % (`render varied 1`), then the same partial of the same strike compared with the control (`effect control varied`), on the strikes the recordings have too:

| Band | Strikes | Common dB | Own dB |
| --- | --- | --- | --- |
| **60 Hz–9 kHz** | 810 | **0.74** (wanted 0.78) | **0.49** (wanted 0.50) |
| below 1 kHz | 85 | 0.36 | 0.48 |
| 1–2 kHz | 122 | 1.08 | 0.0 |
| 2–4 kHz | 276 | 1.01 | 0.32 |
| 4–9 kHz | 319 | 0.74 | 0.32 |

- **All bands together: met.** The two sizes were set on these pieces, so this checks the calculation, not the prediction for another piano; for that see MAPS above.
- **Per octave band: not met, and not decidable with this data.** Below 1 kHz the engine varies less than the recordings suggest, from 1 to 2 kHz more. There are only 90 to 490 pairs per band, and the bounds above are as wide as the values. No size was tuned per band.
- The result depends on the set: over all strikes of the renders, with more treble, the common part is 1.08 dB.

> [!note] Two sizes before this were wrong
> 1.0 and 1.5 velocity steps came from counting each render's own peak normalisation, one constant gain per piece (0.5 dB), as strike variation. `effect` takes it out.

Whole-piece renders at amount 0 are identical in every byte to those of the version before, for both engines (sha256). A bounce repeats sample by sample (`strike_variation_spec.rs`).

## Left

- Refresh of the demo renders on the `listening` branch with a line in `demos/CHANGES.md`: they now play with 100 %.
- **Listening (maintainer):** `julia --project=training training/scripts/t130_strikes.jl listen data/t130/listening`, then `python3 scripts/listening-test.py data/t130/listening`: 8 ABX items (0 against 100 %) and 8 rating items (0, 100, 200 %), trills and repeated notes in four registers.

## Review 1 of 2 (2026-12-24, by another model family, static)

| Finding | Checked | Result |
| --- | --- | --- |
| One velocity slope for all partials can turn a difference between slopes into *own* | `t130_strikes.jl check`: each partial's own slope taken out | no effect: target 0.79 / 0.48 dB (common / own) instead of 0.79 / 0.50 |
| Target and engine were compared with two estimators | one estimator and one set of pairs for both, table below | right; the engine's *common* is 0.65 dB, a little low, the bounds overlap. Sizes kept |
| Shared ringing counts as *common* | partials with nothing ringing under them (below −17 dB) | right: the target there is 0.57 / 0.63 dB, and the engine gives 0.58 / 0.57 |
| A strike repeated after a quality change draws again | code | true and kept: the old strike fades out within 20 ms, and a bounce has no such fade |
| Clipping at velocities 1 and 127 makes the strongest strike softer on average | code, new test | fixed: the jitter shrinks evenly towards both ends, 127 stays 127 |
| The physical model's position spread was not measured on the performances | the same pieces rendered with the physical model, table below | closed: 0.68 / 0.56 dB against a target of 0.77 / 0.45 dB; the target's own part is poorly known there. Sizes kept |

| Pairs | Number | Target common | Target own | Engine common | Engine own |
| --- | --- | --- | --- | --- | --- |
| within 4 velocity steps | 1081 | 0.79 (0.69–0.93) | 0.50 (0.19–0.59) | 0.65 (0.56–0.68) | 0.58 (0.53–0.65) |
| each partial's own slope | 1081 | 0.79 (0.71–0.92) | 0.48 (0.20–0.56) | 0.65 (0.56–0.68) | 0.58 (0.53–0.65) |
| equal velocity | 119 | 0.81 (0.66–0.97) | 0.63 (0.41–0.84) | 0.39 (0.33–0.43) | 0.55 (0.39–0.64) |
| nothing ringing under them | 529 | 0.57 (0.43–0.69) | 0.63 (0.43–0.70) | 0.58 (0.50–0.64) | 0.57 (0.48–0.66) |

The slopes are taken out of the engine's strikes too (they were not at first; the numbers did not move by more than 0.01 dB). The physical model:

| Pairs | Number | Target common | Target own | Engine common | Engine own |
| --- | --- | --- | --- | --- | --- |
| within 4 velocity steps | 968 | 0.77 (0.64–0.91) | 0.45 (−0.11–0.63) | 0.68 (0.63–0.74) | 0.56 (0.51–0.61) |
| each partial's own slope | 968 | 0.76 (0.61–0.90) | 0.44 (−0.18–0.59) | 0.68 (0.63–0.74) | 0.56 (0.51–0.61) |
| equal velocity | 109 | 0.88 (0.72–1.05) | 0.47 (−0.11–0.67) | 0.53 (0.44–0.64) | 0.56 (0.37–0.66) |
| nothing ringing under them | 468 | 0.37 (−0.38–0.66) | 0.69 (0.49–0.80) | 0.56 (0.48–0.61) | 0.45 (0.35–0.51) |

A negative number means that the control's variance is the larger one. Both tables: dB, 16–84 % from drawing keys of a piece; target is the recordings' variance minus the control's. With equal velocities only 119 pairs are left, too few to decide anything. So the sizes are right to about 0.2 dB, not better.

## Review 2 (2026-12-29, two other model families, static)

Nothing severe. Codex and Gemini read the whole piano package compared with `main` ([[t-133-assemble-the-instruments|T-133]], *Review*).

| Finding | Result |
| --- | --- |
| A model near the format's limit (770 dB) plus variation, voicing or a second strike overflows | fixed: a strike's amplitude ends at 300 dB, test |
| The parameter is applied at the next strike but is declared *smoothed* | fixed: *at strike* |
| This page said that draws and noise restart with the transport | page corrected |
| The physical model shifts the strike position to first order | true and kept: at 200 % and partial 60 up to 0.33 dB too loud, at 100 % about 0.1 dB; less than the sizes are known to |
| No test varies strikes across a layout change or with several threads | open |
