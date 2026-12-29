---
title: "Electric piano model file — struck bars and held strings as physical values per key"
---
# Electric piano model file — struck bars and held strings as physical values per key

The electric pianos' instances of the general model file of [[model-pipeline|Model pipeline]] ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]), for [[spec-006-electric-pianos|Spec 006]]. Layout, row-major order, licence and sources are described there.

**Code:** writer and validator `InstrumentsTraining.EPianoModelFile` (`write_epiano`, `read_epiano`, `validate_epiano`; `training/src/epiano/EPianoModelFile.jl`), reader `instruments_electric_piano::model_file` (`BarModel`, `StringModel`). Both apply the rules below; **keep the two equal**. Made by `training/scripts/e008_export.jl`.

| `format` | `model` | Instruments | What sounds |
| --- | --- | --- | --- |
| `electric-piano` | `bar-pickup` | Tine Piano, Reed Piano | a struck bar with a pickup per key |
| `electric-clavichord` | `string-tangent` | Electric Clavichord | a string per key, struck and held by the key's tip |

**Physical values, not coefficients.** Everything that depends on the host's sample rate is computed when a model is loaded: resonator coefficients, the clavichord's modes and matrices, filters. So one file serves every rate, and a value can be changed by hand. All tensors but one are F64; the readers keep that precision and the engine rounds last.

## Manifest, both formats

| Field | Meaning and rule |
| --- | --- |
| `format`, `format_version`, `model` | compared first, so that another version is refused for that and not for its fields; version 1 |
| `name`, `model_version` | not empty |
| `units` | `"SI"` |
| `[keys]` `first_midi`, `count` | the range, within MIDI 0–127 |
| `stages` | linear stages after the sum of all keys, in order: `kind` `one-pole-lowpass` or `one-pole-highpass`, `corner_hz` 1 Hz to 100 kHz. None to 16 |
| `license`, `[[sources]]` | [[adr-0007-licences-of-data-and-fitted-parameters\|ADR-0007]]; at least one source |
| `[[values]]` | `name`, `value`, `status`, `source`: where each value comes from, in words. `status` is `sourced`, `derived`, `estimate` or `fitted`. At least one |
| `[fit]` | `commit`, `julia_manifest_sha256`, `tasks`, optional `loss` |
| `[golden]` | optional, together with `golden.safetensors` |
| `[tensors]` | generated; must equal the file's header |

Unknown fields and unknown tensors are refused, NaN and infinity too.

## `electric-piano`: bars

Further fields: `hammer = "half-sine"`, `pickup = "bell-3/2"`, `max_modes` 1–8, and `[velocity]` with `exponent` in (0, 5] and `contact_exponent` in [0, 1].

K keys, M = `max_modes`:

| Tensor | Shape | Unit | Bounds | Meaning |
| --- | --- | --- | --- | --- |
| `bar.n_modes` | K, U8 | – | 1–M | modes in use; what lies beyond them must be 0 |
| `bar.freq_hz` | K, M | Hz | ≤ 20 000 | rising, the first at least 10 Hz |
| `bar.t60_s` | K, M | s | 0.001–1000 | time for 60 dB, key held |
| `bar.amp` | K, M | tip velocity per impulse | ±10⁶ | the first above 0; signs matter |
| `hammer.contact_s` | K | s | 10⁻⁵–0.05 | contact time of the hardest strike |
| `hammer.impulse` | K | – | 10⁻⁹–10⁹ | impulse of the hardest strike |
| `damper.rate` | K | 1/s | 0–10⁴ | decay the damper adds to every mode; 0: no damper |
| `pickup.rest` | K | length | ±1000 | the curve's middle, seen from the resting tip |
| `pickup.width`, `pickup.width_far` | K | length | 10⁻⁶–1000 | the curve's width below and above its middle |
| `pickup.gain` | K | – | 0–1000 | gain of the key |

**The sound of one key**, as `BarPiano.jl` and `PublishedPianos.jl` compute it:

1. A strike of MIDI velocity $v$ (below 1 it counts as 1) has $r = (v/127)^{e}$, the impulse $r\,I$ and the contact time $r^{-c}\,T$, with $e$ = `exponent`, $c$ = `contact_exponent`. The force is half a sine over the contact time.
2. The force drives the modes, which add: $\ddot q_i + 2\sigma_i\dot q_i + (\omega_i^2 + \sigma_i^2)\,q_i = a_i F$ with $\omega_i = 2\pi f_i$, $\sigma_i = \ln(1000)/T_{60,i}$. The tip is at $x = \sum q_i$. A new strike adds to the motion.
3. The damper adds its rate to $\sigma_i$ and leaves $\omega_i^2 + \sigma_i^2$ as it was. It must not stop a mode's swing: $\omega_i^2 + \sigma_i^2 > (\sigma_i + d)^2$, or the file is refused. It acts when neither key nor pedal is down and the hammer has left.
4. The pickup sees $\Phi = (1 + u^2)^{-3/2}$, $u = (x - \text{rest})/\text{width}$, with `width_far` where $x$ is above `rest`. The output is `gain` times $\mathrm d\Phi/\mathrm dt$.

Lengths and impulse share one free scale: only the ratio of the tip's swing to the width is heard. The two published models use widths.

## `electric-clavichord`: strings

Further fields: `[[pickups]]` with a `name` each, no two alike; `yarn_points` 0–64, the dashpots that stand for the yarn; `[velocity]` with `exponent` in (0, 5], `min_m_s` ≤ `max_m_s` and `lift_m_s`, all above 0. The key's speed is $v_\min + (v_\max - v_\min)(v/127)^e$, its speed upwards `lift_m_s`.

K keys, P pickups; meanings are those of `StiffString` and `Tip` in `ClavinetString.jl`:

| Tensor | Shape | Unit | Bounds | Meaning |
| --- | --- | --- | --- | --- |
| `string.length_m` | K | m | 0.02–5 | the whole string, pin to tailpiece |
| `string.anvil_m` | K | m | 0.001–5 | where the key meets it, from the pin; within the string |
| `string.tension_n` | K | N | 0.1–5000 | |
| `string.mass_kg_m` | K | kg/m | 10⁻⁵–0.5 | |
| `string.bending_n_m2` | K | N m² | 0–1 | |
| `string.loss`, `string.loss2` | K | 1/s, m²/s | 0–1000, 0–1 | decay of a mode with wavenumber $k$: `loss` + `loss2` $k^2$ |
| `yarn.rate` | K | 1/s | 0–10⁴ | decay where the yarn lies |
| `yarn.from_m`, `yarn.to_m` | K | m | 0–5 | from the pin, in order, not beyond the anvil |
| `tip.depth_m`, `tip.press_m` | K | m | 10⁻⁶–0.05, 0–0.05 | way of the string to the anvil; how far the key presses beyond it |
| `tip.tip_n_m`, `tip.anvil_n_m` | K | N/m | 1–10⁸ | stiffness of the rubber tip and of the anvil |
| `tip.rest_m` | K | m | 0–0.05 | the resting tip's distance above the string |
| `pickup.distance_m` | K, P | m | 0–5 | from the tailpiece, within the speaking length |
| `pickup.gain` | K, P | – | ±1000 | negative if wound or poled the other way |

The speaking length's pitch without stiffness must lie within 10 Hz and 20 kHz. Modes, matrices and the held string follow from these values when a model is loaded; how is on [[e-007-spike-clavinet-string|E-007]]. Storing them instead would tie the file to one rate and one number of modes.

## Golden vectors

As the piano's ([[piano-model-file|Piano model file]]), with one channel and event kinds 1–4: note-on, note-off, pedal down, pedal up. The output is that of the whole chain, `stages` included, at 48 kHz. At one sample, strikes come after everything else; pedal events have key 0, and all but strikes velocity 0. A note ends where its key is struck again, and events beyond the output are left out, so that the output follows from the events alone. The first versions of the two published models (2026-12-24) state a tolerance of 10⁻³ of the peak, set before there was an engine. The engine in f32 stays below 10⁻⁴ ([[e-011-bar-pickup-engine|E-011]]); its tests allow 2·10⁻⁴, and models since then state that.

## Not in version 1

- **Noises** (keys, dampers, hum), tremolo, amplifier and speaker, tone networks: no engine or figures for them yet. A new version adds them.
- **A hammer that feels the bar**, and other pickup curves: `hammer` and `pickup` name the only ones there are, so that others can be added.
- **A clavichord with values.** [[e-010-clavinet-reference-model|E-010]] makes it; so far only a made-up test file exists.

## Models

`models/electric-piano/tine-piano-published/` and `…/reed-piano-published/`: from published values and estimates, MIT, not fitted to any recording ([[e-009-bar-pickup-reference-model|E-009]]). `…/tine-piano-fitted/`: fitted to recordings, CC BY 4.0 ([[e-016-fit-the-rhodes|E-016]]). All three are built into the plugin. A committed model never changes in place; a new one gets a new directory.
