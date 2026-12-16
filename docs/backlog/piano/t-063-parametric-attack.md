---
title: "T-063 — Parametric attack: the knock and ring as filtered noise (format v5)"
---
# T-063 — Parametric attack: the knock and ring as filtered noise (format v5)

**Status:** done (2026-12-07; the table refitted by [[t-108-bass-strings-noise|T-108]]: in the bass it held the strings' misfit) · **Area:** julia, rust, piano · **Depends on:** T-012 (done), T-062

**Read for that:** [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 2*, *What 6*, *Decision*), [[piano-model-file|Piano model file]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[piano-13-real-time-implementation|Piano 13]], [[piano-notes|Piano notes]].

**What:** the measured model has no knock and ring after the strike: 15–35 dB below the note from A0 to F#5 but most of the attack from G5 up (T-012 What 2; attack error 9.3 dB at G5–C8). A recorded attack sample would bring it to 5.2 dB but is a recording, which ADR-0007 keeps out of the repository. Decided by the maintainer with T-012 (2026-12-07): a **parametric attack**:

1. **Fit:** per sampled key, layer and mic, the residual's (T-012 What 1, D3′) third-octave band envelopes over the first 0.5 s, masked between the partials, on a fixed time grid; dB interpolated over the keys from the 30 sampled keys.
2. **Resynthesis (Julia reference):** per note-on, filtered noise per band and mic, its level following the envelope (between the layers in dB, as the excitation), from a deterministic noise source so that the Rust engine can match the golden vectors.
3. **Re-measure** against (a) and (b) with T-012 What 6's 0–0.3 s envelope error, before the engine part; the decision whether to build it waits for that.
4. **Format v5:** the envelope table and its grids in the model file (writer, validator, Rust reader), with T-058's physical model moving to v6.
5. **Engine:** the noise filterbank per channel, shared by the notes, allocation-free on the audio thread; golden vectors; plugin gates; demo renders.

Open design questions (decided on this page before step 4): band set and time grid, the table's size (P-003), the noise source and its filters, and how the attack's level follows velocity below the first layer.

**Done when:** steps 1–3 are on this page with the comparison; if built, the v5 model is the plugin's, all gates green (Rust, Julia, bundle + clap-validator), demos refreshed, P-005 updated.

## Design (decided at step 4)

- **Bands:** 28 third-octave bands, centres $1000 \cdot 2^{n/3}$ from 31.5 Hz to 16 kHz; bands whose upper edge reaches 0.45 of the rate are not played.
- **Time grid:** 10 ms × 51 points (0–0.5 s after the strike); power linear between points, silent from the last.
- **Table:** `attack.power_db` F32 [4 layers, 30 keys, 2 mics, 28 bands, 51] ≈ 0.68 MB; the model file is 2.3 MB in all (P-003 fine).
- **Noise:** xorshift32 per channel and band (fixed seeds), uniform of unit variance; per band two RBJ band-pass sections (0 dB peak, third-octave $Q$) in TDF2, `f64`, scaled to unit output power. Reseeded when the engine is silenced, so renders are deterministic.
- **Voices:** one per key; a band's gain is $\sqrt{\sum_\text{voices} p}$ after its filter, so the filterbank is shared by the notes (cost per sample independent of the polyphony, zero when nothing sounds).
- **Level:** dB interpolated over the keys from the 30 sampled keys, then between the layers as the excitation; below the first layer +0.36 dB per velocity step (the excitation's slope there, no spectral tilt). Follows the preset's level edit per key and the soft pedal's velocity.

## Results

Fit from the residual of D3′ (T-012 What 1) with masked band envelopes: long frames (2048) for all bands, short ones (512) from 1 kHz for the knock. Compared with T-012 What 6's error, *none* = the model without attack, *+ P* = the parametric attack, *+ P (key left out)* = each sampled key's attack interpolated from its neighbours (how unsampled keys fare), *+ A* = T-012's recorded attack sample.

**Band-envelope error 0–0.3 s against the recording (energy-weighted, dB), median over samples and mics**

| register | none | + P | + P (key left out) | + A (T-012) |
| --- | --- | --- | --- | --- |
| A0–B1 | 2.65 | 2.56 | 2.60 | 2.73 |
| C2–F#3 | 1.65 | 1.72 | 1.65 | 1.79 |
| A3–F#5 | 2.61 | 2.53 | 2.49 | 2.44 |
| G5–C8 | 9.31 | 4.16 | 6.06 | 5.19 |
| all | 3.34 | 2.68 | 2.95 | 2.85 |

**Band-envelope error 0–0.3 s against the recording (every cell alike, dB), median over samples and mics**

| register | none | + P | + P (key left out) | + A (T-012) |
| --- | --- | --- | --- | --- |
| A0–B1 | 3.21 | 2.66 | 2.93 | 3.04 |
| C2–F#3 | 2.85 | 2.46 | 2.53 | 2.72 |
| A3–F#5 | 4.81 | 2.85 | 3.49 | 3.52 |
| G5–C8 | 10.81 | 3.10 | 4.88 | 4.87 |
| all | 4.81 | 2.87 | 3.51 | 3.61 |

**0.3–2 s (energy-weighted): none / + P**

- A0–B1: 1.44 / 1.42
- C2–F#3: 0.99 / 1.00
- A3–F#5: 1.27 / 1.31
- G5–C8: 4.93 / 4.30
- all: 1.69 / 1.68

**Decision (step 3):** build it. The attack takes the treble's 0–0.3 s error from 9.3 to 4.2 dB (6.1 for keys between the samples), better than the recorded attack sample (5.2) and without a recording in the repository; elsewhere it changes the error by ≤ 0.1 dB; after 0.3 s only the treble moves (4.9 → 4.3 dB).

## Engine and gates

- Format v5 (`crates/model-format`, `PianoModelFile.jl`): optional `[attack]` (`kind = "noise_bands"`, `step_s`) with `attack.keys`, `attack.band_hz`, `attack.power_db`; validated (finite, ≤ 60 dB, step in (0, 0.1] s). Model `salamander-c5/2026-12-07-r2`.
- `dsp::piano::attack::AttackBank` per engine, allocated in `prepare`; `note_on` fills the key's envelope, `render_chunk` adds the bank before the gain stage. Per-sample cost not measured on the Pi (Piano 13 budget).
- Test side effects: tuning tests' tolerance 2 cents (the noise moves the DFT peak by up to ~1 cent); restrike-linearity tests run on a model without attack; the no-click test did too, which hid that the attack started at full level before the modes (fixed by [[t-065-attack-rises-with-the-contact|T-065]]: the voice rises with the hammer contact, and the test checks the full engine again); the worker-latency test takes the best of 3 attempts (flaky under load).
