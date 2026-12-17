---
title: "T-109 — String energy the measured model lacks: above partial 60 in the low bass, and the top keys' attack"
---
# T-109 — String energy the measured model lacks: above partial 60 in the low bass, and the top keys' attack

**Status:** open (A0–C2 fixed and the plugin's default since 2026-12-17, model version `2026-12-17`; D#7–C8 measured 2026-12-18, fix to decide) · **Area:** julia, rust, piano · **Depends on:** [[t-108-bass-strings-noise|T-108]]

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

### Proposal (to decide)

| | Question | Proposal |
| --- | --- | --- |
| **D4** | Which keys | Partial 1 from F#6 to C8, and C6/D#6 if the same measure shows the gap there; partial 2 carries under 1 % |
| **D5** | Fit | Not T-062's complex fit with its −10 dB gate: fit partial 1's band level 20–300 ms per sample with the prompt and slow as the tables play them, plus a fast component, its rate free per key and smoothed over the keys, its amplitude per layer; in phase with the prompt at the strike |
| **D6** | Model | A new model version; T-062's fast component at these keys (format unchanged: the fast component already exists at every key, with `n_partials` = 2). Check: the whole note and partial 1, 0–100 ms within 2 dB at those keys, the tail no worse, cost on the Pi 3 (no new modes, so none expected) |

## Open

1. **The top keys' first 100 ms** (gap 2): partial 1's prompt decay is missing at F#6–C8 (C6/D#6 not measured), 3–12 dB too soft over 10–100 ms, aim 2 dB. Measured; D4–D6 to decide.
2. **Bands still outside "about 4 dB":** A0 at 2–3 kHz (−4.9 dB), C1 at 100–300 Hz (−4.6 dB, as before T-109), single layers up to −11.3 dB (D#1, 3–5 kHz, 0.3–1.5 s).
3. **Review by another provider:** only Codex has reviewed the fix.
