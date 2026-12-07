---
title: "T-062 — A fast fourth component for partials 1–2 (P-007)"
---
# T-062 — A fast fourth component for partials 1–2 (P-007)

**Status:** open · **Area:** julia, piano · **Depends on:** T-012 (done)

**Read for that:** [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 5*, *Decision*), [[t-007-modal-reference-piano|T-007]] (H10), [[piano-model-file|Piano model file]] (v4), [[piano-notes|Piano notes]] (the paths a new model touches), P-007 in the [[problem-log|Problem log]].

**What:** the recordings' fundamental (and second partial) falls faster in the first half second than any of the model's three components allow, over most of the keyboard (T-012 What 5: σ 0.05–0.5 s of 1–6.5/s against a prompt of 0.3–2/s). Decided by the maintainer with T-012 (2026-12-07): a **fourth component, "fast"**, for partials 1 and 2:

1. **Fit, per sample** (the 119 samples of the model, both mics): for partials 1–2, the four components prompt, slow, partner and fast on the partial's DFT bins (± $f_1/2$, from the strike, the contact rise included, as D3′'s `partial_refit`), with the frequency and beat from the sample's fit (`t038_partials.csv`) and the prompt and slow rates the model's own (T-038's laws, as the tables play them) held; the fast rate free (above the prompt's), the four complex amplitudes by least squares.
2. **Smooth the fast rate over the keys** per partial (log σ, weighted by the fast component's energy, samples where it does not lower the band's residual left out), into `t062_fast.toml`.
3. **Refit** the amplitudes with the smoothed rate held (`t062_fast.csv`): they replace the three components' amplitudes of partials 1–2; the fast amplitude is the fourth.
4. **Tables:** S = 4 (`components = ["prompt", "slow", "slow_partner", "fast"]`), the fast component with `n_partials` = 2 at every key and its rate from the curve; E and G by T-007's factorisation as for the other three. No format change (the engine loops over `max_strings`). A new model directory (`MODEL_VERSION`), golden vectors, the Rust paths in [[piano-notes|Piano notes]], `t048_velocity.jl model` and `fit` re-run; the old directory deleted.
5. **Check:** partials 1–2 against the recordings (envelope error in dB, 0–0.5 s and 0.5–3 s, old and new tables, all sampled keys), and T-012 What 6's 0–0.3 s attack error; demo renders.

**Done when:** `t062_fast.toml`, `t062_fast.csv` and the check are committed with a table on this page; partials 1–2's early error is lower than the old model's without a worse tail; the new model is the plugin's, all gates green (Rust, Julia, bundle + clap-validator), demos refreshed, P-007 updated.
