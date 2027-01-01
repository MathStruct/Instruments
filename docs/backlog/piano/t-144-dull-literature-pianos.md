---
title: "T-144 — The literature pianos sound dull: string-to-bridge coupling flat over the partials"
---
# T-144 — The literature pianos sound dull: string-to-bridge coupling flat over the partials

**Status:** open (proposed) · **Scope:** julia, piano · **Depends on:** [[t-116-literature-pianos-acoustics-and-coupling-fixes|T-116]] (done)

**Read for that:** [[t096-literature-pianos|T-096 evaluation]], [[t061-validation|T-061 validation]], [[t-126-bridge-and-radiation-per-key|T-126]], `training/src/piano/LiteraturePiano.jl` (`bridge_gamma`, `make_key`, `intrinsic_rate`).

**Why (maintainer, listening 2026-12-23):** the newer pianos all sound somewhat dull (*dumpf*); the fitted `salamander-c5` sounds most like a piano; something is wrong in those built from physical data.

## Measured (2026-12-23)

`instruments-demos eval-notes`, Ultra, 48 kHz, keys 28, 36, 48, 60, 72, 84, 96, velocity 80. Each band's share of the note's energy, in dB relative to `salamander-c5`, mean over the keys. The reference is the fitted model, not the recordings.

| Model | 0–0.1 s: 1–2 kHz | 2–4 kHz | 4–8 kHz | 0.1–1 s: 1–2 kHz | 2–4 kHz | 4–8 kHz |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `salamander-c5-physical` | 0.0 | −1.3 | +3.4 | +1.0 | −2.1 | +2.7 |
| `salamander-c5-literature` | −4.5 | −8.6 | −4.6 | −6.6 | −9.5 | −3.7 |
| `german-classical-piano-1` | −5.1 | −6.4 | −5.0 | −7.8 | −14.8 | −20.2 |
| `japanese-jazz-piano-1` | −5.1 | −3.7 | −1.2 | −8.6 | −12.2 | −16.0 |
| `parlour-grand-piano-1` | −10.4 | −9.1 | −3.3 | −14.4 | −18.4 | −21.8 |
| `studio-upright-piano-1` | −10.0 | −11.8 | −6.6 | −14.9 | −21.3 | −24.3 |

**Which parameters.** Groups of `salamander-c5-literature` replaced by those of `salamander-c5-physical` (scratch copies):

| Replaced | 0–0.1 s: 2–4 kHz | 0.1–1 s: 2–4 kHz |
| --- | ---: | ---: |
| nothing | −8.6 | −9.5 |
| hammer (mass, felt, width) | −10.9 | −12.1 |
| string loss (`sigma_int`, `sigma_damped`) | −8.4 | −7.1 |
| soundboard | −5.2 | −8.9 |
| `bridge_gamma` and `modal_mass_kg` | −2.2 | −5.9 |
| these two and the string loss | −2.0 | −3.7 |
| these two and the soundboard | −1.4 | −5.0 |

- **Main cause in the hybrid: coupling and modal mass.** The median fitted `bridge_gamma` rises with frequency (5.5 at 250–500 Hz, 21 at 4–8 kHz). The literature formula $\sqrt{2T/L}$ is the same for all partials of a string (medians 20–32), so relative to the fit it favours the low partials.
- **Second, in the sustain: string loss.** Median `sigma_int` at 2–4 kHz is 4.1 /s in the hybrid and 3.2–6.1 /s in the four designs, against 0.74 /s fitted.
- **Not the hammer:** the fitted one makes the hybrid duller.

**Not established:** the swaps were done on the hybrid only. The four designs share both formulas but have their own boards, and lose more in the sustain. `salamander-c5-physical` has nearly the right balance in these bands, so if it sounds wrong too, the reason is another one ([[t-126-bridge-and-radiation-per-key|T-126]] is the candidate).

## What

1. Repeat the comparison against the recordings, and the swaps on the four designs.
2. Derive the coupling's dependence on the partial (bridge impedance, string stiffness and termination) from the literature, and check the loss law against measured decay times. Do not copy the fitted values: they are the independent check.
3. Regenerate the five models, with T-116's dead-spot and passivity tests.

**Done when:** the 1–8 kHz balance is within a bound agreed before the fit, on keys not used to choose anything; T-116's tests hold; the maintainer's blind comparison no longer calls them dull.
