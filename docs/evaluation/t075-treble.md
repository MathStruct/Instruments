---
title: "Upper-register diagnosis — C8 pitch, attack and the last two semitones"
---
# Upper-register diagnosis — C8 pitch, attack and the last two semitones

The C8 ring in the measured-modal model is about 49 cents flat against the raw Salamander recording. The tuning reference matters. The retuned SFZ lowers C8 by 38 cents at each of the four evaluation velocities. A correction fitted to raw WAVs would overshoot that sampler target. The original affected preset, host rate, quality, external tuning and model hash still need confirmation from the player.

## Isolated strikes

The controlled run uses the two published models, engine defaults (Recorded tuning, A4 at 440 Hz, Ultra), 48 kHz stereo, no external tuning or pedals. Each strike starts from reset. At v10 (MIDI velocity 76.5), the left-mic 0–100 ms peak near the expected pitch reproduces [[treble-review|T-074]] to the nearest Hz.

| Key | Raw recording (Hz) | Measured-modal (Hz) | Physical T-061 (Hz) |
| --- | ---: | ---: | ---: |
| C7 | 2117 | 2118 | 2120 |
| D♯7 | 2517 | 2527 | 2528 |
| F♯7 | 3009 | 3015 | 3017 |
| A7 | 3601 | 3602 | 3603 |
| C8 | 4397 | 4306 | 4310 |

C8v10's recorded near-pitch peak sits 8 dB below the strongest peak. The two stock renders put it at the maximum. At 50–150 ms the left-mic peaks are 4431, 4306 and 4311 Hz. Tuning and the attack balance can be tested independently.

| C8 model | Ring frequency MAE (cents) | Attack-to-ring MAE (dB) | Decay-slope MAE (dB/s) | Stereo L/R level difference MAE (dB) |
| --- | ---: | ---: | ---: | ---: |
| Measured-modal | 49.39 | 4.68 | 14.75 | 1.74 |
| Physical T-061 | 47.47 | 3.88 | 27.04 | 2.68 |
| Measured, pitch only | 0.57 | 4.55 | 15.57 | 1.65 |
| Measured, attack only | 49.39 | 3.19 | 14.67 | 1.34 |

Each mean uses v3, v6, v10 and v14, both mics. These are held-out velocities for the trials on this recording set. Generalization to another take of the same piano remains unmeasured.

- **Pitch.** The median 50–150 ms near-pitch peak across the two mics at v1, v2, v4, v8, v12 and v16 is 4430.42 Hz. The local pitch trial scales the C8 modal frequencies by the ratio of that target to the first stored mode.
- **Attack.** An independent trial adds 6 dB to the first three 10 ms attack-table frames on the C8 anchor. It reduces the attack-to-ring error. The mean error in the prominence of the near-pitch peak goes from 3.81 to 3.97 dB. Raising the noise alone does not reproduce the recorded spectrum.
- **Interpolation.** At v10 the measured-model left-mic ring runs 3602, 3823, 4057 and 4306 Hz from A7 to C8. Moving just C8 to 4430 Hz creates a final interval of about 153 cents. An A/B holds A7 and the corrected C8 fixed and distributes the correction in cents across A♯7 and B7. The three resulting intervals are 119.3, 119.3 and 119.7 cents on v10. MIDI 95, 97, 98, 100, 101, 103, 104, 106 and 107 lack independent Salamander strikes. MAPS ENSTDkCl supplies recordings of another instrument for every semitone. Its dynamics, sustain state and tuning differ. The interpolation trial has no same-piano validation for those nine keys.

At C4 the pitch-only and attack-only trials reproduce the baseline WAV bytes at all 16 layers. The interpolation trial produces a small measurable difference at C4 (v10 difference RMS 95.0 dB below baseline, v16 88.0 dB below). The lower control therefore matters even when only upper-key tensor rows are edited.

## Measurements and listening

From the repository root, build with `nix develop -c cargo build --release -p instruments-demos`. Run `python3 training/scripts/t075_treble.py` with NumPy, SciPy and the local Salamander WAVs. The optional local MAPS ENSTDkCl part 1 archive supplies three independent chromatic scales under `data/t075/independent/`, with archive member names and sustain flags in `sources.csv`. Salamander recordings are by Alexander Holm (CC BY 3.0). The MAPS database by Valentin Emiya, Telecom ParisTech, is CC BY-NC-SA 2.0 FR. Its audio remains in the local data directory.

The separate top-octave slice in `training/results/salamander/t075_treble.csv` covers MIDI 95–108 plus the C4 control (60), all 16 layers, and each mic. `t075_models.csv` records SHA-256 hashes of the baseline and trial tensors. The per-mic analysis starts at the first sample exceeding 5% of that mic's peak. A 100 ms symmetric Hann window and 65536-point FFT measure the strongest bin from 0.89 to 1.12 times the nominal key frequency at onset and again 50 ms later. This pitch proxy can pick broadband energy on a weak strike. Relative peak level is a source-quality indicator.

Early, middle and late levels are mean-square dBFS over 0–10, 10–30 and 30–100 ms. Attack-to-ring is early minus late. It includes both strings and noise. Decay is the level difference from 50–100 to 200–250 ms divided by 0.15 s. Stereo difference is left minus right mean-square level in the same 100 ms window from a common onset. For partials 1–6, the CSV lists detected frequencies and matched, missing and extra indices. Detection uses the 50–150 ms spectrum, a −40 dB peak threshold and minimum prominence of 0.8% of its maximum magnitude. The frequency band around partial n is ±min(0.4, 0.10n) fundamentals. A match needs the same index and frequency within 85 cents. Band counts omit higher and very weak partials. Blank comparison fields on unvalidated keys indicate missing reference audio.

Listen in `data/t075/listen/`. Each folder has anonymous stereo WAVs at original and RMS-matched levels. A common gain per stereo clip preserves its mic balance. The scale begins with C4 and continues chromatically from B6 to C8. The repeated-note phrase uses engine note-offs at 150 ms, restrikes 40 ms later, and a 500 ms hold. Isolated trials cover soft, medium and hard notes (v3, v10 and v14).

Start with `k108v10/raw-reference.wav`, then compare A and B in `c8-pitch-v10/matched/` and `c8-attack-v10/matched/`. Use the A7–C8 interpolation trials for the transition. Repeat at soft and hard velocities and original levels. Record the trial ID, letter or no preference, setup, perceived pitch/attack/transition and whether the original complaint persists before opening `data/t075/decode.csv`. **Listening outcome (2026-12-11).** The maintainer listened to all the trials, from the `listening` branch's `t075/` copy. He reports that the upper register now sounds far better and that he cannot tell the clips from the original. No trial was preferred, and the original complaint no longer persists. None of the three edits is adopted; they stay local experimental models. Per-trial letters and the playback setup were not recorded.

## Cutoff regression

A separate fixture places one partial 1% above the Low quality limit of 4 kHz at 48 kHz, then tunes it to 1% below. Both engines previously discarded it. Both now retain the audible lane. A 44.1 kHz single-partial test also crosses Nyquist during a live measured-model swap and checks the output against the same partial stored directly at its destination frequency. The fixture exercises allocation-free block processing. The cutoff issue occurs with downward tuning and is independent of the discrepancy in the default C8 render.

The release `pi_passage` benchmark on a Ryzen 7 7800X3D, single thread, 48 kHz and 64-frame blocks, rendered the dense 40-key passage at real-time factors of 0.046 measured-modal and 0.310 physical (best of three). The measured-model slowest block was 0.395 ms. The physical model's first block took 1.63–1.66 ms in all three runs, over its 1.33 ms deadline. Ten-note chord attack blocks at the 99.9th percentile took 0.094 and 0.414 ms respectively. These measurements cover the published models at recorded tuning on this workstation.
