---
title: "T-062 — A fast fourth component for partials 1–2 (P-007)"
---
# T-062 — A fast fourth component for partials 1–2 (P-007)

**Status:** done (2026-12-07) · **Area:** julia, piano · **Depends on:** T-012 (done)

**Read for that:** [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 5*, *Decision*), [[t-007-modal-reference-piano|T-007]] (H10), [[piano-model-file|Piano model file]] (v4), [[piano-notes|Piano notes]] (the paths a new model touches), P-007 in the [[problem-log|Problem log]].

**What:** the recordings' fundamental (and second partial) falls faster in the first half second than any of the model's three components allow, over most of the keyboard (T-012 What 5: σ 0.05–0.5 s of 1–6.5/s against a prompt of 0.3–2/s). Decided by the maintainer with T-012 (2026-12-07): a **fourth component, "fast"**, for partials 1 and 2:

1. **Fit, per sample** (the 119 samples of the model, both mics): for partials 1–2, the four components prompt, slow, partner and fast on the partial's DFT bins (± $f_1/2$, from the strike, the contact rise included, as D3′'s `partial_refit`), with the frequency and beat from the sample's fit (`t038_partials.csv`) and the prompt and slow rates the model's own (T-038's laws, as the tables play them) held; the fast rate free (above the prompt's), the four complex amplitudes by least squares.
2. **Smooth the fast rate over the keys** per partial (log σ, weighted by the fast component's energy, samples where it does not lower the band's residual left out), into `t062_fast.toml`.
3. **Refit** the amplitudes with the smoothed rate held (`t062_fast.csv`): they replace the three components' amplitudes of partials 1–2; the fast amplitude is the fourth.
4. **Tables:** S = 4 (`components = ["prompt", "slow", "slow_partner", "fast"]`), the fast component with `n_partials` = 2 at every key and its rate from the curve; E and G by T-007's factorisation as for the other three. No format change (the engine loops over `max_strings`). A new model directory (`MODEL_VERSION`), golden vectors, the Rust paths in [[piano-notes|Piano notes]], `t048_velocity.jl model` and `fit` re-run; the old directory deleted.
5. **Check:** partials 1–2 against the recordings (envelope error in dB, 0–0.5 s and 0.5–3 s, old and new tables, all sampled keys), and T-012 What 6's 0–0.3 s attack error; demo renders.

**Done when:** `t062_fast.toml`, `t062_fast.csv` and the check are committed with a table on this page; partials 1–2's early error is lower than the old model's without a worse tail; the new model is the plugin's, all gates green (Rust, Julia, bundle + clap-validator), demos refreshed, P-007 updated.

## Results (2026-12-07)

`t062_fast.jl fit` (≈ 4 min on all threads) then `check`; model `salamander-c5` 2026-12-07.

**What the plan had to change.** The first runs made the tables *worse* (late error of partials 1–2 from 2.9 to 7.8 dB), each time for a reason a single sample's fit does not show:

1. **Held frequency.** At the curves' frequencies (T-037) a partial is up to 0.2 Hz off over 6 s and the fit fails. The frequency is free within max(0.3 Hz, 1 cent) of D3′'s per-sample fit (`data/t012/cache`). Wider freedom (10 cents) let treble partials wander onto their neighbours' energy in the band (C8 by 10–20 Hz).
2. **Beat held at T-038's.** With the beat free, a near-zero beat made slow and partner cancel at high amplitude (C2's second partial: both +48 dB), and the per-mic beats differ (D#3: 0.10 and −0.01 Hz), while the tables render one beat per partial. The pair's amplitudes are only right for their own beat, so `fast_refit(…; beat_free = false)` holds the beat the tables render. The amplitudes' least squares also carry a relative ridge (1e-4) against cancelling pairs.
3. **Candidates per sample.** A sample's partial is a candidate where the fit describes its band at both mics (residual ≤ −10 dB) and the fast component lowers it by ≥ 1 dB (mean); otherwise its T-038 three components stay, with no fast one.
4. **Selection per key (step 4, `select!`).** Fitted well per sample, four components can still render worse: the tables factor a key's layers with the reference layer's phases (E/G), and where the layers split the energy between prompt and fast differently (D#2's first partial: slow 1 dB below the prompt at v4/v8, 13 dB at v12/v16) the other layers come out wrong. So a key's candidates stay only where the tables with them lower the key's envelope error (early plus late, over its layers). This is in-sample, as the check is.

**Where it is used:** partial 1 at A2, C3, D#3, F#2, A3; partial 2 at D#1, F#1, C2, D#2, F#2, A3, C4, D#4, F#4 (52 sample-partials of 234). Above F#4 no key keeps it: the fast fits there either describe too little of the band or render worse. Fast rates (`t062_fast.toml`): partial 1 3–8/s from A2 to C4 (C3 4.1/s: the P-007 key), 13–47/s elsewhere; partial 2 2–10/s from C2 to C5, 25–80/s elsewhere. Between keys the fast excitation is interpolated in dB toward its floor, so it fades within the next sampled key.

**Check** (envelope error of partials 1–2 against the recordings, RMS dB, mean over mics, median over layers; old → new):

| key | p1 0–0.5 s | p1 0.5–3 s | p2 0–0.5 s | p2 0.5–3 s |
| --- | --- | --- | --- | --- |
| A0 | 7.7 → 7.7 | 4.8 → 4.8 | 1.0 → 1.0 | 1.1 → 1.1 |
| C1 | 11.1 → 11.1 | 8.4 → 8.4 | 1.9 → 1.9 | 2.1 → 2.1 |
| D#1 | 4.9 → 4.9 | 2.6 → 2.6 | 2.1 → 0.3 | 2.2 → 0.4 |
| F#1 | 1.8 → 1.8 | 3.6 → 3.6 | 2.1 → 1.4 | 2.3 → 1.3 |
| A1 | 4.2 → 4.2 | 3.3 → 3.3 | 0.9 → 0.9 | 1.7 → 1.7 |
| C2 | 0.9 → 0.9 | 0.8 → 0.8 | 4.4 → 0.8 | 4.5 → 4.9 |
| D#2 | 1.0 → 1.0 | 1.5 → 1.5 | 2.8 → 0.9 | 2.8 → 3.2 |
| F#2 | 0.7 → 0.4 | 0.6 → 0.5 | 1.7 → 0.4 | 4.6 → 2.7 |
| A2 | 2.2 → 0.9 | 2.3 → 0.7 | 1.3 → 1.3 | 2.0 → 2.0 |
| C3 | 9.5 → 1.6 | 7.6 → 7.9 | 2.3 → 2.3 | 3.4 → 3.4 |
| D#3 | 1.7 → 0.5 | 1.8 → 1.1 | 0.9 → 0.9 | 0.9 → 0.9 |
| F#3 | 1.3 → 1.3 | 1.7 → 1.7 | 2.1 → 2.1 | 1.0 → 1.0 |
| A3 | 1.2 → 0.9 | 2.0 → 0.8 | 2.1 → 1.2 | 2.0 → 1.7 |
| C4 | 3.6 → 3.6 | 1.5 → 1.5 | 2.3 → 0.4 | 2.0 → 1.8 |
| D#4 | 1.8 → 1.8 | 1.3 → 1.3 | 2.9 → 0.8 | 4.3 → 1.7 |
| F#4 | 0.6 → 0.6 | 1.6 → 1.6 | 2.3 → 0.9 | 3.5 → 4.7 |
| A4 | 2.6 → 2.6 | 1.7 → 1.7 | 2.2 → 2.2 | 3.7 → 3.7 |
| C5 | 2.3 → 2.3 | 2.5 → 2.5 | 3.3 → 3.3 | 4.2 → 4.2 |
| D#5 | 3.1 → 3.1 | 2.6 → 2.6 | 1.1 → 1.1 | 3.1 → 3.1 |
| F#5 | 3.0 → 3.0 | 3.5 → 3.5 | 2.6 → 2.6 | 4.9 → 4.9 |
| A5 | 2.4 → 2.4 | 3.7 → 3.7 | 3.9 → 3.9 | 4.5 → 4.5 |
| C6 | 5.2 → 5.2 | 3.7 → 3.7 | 5.1 → 5.1 | 4.3 → 4.3 |
| D#6 | 3.2 → 3.2 | 3.9 → 3.9 | 3.9 → 3.9 | 5.5 → 5.5 |
| F#6 | 4.6 → 4.6 | 5.7 → 5.7 | 4.2 → 4.2 | 5.2 → 5.2 |
| A6 | 5.5 → 5.5 | 4.0 → 4.0 | 5.0 → 5.0 | 2.8 → 2.8 |
| C7 | 4.9 → 4.9 | 2.6 → 2.6 | 5.0 → 5.0 | 1.8 → 1.8 |
| D#7 | 6.4 → 6.4 | 3.8 → 3.8 | 4.3 → 4.3 | 3.7 → 3.7 |
| F#7 | 4.2 → 4.2 | 3.7 → 3.7 | 4.4 → 4.4 | 3.0 → 3.0 |
| A7 | 5.0 → 5.0 | 3.9 → 3.9 | 4.9 → 4.9 | 1.3 → 1.3 |
| C8 | 4.3 → 4.3 | 1.4 → 1.4 | 3.5 → 3.5 | 10.2 → 10.2 |
| all | 3.1 → 2.9 | 2.9 → 2.9 | 3.0 → 2.2 | 3.4 → 2.9 |

Partial 1 early 3.1 → 2.9 dB with the tail unchanged, partial 2 early 3.0 → 2.2 dB and late 3.4 → 2.9 dB. P-007's key, C3, falls from 9.5 to 1.6 dB in the first half second (its tail 7.6 → 7.9 dB: its slow decay is T-038's law's, not this task's). No key is worse in sum. T-012 What 6's 0–0.3 s attack error is measured with these tables as the baseline of T-063.

**Side effect (fixed in [[t-109-missing-string-energy|T-109]], 2026-12-23):** originally the engine's strike level (`CoeffSet::levels`, used by the soft pedal, T-010 D4) summed the modes' powers incoherently, so C4 at depth 9 lowered 0.1 s energy by 8.3 dB (8.0 dB after T-109's fast partial 1). T-109 replaced it with the coherent 0.1 s modal-energy integral per partial with adaptive velocity bisection, bringing C4 depth 9 back to 9.06 dB (within 0.5 dB).
