---
title: "O-007 — How long the pipes take to speak"
---
# O-007 — How long the pipes take to speak

**Date:** 2026-12-24 · **Model:** `small-organ` 2026-12-23 · **Status:** first comparison; no recording used, no voicing changed

## Question

[[spec-005-pipe-organ|Spec 005]] lists the slow bass as a suspected fault. Is it one?

## Published figures

J. S. Keeler, "The attack transients of some organ pipes", IEEE Trans. Audio Electroacoust. 20 (1972) 378–391, analysed almost 200 pipes of 33 ranks. A later paper by Castellengo ("Acoustical analysis of initial transients in flute like instruments", 1999) reports its averages in periods of the pipe's pitch: flutes about 25 to 30, diapasons about 50, strings more than 40.

**Second-hand.** Neither paper could be opened from the cloud session; the figures come from excerpts in search results. Keeler's definition of the end of the attack, the spread between pipes, the wind pressures and the figure for reeds are unknown here.

## Method

`training/scripts/o007_speech.jl` renders every stop at five keys (C2 to C6, pedal to C4) at 48 kHz in Julia. The valve opens in 10 ms. The envelope is the largest sample of the radiated sound in each period; the table gives the last period below 90 % of the steady level.

| Stop | C2 | C3 | C4 | C5 | C6 | Published average |
| --- | --- | --- | --- | --- | --- | --- |
| Principal 8′ | 52 | 38 | 60 | 43 | 41 | about 50 |
| Salicional 8′ | 52 | 46 | 41 | 35 | 32 | more than 40 |
| Gedackt 8′ | 37 | 35 | 35 | 31 | 29 | 25–30 |
| Flute 8′ | 41 | 44 | 50 | 42 | 48 | 25–30 |
| Subbass 16′ | 52 | 37 | 35 | – | – | 25–30 (as a flute) |
| Trumpet 8′ | 16 | 21 | 27 | 35 | 54 | not found |
| Oboe 8′ | 9 | 12 | 17 | 24 | 39 | not found |
| Posaune 16′ | 11 | 16 | 21 | – | – | not found |

## Reading

- **Principals and strings** agree with the averages. A Principal's C2 needing 0.8 s to 90 % (0.4 s to 70 %) is what about 50 periods at 65 Hz mean, not a fault by this measure.
- **The open flutes and the lowest Subbass pipe look slow**, by about 1.5 to 2 times. The lowest Subbass pipe needs 1.6 s to 90 %.
- **Principals above about 3 kHz** need 60 to 73 periods, more than the ranks below them. That is still under 25 ms.
- **Reeds** speak in fewer periods the lower they are. There is nothing to compare this with yet.

Nothing was retuned. The definition behind the averages is unknown, and matching one second-hand number would be a fit to a test bound.

## Next

1. Read Keeler 1972 for the definition and the norms of all four families, then repeat the table with that definition.
2. If the flutes are still slow, look for the cause in the jet's gain margin and the losses of the open flute and the Subbass (`VOICES` in `PipeOrgan.jl`).
3. The maintainer's ear: Flute 8′ and Subbass 16′ alone, played detached.

Spectra are not compared: no measured harmonic levels with a stated licence and pitch were found. Freesound and Wikimedia Commons hold a few short organ recordings but no chromatic ranks. The free sample sets for GrandOrgue state different licences, one of them non-commercial.
