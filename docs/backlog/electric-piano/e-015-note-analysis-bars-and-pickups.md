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
- **The model misses the levels by a lot:** plain RMS error 1.6 to 26 dB, median 5.4 dB, against less than 1 dB on synthetic notes. A few values far off weigh heavily in that. Reasons not separated yet: the bell's shape, a tine that does not move in one decaying sine, the noise removal, weak harmonics. The swings are therefore first estimates, not measurements.

**Open:** the reasons for that error, with plots; the two-stage or beating fundamental; a bell with free exponent; the Clavinet (stiff-string partials, comb, release), which waits for [[e-010-clavinet-reference-model|E-010]].
