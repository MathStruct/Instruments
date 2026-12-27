---
title: "E-016 — Fit the Rhodes"
---
# E-016 — Fit the Rhodes

**Status:** in progress: fitted, model written; listening and second review open (2026-12-26) · **Scope:** julia, data, epiano · **Depends on:** [[e-009-bar-pickup-reference-model|E-009]], [[e-015-note-analysis-bars-and-pickups|E-015]], [[e-003-data-survey-and-licences|E-003]] (jRhodes3d); published values from [[e-005-values-from-published-sources|E-005]]

**Read for that:** [[electric-piano-12-fitting-to-recordings|Electric piano 12]], [[electric-piano-02-the-rhodes-tine-and-tonebar|Electric piano 02]], [[electric-piano-04-the-rhodes-pickup|Electric piano 04]], [[t-037-keyboard-wide-differentiable-fit|T-037]], [[t-036-differentiable-fit-on-real-notes|T-036]].

**What:** Fit bars (a second fundamental mode only where the recording shows one), hammer pulses, pickup maps, damped rates and the passive network, first per note, then smooth over the keys with per-key deviations. Tine amplitude and pickup width trade off exactly: fix one by measurement or by a stated convention. Answer the questions at the end of [[electric-piano-12-fitting-to-recordings|Electric piano 12]] that concern the Rhodes. Export a model with its licence and attribution.

**Done when:** Errors on held-out notes, velocities and chords are reported per register beside those of the published-values model; measured, fitted and assumed parameters are listed apart; the model loads in Rust with golden parity.

## The fit (2026-12-26)

`training/src/epiano/BarFit.jl` explains the levels of harmonics 1 to 10 of **all 65 strokes at once**: one rest position and one decay per key, one swing and one volume per stroke, and **one equaliser for the whole set**, a curve over the absolute frequency. That last point is new against [[e-015-note-analysis-bars-and-pickups|E-015]], where every note had gains of its own and only five notes determined anything: harmonic 4 of one key and harmonic 2 of the octave above must now agree. The median error is 1.2 dB over 8106 levels; nine tenths lie within 9 dB (the rest: values near a harmonic's zero, and weak ones where noise was removed).

**What the recordings tell, and what they do not.** At small swings a gain that rises evenly with frequency cannot be told from smaller swings: without a limit the fit went to an equaliser of 160 dB. A quadratic penalty therefore holds its gain down. That is an assumption, and so is the penalty's weight against levels that are not independent of each other. The result was refitted with a scale of 3, 6 and 12 dB (6 is the model's; it is no limit, the curve reaches 22 dB):

| | F1 | B1 | E2 | A2 | D3 | G3 | B3 | D4 | F4 | B4 | E5 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Rest position (widths) | 0.96 | 1.14 | 0.51 | 0.43 | 0.29 | 0.70 | 0.58 | 0.66 | 0.58 | 0.68 | 0.54 |
| Swing of the loudest stroke | 4.80 | 3.10 | 2.01 | 1.36 | 0.96 | 0.55 | 0.43 | 0.55 | 0.20 | 0.14 | 0.11 |
| … over the three assumptions | 4.79–4.81 | 3.10–3.12 | 2.00–2.01 | 1.36–1.41 | 0.95–1.07 | 0.52–0.81 | 0.42–0.47 | 0.43–0.55 | 0.20–0.34 | 0.14–0.30 | 0.06–0.40 |

- **Up to D3 the swing is told, up to B4 the rest position.** From G3 to D4 the swing is uncertain by a quarter to a half, from F4 up it is the assumption's. Above E5 not even the best fit is certain: holding a value there sometimes led to a slightly better one. All only in widths of the bell.
- **The equaliser** comes out about 10 dB down from 100 to 400 Hz and, with 6 dB, 20 dB up around 1.5 to 2 kHz: the "treble boost and low-mid scoop" of the set's README. An error in the bell's shape would show up in it too. Bells with exponents 1 and 2.5 fit about as well as 1.5, so **the shape stays open**.
- **Decay** is longer than in the first model up to B4 (E♭4: about 17 s against 9.3 s, [SH11], a different instrument), and shorter at C7 (1.7 s against 2.6 s).

**Other modes** (`other_modes`: all lines of a window by least squares, each with its own phase; lines that two modes share do not count):

- **A line at 1.71 (B1) falling to 1.41 (B4) times the fundamental**, on nine keys. At the hardest strike it swings 15 to 38 dB below the fundamental (E2: 51), and it is gone in 1.9 s at B1 and 0.12 s at B4. A clamped bar has no such mode; [PM17b] ascribes inharmonic partials to the tone bar, which would fit, but nothing here proves it. In soft strokes it is weaker still.
- **The tine's second mode at 7.15 to 7.42 times**, from A2 to E5 (at G3 no line stood clear), as beam theory has it with a tip mass of about 0.27 bar masses. The masses read from the manual's tine lengths fall to almost none in the treble ([[electric-piano-21-what-the-sources-contain|page 21]]); that does not show here. At B1 and E2 most of its lines fall on those of the first line, so its values there are weak evidence. It swings some 50 to 80 dB below the fundamental and lasts 0.5 to 3 s. From B4 up a single line carries it, and its level depends on the assumed equaliser by 10 dB and more.
- The third mode was not looked for with success; F1 gave no clear lines.

## Unseen strokes and keys

Median error of a stroke in dB, averaged over the strokes. The whole model, with its smoothing and its velocity law, was made anew from the seen strokes each time, by the rules of the model file. Each model has the equaliser that suits it best on the seen strokes.

| | Swing and volume free: fitted | published | Swing from the velocity, volume free: fitted | published |
| --- | --- | --- | --- | --- |
| **Unseen strokes**, F1–A2 | 2.1 | 5.6 | 3.2 | 7.0 |
| D3–F4 | 1.5 | 8.6 | 2.6 | 9.2 |
| B4–C7 | 1.1 | 8.3 | 1.3 | 8.3 |
| all | **1.5** | **7.6** | **2.4** | **8.2** |
| **Unseen keys**, F1–A2 | 4.0 | 6.6 | 5.9 | 6.9 |
| D3–F4 | 3.4 | 8.7 | 4.8 | 9.5 |
| B4–C7 | 5.2 | 8.6 | 4.7 | 8.5 |
| all | **4.1** | **8.0** | **5.1** | **8.4** |

- *Unseen strokes*: one layer of every key left out in turn. *Unseen keys*: rest and decay read between the neighbours. Neighbouring keys are voiced differently, so this is much worse, and it is what the model does on the 58 keys nobody recorded.
- The velocities are the middles of the ranges to which the sampler's author gave the strokes, not measured ones; for the softest range (1–47) that is a guess.
- **Rendered sound** of the finished model against all strokes, which were in the fit (`e016_clips.jl`; harmonics 1 to 5, first two seconds, through each model's equaliser): 3.2 dB, the first model (its version of 2026-12-26) 5.5.
- The same instrument serves for fit and test. Another Rhodes would differ by its voicing alone.
- **Chords cannot be tested:** the set holds single notes only.

## The model

`models/electric-piano/tine-piano-fitted/2026-12-27/`, **CC BY 4.0** (J. Learman), built by `FittedPianos.jl`; Rust follows its golden vectors to $4.1\cdot10^{-5}$ of the peak. Its `[[values]]` list every figure as fitted, sourced, derived or estimate:

- **Fitted:** decay, rest position (to B4), swing (to D4), the law impulse ∝ velocity^1.48 (from the velocities the sampler's author chose, not from hammer speeds), both other modes (straight lines over the keys for level and decay).
- **Still estimated:** swing above D4 (it continues the lower keys' line), hammer contact times (as in the first model since its version of 2026-12-26, see below), damper, the levels between keys (the files are normalised; each key is as loud as in the first model), the third mode (beam theory).
- **Not in it:** the recordings' equaliser. It belongs to the recording, so the model sounds darker than jRhodes3d.

**In the product since 2026-12-27** (the maintainer wanted both Tine Pianos): built in as *Warm Tine Piano*, beside the one from published values, now *Bright Tine Piano* and still the default. Each has a factory preset of its name that brings its model ([[e-013-choose-the-instrument|E-013]]). The names follow a measurement of both: at velocity 120 the centre of the spectrum in the first 50 ms is at 660 Hz against 280 Hz at C4, 980 against 530 Hz at C5; between 0.1 and 2.9 s C4 falls by 15 dB against 9 dB. In the lowest octave both are alike, and at C7 the warm one fades faster. The model was first called `tine-piano-jrhodes3d` (2026-12-26); in the product no maker's name may appear ([[spec-006-electric-pianos|Spec 006]], *Names*), so it was exported again as `tine-piano-fitted`, equal but for rounding. Its attribution is in the app's details, `NOTICE` and the packages.

**To play it:** `instruments-standalone --instrument electric-piano --preset warm-tine-piano`, or choose it under *Models* (plugin, app and web remote) or under *Presets* (plugin).

**Licence note.** The set's `LICENSE` file says CC BY 4.0 since 2026-11-22; a comment in its older `.sfz` files still says share-alike. The `LICENSE` file is the later and explicit one.

**Found on the way: very soft notes in the top octaves of both built-in pianos, as they were then.** The estimated contact lasted longer the softer the strike. At about 1.5 periods of the note a half-sine pulse leaves the undamped fundamental without any swing, so at E7 the Tine Piano nearly vanished around velocity 28, and somewhat softer notes were louder again; from C5 up some velocity showed it, below 10 up to E6. The Reed Piano did the same. The fitted model keeps the contact under 0.3 periods at the hardest strike and has no such place (tested for every key and velocity). The built-in ones have the same limit since their versions of 2026-12-26 ([[e-009-bar-pickup-reference-model|E-009]]).

## Questions of page 12, for the Rhodes

- *How many modes?* At least the fundamental, the line at 1.4–1.7 and the tine's second mode.
- *Is a one-dimensional pickup map enough?* Not refuted: typical errors are 1 to 2 dB, but a free swing and volume per stroke hide much. The shape of the bell remains open.
- *Is a tine–tonebar pair near the fundamental visible?* No: one decay per key suffices. The tone bar may show in the line at 1.4–1.7 instead.
- *Coupled hammer?* Not told by this fit: it starts 0.1 s after the strike.

**Review.** One other model family (Codex, gpt-6.2-sol): eight findings, all accepted. The two weighty ones: the two families of lines were measured one by one though they overlap, and the treble's soft strikes (above). The others: the comparison did not follow the model file's own rules and never tested the velocity, the rendered comparison pooled values unevenly, some claims went too far, single strokes without data could crash the fit, a source was missing. The recheck found five smaller ones, fixed as well. **A second family has not reviewed it.**

**Open:** listening; the bell's shape; pitch that depends on the swing in the bass ([[electric-piano-15-parameters-and-sources|page 15]]), which the model lacks; the attack in the time domain (contact time); a second reviewing family.
