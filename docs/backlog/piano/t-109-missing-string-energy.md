---
title: "T-109 — String energy the measured model lacks: above partial 60 in the low bass, and the top keys' attack"
---
# T-109 — String energy the measured model lacks: above partial 60 in the low bass, and the top keys' attack

**Status:** done (2026-12-23; A0–C2 fixed 2026-12-17, top keys' first 100 ms fixed 2026-12-18 as default `2026-12-18`, soft-pedal strike level & independent review closed 2026-12-23; listening pending) · **Area:** julia, rust, piano · **Depends on:** [[t-108-bass-strings-noise|T-108]]

**What:** T-063's noise covered two gaps in the strings themselves, which T-108 uncovered:

1. **A0–D#1 above about 2–3 kHz.** The fits (T-037, T-038) stop at 60 partials: 2.2 kHz on A0, 2.8 kHz on D#1. Without noise these keys lack 8–21 dB above 2 kHz against the recordings; with T-108's noise A0 is 10 dB low at 2–3 kHz and 7 dB at 3–5 kHz.
2. **D#7–C8, first 100 ms.** The whole note is about 4 dB softer than the recordings (2 dB with T-063's noise); T-063's 0–0.3 s error is 6.43 dB. The missing energy lies at the partials, so it is the modes' attack, not the knock.

**To decide first:** how many partials the low bass needs, against their cost per voice (`max_partials = 60` is in the model file and sets the engine's work; T-029's quality levels); whether the phantom partials carry part of it.

**Done when:** A0–D#1 match the recordings within about 4 dB per band up to 5 kHz, as the keys from F#1 up do, D#7–C8's first 100 ms within 2 dB, the cost is measured on the Raspberry Pi 3, and all gates are green.

## Measurement (2026-12-17)

`training/scripts/t109_partials.jl` follows each key's partials through the spectra of all its layers (a smooth path, so no single B is assumed), fits their amplitudes with T-038's decay laws held, and compares tables with different caps against the recordings. Cost: `crates/piano/examples/bass_cost.rs`. No shipped model changed.

**1. The existing partials are at the wrong frequencies.** A0–F#1 and C2 do not follow one B per key. Shipped partial less the line, in Hz:

| key | n 30 | n 40 | n 50 | n 60 |
| --- | --- | --- | --- | --- |
| A0 | −1 | +4 | +19 | +42 |
| C1 | 0 | +10 | +29 | +63 |
| D#1 | −3 | +1 | +19 | +48 |
| F#1 | +9 | +23 | +47 | +82 |
| A1 | 0 | 0 | +1 | +7 |
| C2 | −10 | −13 | −26 | −37 |

T-038's own fits miss the lines at A0–D#1 too (8–10 Hz at n 40, 39–51 Hz at n 55), so their amplitudes were measured beside the partials and came out too low. F#1's fits are within 6 Hz; there mainly the curve is off. Control: from n 40 to 90 the followed lines stand 18–21 dB over the local floor, the same path moved by a quarter or half spacing 3–12 dB.

**2. Model less recording**, 0–0.3 s / 0.3–1.5 s, dB, median over the layers:

| key, band | shipped | 60 partials, refitted | 75 | 90 | to 5 kHz |
| --- | --- | --- | --- | --- | --- |
| A0, 2–3 kHz | −14 / −12 | −8 / −7 | −4 / −3 | −4 / −3 | −4 / −3 |
| A0, 3–5 kHz | −16 / −31 | −16 / −31 | −16 / −28 | −1 / −1 | −1 / −1 |
| C1, 3–5 kHz | −9 / −27 | −9 / −27 | −2 / −2 | −2 / −2 | −2 / −2 |
| D#1, 2–3 kHz | −7 / −7 | −3 / −2 | −3 / −2 | −3 / −2 | −3 / −2 |
| D#1, 3–5 kHz | −10 / −26 | −10 / −26 | −5 / −5 | −4 / −4 | −4 / −4 |

5 kHz is partial 101 at A0, 96 at C1, 90 at D#1, 82 at F#1, 74 at A1, 66 at C2. More gains nothing below 5 kHz. Above it, few lines stand clear of the floor at A0–D#1. D#1 at 1–2 kHz gets worse (−1 → −4 dB): this per-partial fit is for the decision, not for shipping. Single layers are up to 11 dB off (D#1 v4, 3–5 kHz, 0.3–1.5 s).

**3. Phantom partials are not the main cause.** At 3–5 kHz, A0–D#1, 60–75 % of the energy lies at the partials and 8–20 % at the phantoms' places only, where an even spread would put 19–21 %. At 2–3 kHz they may add something on C1 (37 % against 23 %).

**4. Cost on the Pi 3**, one thread, 128 frames (2.667 ms), 48 kHz, mean ms per block, shipped → to 5 kHz, two runs:

| level | all 16 keys A0–C2 | dense passage + 5 low keys |
| --- | --- | --- |
| Low | 1.12 → 1.13 | 1.25 → 1.26 |
| Medium | 1.45 → 1.49 | 1.77 → 1.79 |
| High | 2.44–2.51 → 2.43–2.45 | 2.96–3.02 → 2.95–2.96 |
| Ultra | 4.08 → 4.70 | 4.71–4.74 → 4.90–4.97 |

The levels' own frequency limits (Low 4 kHz, Medium 6 kHz) and culling keep it small. p99.9 at Medium: 3.26 → 3.49 ms on the 16 keys; it is over the deadline with the shipped model already. Stock kernel, core 3 not isolated, 1.2 GHz, no throttling. Raw: `spikes/modal-bench/results/2026-12-17-pi3-t109-*`. An earlier run is left out: another benchmark was still running on the same core.

**Review** (Codex, read-only, before the final numbers): 7 findings, all accepted and fixed: new amplitudes were played at the old frequencies; the 60-partial case differed from the refit by more than the cap; gaps in the reference layer decided for the others; the search ended below 8 kHz; the phase was not the least-squares one; strikes were not timed; the time origin was one sample early. The fixes moved the table by a few dB, not the conclusion.

## Proposal (accepted 2026-12-17 as a new model version)

| | Question | Proposal |
| --- | --- | --- |
| **D1** | Frequencies | A curve with more than B for the wound strings (an n⁴ term or a measured deviation per partial number), fitted to the followed lines and interpolated over the keys. The file already stores a frequency per partial, so the format stays |
| **D2** | How many partials | Up to 5 kHz per key instead of 60 (`max_partials` = 101) |
| **D3** | Fit | T-038's joint fit again for A0–C2 with those frequencies; then T-012's residual and T-108's noise, which contain what the misplaced partials left over |

D#7–C8's first 100 ms (gap 2 above): see *Measurement, the top keys*.

## The fix (2026-12-17)

`models/piano/salamander-c5/2026-12-17`, built by `training/scripts/t109_low_bass.jl` (`freq`, `fit`, `residual`, `noise`, `build`, `check`, `listen`).

- **D1 Frequencies.** `Curves` carries a deviation in cents per partial number and sampled key (`FreqDeviation`): the recorded line where at least two layers agree within 10 cents of a smooth curve, the curve elsewhere. 0 for partials 1–8 (the tuning stays), whole from 16, 0 again at D#2, linear between the keys.
- **D2 Partials** to 5 kHz on A0–C#2: 105 at A0, 65 at C2. The measurement's 101 came from a rougher curve.
- **D3 Amplitudes.** Not T-038's joint fit again (its checkpoints are gone). Its decay laws are held, and only partials it lacks or measured more than f0/8 beside the line are fitted: the components on the layer where the partial stands clearest, then each layer's level on the line itself, less what lies beside it. The envelopes cannot give soft layers' levels: they take the highest peak within f0/4, often noise (up to +20 dB).
- **Noise** of A0–C2 fitted again from a new residual: within 0.6 dB below 5 kHz, 1.6–3.3 dB lower at 5–13 kHz, where string lines had counted as noise. The whole level there moves by at most 0.4 dB.

**Model less recording**, 0–0.3 s, dB, median over the layers, shipped → new (all spans and layers: `t109_check.csv`):

| key | 1–2 kHz | 2–3 kHz | 3–5 kHz |
| --- | --- | --- | --- |
| A0 | −1.5 → −1.6 | −13.9 → −4.9 | −15.7 → +0.4 |
| C1 | −1.5 → −1.1 | −2.5 → −2.4 | −9.5 → −2.0 |
| D#1 | −1.3 → −1.2 | −6.8 → −2.3 | −9.7 → −2.9 |
| F#1 | −0.9 → −1.2 | −0.6 → −0.8 | −4.3 → −3.4 |
| A1 | −1.8 → −1.8 | −2.2 → −2.2 | −4.4 → −4.3 |
| C2 | −1.3 → −1.3 | +0.3 → +0.4 | −0.9 → −0.9 |

**Against "about 4 dB":** A0 stays 4.9 dB low at 2–3 kHz. C1 is 4.6 dB low at 100–300 Hz, as shipped. Single layers miss by more: D#1 −11.3 dB at 3–5 kHz, 0.3–1.5 s.

**Checked:** the string tables from D#2 up, and level and balance of the 290 partials up to 60 that were not refitted, equal the shipped ones; Rust reproduces the golden vectors at every block size. Desktop mean cost per block up to 12 % more (Medium, 16 low keys: 0.048 → 0.054 ms). The Pi 3 figures above are from the measurement's 101-partial tables; this version's are under *The default*.

**Reviews.** Codex twice (`gpt-6.3-astra`, then `gpt-6.2-sol` on the corrected code, not told of the first); Gemini and GLM had no quota left, so there was no reviewer from another provider. 13 findings, accepted by reading and from the tables. Fixed, among others: decay laws drifting in the fit, gap filling that changed levels by up to 33 dB and, later, the balance of 16 kept partials, per-key counts missing 5 kHz, lines above 5.5 kHz taken for noise, stale intermediate files. Left: D2 takes D#2's 56 partials and ends at 4.6 kHz, as in the shipped model; partials 9–15 are blended towards the old curve on purpose.

## The default (2026-12-17)

The plugin plays `2026-12-17` since the maintainer's go-ahead; `2026-12-16` is deleted (git keeps it). `t007_reference_piano.jl build` refuses to write over it, as its tables lack the low bass. The test that the shipped model is what the scripts build from the committed results is now `training/test/t109_low_bass.jl`. The structural ceiling of T-093 for the measured bank went from 8,000 to 8,750 modes (8,708 now); its wall-clock budget holds (real-time factor 0.037, limit 0.25; warm first block 0.28 ms, limit 1.33).

**Pi 3**, as under *Cost* above, `2026-12-16` → `2026-12-17`, two runs:

| level | all 16 keys A0–C2 | dense passage + 5 low keys |
| --- | --- | --- |
| Low | 1.12 → 1.15 | 1.25 → 1.26 |
| Medium | 1.44 → 1.51–1.52 | 1.77 → 1.80 |
| High | 2.39–2.47 → 2.47–2.52 | 2.97–2.98 → 2.96–3.01 |
| Ultra | 4.06–4.09 → 4.70–4.73 | 4.72–4.76 → 4.87–4.96 |

Mean ms per block of 2.667 ms. At most 5–6 % more up to High, 16 % at Ultra, which the Pi could not play before either. p99.9 at Medium on the 16 keys: 3.28 → 3.51–3.54 ms, over the deadline with both. Raw: `spikes/modal-bench/results/2026-12-17-pi3-t109-default-*`.

## Measurement, the top keys (2026-12-18)

`training/scripts/t109_treble.jl` (`measure`, `rates`) splits each 10.7 ms frame (2 ms hop, from the strike) of recording and model into each partial's band (±0.35 f1), the rest up to 20 kHz, and the sum; output `t109_treble.csv`. The model is the shipped `2026-12-17` with and without T-108's noise. No model changed.

**1. The missing level is partial 1's.** Model less recording, whole note / partial 1's band, dB, median over 4 layers and 2 mics (with the noise; frames by their centres):

| key | 10–30 ms | 30–100 ms | 100–300 ms | 0.3–1 s |
| --- | --- | --- | --- | --- |
| F#6 | −4.7 / −4.9 | −3.8 / −3.8 | −1.0 / −0.8 | +0.3 / +0.8 |
| A6 | −7.4 / −7.8 | −5.7 / −5.8 | +3.3 / +3.5 | −2.0 / −1.9 |
| C7 | −10.4 / −11.6 | −6.3 / −6.5 | −0.1 / +0.4 | −0.5 / +0.6 |
| D#7 | −7.0 / −8.6 | −6.5 / −6.9 | −3.2 / −2.8 | −2.5 / −0.4 |
| F#7 | −4.4 / −7.8 | −2.6 / −2.7 | −1.1 / +0.4 | −3.9 / −0.9 |
| A7 | −6.7 / −8.5 | −4.1 / −4.7 | +0.3 / +0.7 | −2.6 / −0.4 |
| C8 | −3.7 / −8.7 | −5.4 / −6.1 | −3.4 / −2.0 | −10.3 / +0.2 |

In the recordings partial 1 carries 79–97 % of the first 100 ms (all layers and mics pooled; C8 66 %), partials 2 and up 0–1 %, the rest lies between the partials. The gap is not only D#7–C8's: it reaches down to F#6 (the lowest key measured here). The noise between the partials is within 1–4 dB over these slices; partial frequencies are within 10 Hz (C8: 128 Hz, at a fifth of the 0–100 ms level).

**2. Cause: a prompt decay of partial 1 the model lacks.** Partial 1's band level falls 130–360 dB/s over 20–100 ms in the recordings (F#6 50–80), then 40–90 dB/s; the model's falls 26–65 dB/s throughout. From 20 to 300 ms the recording drops 5–20 dB more than the model, more at higher layers (C7: 9.5, 11.3, 13.0, 15.3 dB at v4–v16). After 100 ms the model is right again. The recordings rise later than the model (3–7 ms after the strike, the model within 1 ms), which only touches the first 10 ms; from 20 ms the frames are past both rises.

**3. Why the model lacks it.** [[t-062-fast-fourth-component|T-062]]'s fast component is meant for exactly this but is used nowhere above F#4. Its fits at C6–C8 give the fast part 5–20 dB more than the prompt at v12/v16 (at its extrapolated rate 21.2/s, 184 dB/s), but leave −2 to −9 dB of partial 1's band unexplained against its gate of −10 dB (C8 −1 to −5 dB), so all were rejected (`t062_fast.csv`, `resid_db`).

**Review** (Codex, read-only): 6 points. Right and tested: the recording's later rise could steepen its first slope; with the slopes and drop taken from 20 ms instead of 10 ms the result holds (the numbers above). Right, wording: the share was a median over layers; the pooled share is given now. Right, small: frames reach 5 ms beyond their slice's edge (the first two slices smear; 30 ms on not); the onset was stamped at the start of its 2 ms window (fixed); partial bands were not limited to 20 kHz (fixed, no change in the numbers). Plausible, not shown: a broadband transient inside partial 1's band would count as the partial; the energy between the partials, 3–14 % over a band about ten times wider, makes that small except at C8 and F#7.

### Proposal (accepted 2026-12-18: every key with a gap, as a new model version)

| | Question | Proposal |
| --- | --- | --- |
| **D4** | Which keys | Partial 1 from F#6 to C8, and C6/D#6 if the same measure shows the gap there; partial 2 carries under 1 % |
| **D5** | Fit | Not T-062's complex fit with its −10 dB gate: fit partial 1's band level 20–300 ms per sample with the prompt and slow as the tables play them, plus a fast component, its rate free per key and smoothed over the keys, its amplitude per layer; in phase with the prompt at the strike |
| **D6** | Model | A new model version; T-062's fast component at these keys (format unchanged: the fast component already exists at every key, with `n_partials` = 2). Check: the whole note and partial 1, 0–100 ms within 2 dB at those keys, the tail no worse, cost on the Pi 3 (no new modes, so none expected) |

## The top keys' fix (2026-12-18)

`models/piano/salamander-c5/2026-12-18`, built by `training/scripts/t109_treble.jl` (`fit`, `build`, `check`); `2026-12-17` is deleted (git keeps it).

- **D4 Keys.** Every sampled key, in all six layers, where partial 1's band is more than 2 dB too soft over 10–100 ms (median), where its band window resolves that span (at most 1024 samples: from about D#3 up; the bass needs 85–170 ms windows, so its 10–100 ms cannot be measured this way), where T-062 gives partial 1 no fast component yet, and where the fit lowers the error by at least 0.2 dB rms: F#3, C4, A4, C5, D#5, F#5, C6, D#6, F#6, A6, C7, D#7, F#7, A7, C8 (`t109_top_gaps.csv`). Gaps of 2–3 dB below D#3 (C1, D#1, A1, C2) are left.
- **D5 Fit.** Partial 1's band level 10–300 ms, per frame in dB, the shipped tables' components as they play plus a fast one: renders superposed, so the fit plays what the tables will. In phase with the prompt (its gain and frequency), amplitude ρ (over the prompt's) per layer, one for both mics; rate per key on a grid, smoothed over the fitted keys (median of three in log σ), amplitudes refitted at that rate. Rates: 6–12/s from F#3 to F#5, 21/s from C6 to F#6, 45–52/s from A6 up. ρ grows with velocity at the top (C7: 2.9 at v1 to 10.5 at v16, i.e. up to 20 dB over the prompt, which it falls below within about 70 ms). The fit span starts at 10 ms, not 20: at 20–300 ms the top keys took rates near 60/s and overshot 10–100 ms by 3 dB.
- **D6 Model.** The fast component is written into the tables directly (`with_fast_top`): T-007's factorisation (one excitation per partial and layer, the reference layer's balance of components) cannot give a ρ that grows with velocity, and a first build through it lowered the tails of C7–A7 by 2–5 dB. The format stores an excitation per component, so the format, the engine and the number of modes are unchanged. Between sampled keys as T-062's: ρ in dB and log σ linear where both neighbours are fitted, faded towards the floor where only the nearer is. C7's and A7's missing v8 take ρ linear in velocity between v4 and v12.

**Model less recording**, dB, median over layers and mics, `2026-12-17` → `2026-12-18` (`t109_top_check.csv`):

| key | partial 1, 10–100 ms | 100–300 ms | 0.3–1 s | whole note, 10–100 ms | 100–300 ms | 0.3–1 s |
| --- | --- | --- | --- | --- | --- | --- |
| F#3 | −2.0 → −0.9 | +0.1 → +0.7 | +0.6 → +0.7 | −1.7 → −0.9 | −0.0 → +0.2 | +0.2 → +0.2 |
| C4 | −2.7 → −0.3 | −3.2 → −2.4 | −1.2 → −1.1 | −2.7 → −1.4 | −2.0 → −1.8 | −1.1 → −1.1 |
| A4 | −3.9 → −1.1 | −2.3 → −0.1 | +0.2 → +0.9 | −3.7 → −1.5 | −2.3 → −0.9 | +0.4 → +0.9 |
| C5 | −3.5 → +0.3 | −2.0 → −0.8 | +0.2 → +0.4 | −3.3 → +0.2 | −2.0 → −0.8 | +0.1 → +0.3 |
| D#5 | −2.9 → +0.1 | −1.7 → −0.3 | −1.0 → −0.8 | −2.4 → +0.2 | −1.3 → −0.1 | −0.6 → −0.5 |
| F#5 | −4.8 → +0.3 | −2.2 → −0.3 | +2.0 → +2.3 | −4.7 → +0.3 | −2.2 → −0.4 | +2.0 → +2.2 |
| C6 | −3.9 → −1.7 | −1.0 → −0.6 | −0.3 → −0.3 | −4.0 → −2.1 | −1.3 → −0.9 | −1.0 → −1.0 |
| D#6 | −3.0 → −0.4 | −1.6 → −1.2 | −0.2 → −0.2 | −4.0 → −1.6 | −2.3 → −1.9 | −1.4 → −1.4 |
| F#6 | −4.0 → −0.4 | −1.0 → −0.5 | +1.1 → +1.1 | −3.9 → −0.8 | −1.6 → −1.4 | −0.2 → −0.2 |
| A6 | −5.5 → −0.9 | +3.8 → +3.9 | −2.8 → −2.8 | −5.6 → −1.1 | +3.4 → +3.4 | −3.0 → −3.0 |
| C7 | −6.9 → +0.0 | +1.5 → +1.7 | +0.6 → +0.6 | −6.6 → −0.3 | +0.3 → +0.4 | −1.6 → −1.6 |
| D#7 | −6.5 → +0.8 | −3.1 → −3.1 | −0.6 → −0.6 | −5.7 → +0.2 | −3.8 → −3.6 | −4.8 → −4.8 |
| F#7 | −4.5 → −1.6 | +0.7 → +0.8 | −0.7 → −0.7 | −3.7 → −2.0 | −1.5 → −1.4 | −5.9 → −5.9 |
| A7 | −5.1 → +0.7 | +0.7 → +0.8 | −0.8 → −0.8 | −3.5 → −0.4 | −0.1 → +0.0 | −6.4 → −6.4 |
| C8 | −7.1 → −0.5 | −1.2 → −1.0 | +0.4 → +0.4 | −4.7 → −3.0 | −4.4 → −4.3 | −16.3 → −16.3 |

Partial 1 is within 2 dB over 10–100 ms at every fitted key, the tails within 1 dB of before. The whole note too, but for C6 (−2.1) and C8 (−3.0), where a third of the energy lies between the partials (T-108's noise). Single layers stay noisier: ρ jumps between neighbouring layers at some keys (F#6: 0.55, 1.58, 0.32, 1.51 over v1–v8; C6 and A7 have none at v1).

**Pi 3**, as under *Cost*, `2026-12-17` → `2026-12-18`, two runs, with a third scene (every key F#3–C8, pedal down): within ±0.1 ms at every level and scene (F#3–C8 at Medium: 1.497–1.499 → 1.497–1.499 ms; Ultra 3.43–3.49 → 3.45). 2–3 more resonators. Raw: `spikes/modal-bench/results/2026-12-18-pi3-t109-top-*` (timed before the review's fixes, which changed no mode count). Desktop scorecard (`modelling-toolbox.md`): 54.1 → 59.3 µs per block, within its spread (the unchanged uncoupled model moved 120 → 138 µs in the same run).

**Side effect (fixed 2026-12-23):** originally the soft pedal read its depth from an incoherent $t = 0$ mode-power sum, leaving C6 v30 at 3.50 dB, C7 v30 at 3.98 dB, and C4 depth 9 at 7.98 dB. Replaced in `crates/piano/src/dsp/coeffs.rs` with the coherent 0.1 s modal-energy integral per partial (see *Closing pass* below).

**Review** (Codex, read-only, `gpt-6.2-sol`): 6 points. Right and fixed: missing layers interpolated by position instead of velocity (C7, A7: 0.5–0.7 dB); amplitudes refitted at the nearest grid rate instead of the smoothed one (F#3: 8.5 instead of 9.2/s); the 10 ms frame left out of the fit for 1024-sample windows; the test missed the layer and rate interpolation, the damped rates and the gates (added; the gates are checked against `t109_top_gaps.csv`). Right, kept: the wider soft-pedal tolerances (now tightened back to 0.5 dB in the closing pass). Not changed: the fade towards the floor next to an unfitted key acts on the excitation, not on ρ, as T-062's does; with a floor of −200 dB both are silent one key away.

## Closing pass (2026-12-23)

1. **Coherent 0.1 s strike-level table (`crates/piano/src/dsp/coeffs.rs`):** `CoeffSet::compute_levels` now integrates modal energy coherently across components of each partial over the 0.1 s attack window (T-010 D4), incoherently across distinct partials, with exact `delta == 0` sharing of the diagonal kernel, smooth cubic Taylor branches near zero, and adaptive midpoint bisection (`LEVEL_INTERP_TOL_DB = 0.03 dB`, capped at 6 rounds / 0.01 velocity span). On `2026-12-18` this produces 55 velocity knots (~19 KiB total, zero audio-thread allocation) with **0.027 dB** worst interpolation error across all 88 keys × 498 fractional velocities (including A7's steep v1–v2 fast-mode knee at velocity 28.6–29.25). `level_at` and `softer` use linear-power interpolation and its exact closed-form inverse across silent (`−∞`) knots so cancellation never produces NaN. Tightened `piano.rs` (now covering A1, C4, C6, C7, A7, C8 at velocities 30/70/110: all within 0.05 dB of 3.0 / 1.5 dB, `< 0.5 dB` gate) and `host.rs` (C4 depth 3 / 9 dB: `−3.00 / −9.06 dB`, `< 0.5 dB` gate), plus non-circular live-render and synthetic unit tests in `pedals.rs` and `coeffs/tests.rs`. No model file or golden-vector change.
2. **Root-cause diagnosis of C8's whole note and A0 2–3 kHz (model `2026-12-18` kept):**
   - **C8** (`f1 = 4306 Hz`): partial 1 (`3500–5000 Hz`) is already at `−0.1 dB` (10–100 ms) and `+0.7 dB` (0.3–1 s). In `0.3–1.0 s`, 72–93 % of C8's recording power is `< 100 Hz` room rumble (`12.5 Hz` + `88 Hz`, only 2–6 dB above the end-of-file floor). In `10–100 ms`, 82 % of C8's recording power lies *below* 3.5 kHz (between-partial knock/thump, not string energy): `t108_attack_noise.jl`'s `checked_decays` clipped C8's genuine +8–11 dB `100–300 Hz` cheekblock thump by −5.0 to −9.8 dB against F#6–A7, and the 4-layer attack table extrapolates below `v4` (`v1`: −6.4/−7.7 dB, `v2`: −3.0/−4.1 dB vs `v4..v16` −2.4..+0.8 / −3.3..−1.7 dB). Testing a per-key stereo `G_fast` balance hit ±12 dB bounds on 4 keys and worsened C6 (`−2.1 → −2.4 dB`), so it was rejected.
   - **A0 2–3 kHz** (`−4.9 dB`): A0's partials `n = 57..75` themselves match the recordings (`+0.0 dB` median per partial, `−0.6 dB` pooled on-line in 0–0.3 s); 54–59 % of A0's 2–3 kHz recording power lies *between* transverse partials (phantom partials / undamped strings), which transverse measured-modal strings cannot carry.
3. **Independent second-family reviews:**
   - **Prior T-109 commits (`09cc1d0..c0b35c7`, authored by Claude Opus 5.5):** independently reviewed by Gemini Neon (complementing Codex's prior reviews). Verified `FreqDeviation` strict-key validation (`issorted; lt = <=`), `partial_freq`/`rates`/`expand` propagation, `TailFit.tail_mask` + `P.mask[3:6] .= 0` holding all decay laws fixed, `level109` analytic demodulation, and `with_fast_top` damper clamping and linearity with `only_fast`; no additional code defects found beyond the soft-pedal strike-level side effect fixed above.
   - **Coherent strike-level fix (authored by Gemini Neon):** dual-family reviewed and rechecked by Codex (`gpt-6.3-astra` R1, `gpt-6.2-sol` R2) and Claude 5.6 (`opus` R1, `sonnet` R2). All confirmed findings fixed with regression tests: adaptive bisection resolving A7's 1.36 dB fixed-grid interpolation error down to 0.027 dB across all 88 keys, mixed silent/finite interval refinement and closed-form linear-power `level_at`/`softer` eliminating `-inf` NaN propagation, `4410`-sample exact 0.1 s render check at 44.1 kHz, and NaN-safe finiteness assertions.

## Remaining notes (out of scope for T-109)

- **Medium quality quarter-rate phase lag (pre-existing T-029):** in `Medium` quality (`symp_rate_div = 4`), `QuarterRateUpsampler` introduces a 31.5-sample delay on the sympathetic prefix (`prompt` partials 1–4 < 1 kHz) relative to the undelayed `slow`/`fast` rest span, shifting their relative phase (up to ~175° near F#5) so the zero-delay strike-level table disagrees with rendered Medium soft-pedal drops (caught by Claude Opus 5.6 review). Recorded for a separate fix; Ultra, High and Low are unaffected.
- **Non-monotonic raw layer levels (pre-existing):** 8 keys have small velocity-layer dips in Salamander (largest: D#1 3.4 dB, D#2 2.8 dB); `CoeffSet::softer` returns the highest crossing as documented.
- **Non-string / physical gaps:** C8's `100–300 Hz` cheekblock thump & 4-layer soft-velocity attack extrapolation (T-108/T-064), C1–C2 partial 1 below window resolution, and lifting the physical model's 60-partial bass cap belong to their own tasks.
