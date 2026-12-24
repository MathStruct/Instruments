---
title: "T-131 — Duplex scale and pitch glide: measure, then decide"
---
# T-131 — Duplex scale and pitch glide: measure, then decide

**Status:** measured 2026-12-24, review pending; proposal: model neither · **Scope:** julia, piano, docs · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Strings*), [[piano-08-nonlinear-string|Piano 08]], [[piano-09-dampers-pedals-sympathetic|Piano 09]] (*Duplex scaling*).

**What:** The series explains two mechanisms that no model has and no task covers:

- **Duplex or aliquot lengths** behind the bridge ring freely in the treble, never damped.
- **Pitch glide:** large vibrations raise the tension, a loud bass note starts sharp. The physical strings are linear; phantom partials are computed from them but do not act back.

Measure both in the Salamander recordings first: the frequency of the bass partials over time at v16 against v4, and undamped lines between the partials after the release in the top three octaves. Below what is audible, write the result on the series pages and close the task.

**Done when:** A table with the measured size, its uncertainty and the audibility threshold used, per register; a decision with a follow-up task or none; the two series pages say what is modelled.

## Result

Script `training/scripts/t131_glide_duplex.jl`, glide estimator `InstrumentsTraining.Piano.PitchGlide` (tested on synthetic beating strings with a known glide of 0, 3 and 12 cents, recovered within 1 cent). Tables `t131_glide.csv` and `t131_lines.csv` in `training/results/salamander/`. Not reviewed.

**Pitch glide: under 1 cent.** Tension rises with the string's energy and moves all partials by the same interval, so the glide is the slope of the partials' frequency over the note's energy, median over partials 2–16. Beating strings shift the frequency too, but alike in loud and soft layers; the loud layer minus the soft ones is what the strike's force adds.

| Keys | Glide at v16 minus the mean of v4 and v1, cents: median (range) |
| --- | --- |
| A0–G#2 (8 sampled keys) | 0.31 (−0.20 to 0.46) |
| A2–B3 (5) | 0.30 (0.18 to 0.93) |
| C4–A4 (4) | 0.02 (−0.21 to 0.52) |

From v12 down there is almost nothing, as a law in the energy predicts. The glide counts from 0.135 s after the strike; before that the 0.25 s analysis cannot look, and the glide there can be larger by as much as the energy is, a few dB. The two microphones agree within 0.05 to 0.3 cents. As the limit of audibility 3 cents was **assumed**; no published value was found that could be read here (the study to look up is Järveläinen and Välimäki, *Audibility of initial pitch glides in string instrument sounds*, ICMC 2001). The measured size is at most a third of that.

**Duplex: there, and faint.** In the release files of C5 to D#6 (6 keys, 2 microphones, loud layer), 0.6 to 1.4 s after the damper came down, lines more than 20 dB above their surroundings between 0.7 and 12 kHz were sorted: partials of the struck string (25 cents), partials of the undamped strings from F#6 up (15 cents), neither.

- 16 of 103 lines are neither. They **come back at the same frequency in other notes' files**: each in 2.1 other notes on average within 5 cents, 0.00 by chance. The most frequent are 1703 Hz (5 of 6 notes), 2212 Hz (4) and 1822 Hz (2). No key has these pitches, and they do not depend on the key struck: lengths of string outside the speaking part, or another resonating part of the instrument. The recordings cannot tell which.
- Their power is **30 to 56 dB below** the note before its release, and always below what is left of the struck string and, in 6 of the 8 cases that have both, below the undamped top strings, which the engine has (T-056).

**Proposal:** model neither now. Two or three fixed resonators for the 1.7 to 2.2 kHz lines would be cheap, but the engine's release is about three times too long ([[t-127-damper-motion-and-release-velocity|T-127]]) and covers them; look again when that is decided.

**A side result for T-127:** 0.6 s after the damper the struck string's own lines are still only 8 to 38 dB down in these files, where two other recorded pianos have fallen by about 30 dB after 0.24 s. The `harm*` files do not behave like an ordinary release.
