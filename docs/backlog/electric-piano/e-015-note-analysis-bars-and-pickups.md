---
title: "E-015 — Note analysis that tells bar modes from pickup harmonics"
---
# E-015 — Note analysis that tells bar modes from pickup harmonics

**Status:** in progress: Rhodes part built, Clavinet part open (2026-12-24) · **Scope:** julia, epiano · **Depends on:** [[e-003-data-survey-and-licences|E-003]]; to finish, [[e-009-bar-pickup-reference-model|E-009]] (synthetic notes), and [[e-010-clavinet-reference-model|E-010]] for the Clavinet

**Read for that:** [[electric-piano-12-fitting-to-recordings|Electric piano 12]] (steps 1–2), [[electric-piano-02-the-rhodes-tine-and-tonebar|Electric piano 02]], [[t-006-per-note-analysis-of-salamander|T-006]].

**What:** The piano's analysis takes every partial for a string mode. Here harmonics come from the pickup and the inharmonic ping from the bar. Extend the shared `NoteAnalysis` so that it finds per note: onset and level, $f_0$, the two-stage or beating fundamental, upper bar modes, and harmonic envelopes against the fundamental's (the scan of the pickup curve). For the Clavinet: stiff-string partials, the pickup comb, and the release.

**Done when:** On synthetic notes from the reference models the true parameters come back within stated errors, with noise and hum added; the piano's results are unchanged; tables and plots exist for the chosen recordings.

## So far (2026-12-24)

`training/src/epiano/BarAnalysis.jl`, on top of the shared `NoteAnalysis`, which is unchanged:

- `harmonic_lines`: onset, $f_0$, the harmonics' levels over time;
- `fit_pickup`: **swing and rest position in widths of the pickup's bell**, and the bar's decay, from the way the harmonics change while the note decays; optionally with an unknown gain per harmonic, for recordings after an equaliser. It says whether the note **determines** them: not if a swing 1.5 times larger or smaller fits practically as well;
- `upper_modes`: inharmonic lines of the attack. The pickup surrounds a mode at $f$ with sidebands at $f \pm j f_0$; only the strongest of such a family is reported, and at a large swing that need not be the mode itself. A line that could be the family's mirror image at 0 Hz is marked, since it may as well be a second mode.

**On synthetic notes** from [[e-009-bar-pickup-reference-model|E-009]]'s key (65 Hz to 1 kHz, swings 0.5 to 2.5 widths, with an upper mode, noise at −80 dB and hum): $f_0$ within 0.5 cents, swing within 5 %, rest position within 0.03 widths, decay within 2 %, with and without unknown gains of up to ±8 dB; the upper mode's family within 1 % of $f_0$; two modes stay apart; a soft note after an equaliser is reported as not determined. The analysis assumes the same bell as the model, so this tests the method, not the bell.

**On jRhodes3d** (`training/scripts/e015_jrhodes3d.jl`, table in `training/results/epiano/e015_jrhodes3d.csv`, 65 notes):

- **With unknown gains, only 5 notes determine the result:** the two loudest of F1 (swing 5.3 and 3.7 widths, rest position 0.98) and three of E2 (2.3 and 2.0 for the loud ones, rest position 0.51).
- **Assuming that the equaliser left the first five harmonics alone**, 41 notes do. The loudest layer then swings 4.7 widths at F1, 2.3 at E2, 1.6 at A2, 1.3 at D3, 0.8 at D4 and 0.4 at B4 and E5. The rest position comes out nearly the same in the layers of one key, as it must for one voicing: F1 0.94–0.97, A2 0.43–0.44 in the four louder ones, D3 0.28. That speaks for the method in the bass and the middle.
- **The model misses the levels by a lot:** plain RMS error 1.6 to 26 dB, median 5.4 dB, against less than 1 dB on synthetic notes. A few values far off weigh heavily in that (next section). The swings are therefore first estimates, not measurements.

## Where the error comes from (2026-12-24)

`training/scripts/e015_layers.jl`, on the same notes (layer 1 is the loudest stroke):

1. **A few weak values carry it.** With a gain per harmonic, and each harmonic's median error in a note taken out, the median error is 0.8 dB. The 9 % of the values that are off by more than 6 dB hold 94 % of the squared error. Of them 57 % belong to the fourth and fifth harmonic and 22 % to the fundamental; typically they lie 50 dB below the fundamental and 6 s into the note. The set's author removed noise from the 16-bit recordings, which may be why; that was not tested. So the RMS describes these values, not the typical one. They still stand well above the estimated floor (median 29 dB), so a real failure of the model there is not excluded; the fit already limits their weight.
2. **The layers were probably saved at different volumes.** If the tine moves in one sine and the pickup has no memory, the harmonics depend on the swing alone, and all strokes of a key share one curve over the fundamental's level, whatever the bell's shape, as long as the swing is small enough for that level to belong to one swing only. They do not: at the same fundamental the louder stroke's harmonics 2, 3 and 4 are higher by about 5–8, 11–15 and 16–20 dB, much the same for every key. That one-two-three pattern is what a volume difference of 5–8 dB per layer gives at small swings, the louder stroke being saved quieter. It is cleanest between the two softest layers (5.3, 11.4 and 17.9 dB). For the loud strokes the comparison is ambiguous, because a large swing can give the same fundamental as a small one with quite other harmonics. The set's README points the same way without proving it: layers were "sampled to peak at 3dB difference per layer" on the low notes. So **levels should not be compared between layers**; the equaliser is presumably the same for all of them.
3. **The fundamental's average decay is close to one exponential for the softest strokes.** It falls at nearly the same rate from 0.1 to 5 s at most keys (F1 2.1, 1.9, 1.6 dB/s; F4 3.7, 3.6, 3.4). B1 and A2 start slower, G6 is irregular. A strong second stage is not seen there; beating can hide in such averages, and nothing is said about hard strokes.

A trial fit of all strokes of a key together, with one equaliser, one volume per stroke and a free swing over time, brought the median error at F1 to B3 from about 1.9–2.4 dB (one volume for all) to 0.6–1.3 dB. But with that much freedom it did not pin down the swing, and bells with exponents 1, 1.5 and 2.5 fitted about equally well. A fit with one decay law per key might do better. The trial is not part of the scripts.

**Review.** Codex (gpt-6.2-sol) on this section: the ambiguity at large swings, how the residuals were centred, and too strong conclusions on decay and bell; corrected above. A second family is missing.

**Open:** a joint fit with one equaliser and one decay per key, which may determine more than the five notes above; plots; the Clavinet (stiff-string partials, comb, release), now possible on synthetic notes from [[e-010-clavinet-reference-model|E-010]]; the bell's shape, which needs a published static measurement of the pickup or its geometry ([[e-005-values-from-published-sources|E-005]]).
