---
title: "T-108 — The hiss over the bass strings: the attack noise refitted from between the partials"
---
# T-108 — The hiss over the bass strings: the attack noise refitted from between the partials

**Status:** done (2026-12-16; the maintainer's listening check pending) · **Area:** julia, piano · **Depends on:** [[t-063-parametric-attack|T-063]], [[t-012-spike-soundboard-radiation-responses|T-012]]

**Read for that:** [[t-063-parametric-attack|T-063]], [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 1*, *What 2*).

**What:** the maintainer heard noise lying over the bass strings (2026-12-16) and asked for a correct fit, no shortcut such as a gain on the noise. Find the cause, refit, leave everything else as it is.

## Cause

T-063 measured the noise in frames of 43 ms (11 ms from 1 kHz), masking ±47 Hz (±188 Hz) around each partial. Bass partials are 27–90 Hz apart, so the mask left no gaps, and `masked_band_envelopes` then falls back to the band's **whole** energy: the strings' misfit and the phantom partials went into the table as noise. On A0 the model's noise was as loud as its string from 1 to 4 kHz for half a second. Engine and file format were right.

## Method

`training/scripts/t108_attack_noise.jl fit`, functions in `InstrumentsTraining.Piano.Attack` and `.Soundboard`:

1. **Only cells that see between the partials** (`gap_band_envelopes`): a band counts in a frame length only if at least half of its bins, and four or more, are clear of every line. Their level is the 0.25-quantile corrected to the mean (`quantile_mean_ratio`, with the window's bin correlation), so stray lines between the partials do not count.
2. **Frames:** 11, 43 ms (171 ms below 90 Hz) where they resolve the band; otherwise 85–683 ms with a Blackman–Harris window, which keeps strong lines out of weak gaps.
3. **The ring is a sum of decays** (40–1000 dB/s), each starting 0, 10, 20, 30, 50 or 80 ms after the strike, weights ≥ 0, beside slow terms (0–24 dB/s: floor, slow field, string leftovers) that are fitted and **not exported**. Itakura–Saito likelihood, multiplicative updates. Without the later onsets the first 20 ms came out 2–5 dB too loud and the next 40 ms 3–4 dB too quiet. The engine's rise over the hammer contact (T-065) is part of the fit; left out, the first point came out 12 dB low in the test with a 5 ms contact.
4. **Bass:** long frames cannot follow the first 50 ms, so the shape comes from the five lowest keys the short frames resolve (the same board; T-012) and only the level is fitted.
5. **Check against the four nearest keys:** a level more than 10 dB from their median takes it, except from 1 kHz up where the short frames resolve the band. A long-frame level more than 25 dB below the resolved keys' counts as hidden by the strings, not as silence.

Known approximation, as in T-063: gain and band filter are taken as independent; for a decay of 1000 dB/s at 125 Hz the first frame is up to 3.5 dB off.

## Result

Level between the partials, model less recording, 0–0.5 s, median in dB (`t108_attack_noise.jl check`, `t108_between.csv`), T-063 → T-108:

| keys | 31–80 Hz | 100–315 Hz | 400 Hz–1 kHz | 1.3–2 kHz | 2.5–5 kHz | 6.3–12.7 kHz |
| --- | --- | --- | --- | --- | --- | --- |
| A0–D#1 | +5 → 0 | +11 → −2 | +19 → −5 | +24 → −8 | +18 → −7 | +17 → −4 |
| F#1–C2 | +8 → 0 | +10 → −1 | +14 → 0 | +19 → −3 | +15 → −9 | +11 → −5 |
| D#2–F#3 | +2 → −1 | +9 → 0 | +9 → 0 | +12 → −1 | +10 → −2 | +8 → −3 |
| A3–F#5 | 0 → −2 | +1 → 0 | +4 → +2 | +4 → +2 | +5 → +2 | +8 → +2 |
| G5–C7 | 0 → −2 | 0 → −1 | 0 → −2 | +3 → 0 | +3 → 0 | +6 → 0 |
| D#7–C8 | 0 → −2 | 0 → −2 | −1 → −2 | +1 → −1 | +4 → −2 | +8 → 0 |

- **T-063's own measure** (whole bands, 0–0.3 s, energy-weighted) moves little up to C7 (2.56 → 2.64, 1.72 → 1.61, 2.53 → 2.50, 4.22 → 4.46 dB) but gets worse at D#7–C8 (4.07 → 6.43 dB): there the old noise stood in for the partials' own misfit, and the whole note is now about 2 dB softer in its first 100 ms.
- **What the noise was hiding:** A0–D#1 lack energy from 2 kHz up (A0 −10 dB at 2–3 kHz), because the string fits stop at 60 partials. Both gaps are the strings' and go to [[t-109-missing-string-energy|T-109]].
- **Model** `salamander-c5/2026-12-16`: only `attack.power_db` and the golden vectors differ from 2026-12-09; every other tensor is bit-identical. Format v8, engine unchanged.
- **Not examined:** the physical models' and the student's knock tables come from similar code (`t058_physical.jl`, `knock_power`, also on `masked_band_envelopes`) and may have the same fault.

**Review:** Codex, twice (read-only). First round, 8 points: 7 fixed, 1 the approximation named above. Second round, 6 points, all right and fixed: the contact's rise missing from the fit; energies taken over an endless decay instead of as played; a borrowed shape from a neighbour that is itself rejected; the comparison without the longest frames and without the bands below 90 Hz; a test that let onsets move within a block.

**Gates:** fmt, clippy, `cargo nextest run` 982 passed, Julia 30256 passed, bundle + clap-validator 38 passed / 0 failed; demos re-rendered.
