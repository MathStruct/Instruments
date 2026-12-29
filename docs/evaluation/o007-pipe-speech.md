---
title: "O-007 — How the pipes speak and sound, against published figures"
---
# O-007 — How the pipes speak and sound, against published figures

**Date:** 2026-12-24 · **Model:** `small-organ` 2026-12-23 · **Status:** speech time and spectra compared with published figures; no recording used, no voicing changed

## Question

[[spec-005-pipe-organ|Spec 005]] lists the slow bass as a suspected fault. Is it one?

## Published figures

J. S. Keeler, "The attack transients of some organ pipes", IEEE Trans. Audio Electroacoust. 20 (1972) 378–391, analysed almost 200 pipes of 33 ranks. [Castellengo 1999](https://www.lam.jussieu.fr/Membres/Castellengo/publications/1999a1-Flute%20transients%20Analysis.pdf) (Acustica 85, 387–400) reports its means in periods of the pipe's pitch: flutes 25 to 30, diapasons 50, strings more than 40.

Read at first hand on 2026-12-24: Castellengo. Keeler only through her; she adds that he gave neither the origin of the sounds nor the recording conditions. How he defined the end of the attack is still unknown.

**Builders differ widely.** Colin Pykett ([The Tonal Structure of Organ Principals](https://www.colinpykett.org.uk/principals1.htm)) gives about 15 periods for Silbermann's principals and typically 35 for Cavaillé-Coll's, and [about 50 for strings](https://www.colinpykett.org.uk/tonal-structure-of-organ-strings.htm). Castellengo also finds no simple relation between how fast the pressure rises in the foot and how long the attack lasts.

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
- **The open flutes and the lowest Subbass pipe are slower than the mean for flutes**, by about 1.5 to 2 times. The lowest Subbass pipe needs 1.6 s to 90 %. With principals between 15 and 50 periods depending on the builder, this is unusual rather than proven wrong. The ear has to decide.
- **Principals above about 3 kHz** need 60 to 73 periods, more than the ranks below them. That is still under 25 ms.
- **Reeds** speak in fewer periods the lower they are. There is nothing to compare this with yet.

Nothing was retuned. The means have no stated definition or spread, and matching them would be a fit to a test bound.

## Steady spectra

Model: `o002_pipe_organ.jl report`, sound outside the pipe, dB below the strongest harmonic. Measured: Pykett's Open Diapason ([his Figure 2](https://www.colinpykett.org.uk/principals1.htm)), read off a bar chart to about 1 dB. Its pitch, builder and microphone position are not given.

| Harmonic | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Open Diapason, measured | 0 | −14 | −15 | −25 | −31 | −39 | −34 | −42 | −41 | −48 |
| Model Principal 8′, C2 | 0 | −14 | −2 | −23 | −5 | −14 | −12 | −24 | −11 | −16 |
| Model Principal 8′, C4 | 0 | −6 | −4 | −16 | −9 | −8 | −21 | −18 | −30 | −14 |
| Model Principal 8′, C6 | 0 | −4 | −9 | −15 | −18 | −10 | −25 | −25 | −20 | −27 |

- **Principals: likely fault.** Pykett states that a principal shows no systematic separation of odd and even harmonics. In the model the third and fifth stand 9 to 21 dB above their even neighbours in the bass, which is the mark of a stopped pipe or a flute. The upper harmonics are also much stronger than in the one measured pipe (the fifth by 13 to 26 dB).
- **The second harmonic of the Principals is plausible.** Published values run from 9 to 15 dB below the fundamental (Schnitger) to 6 dB above it (Silbermann). The model runs from 14 dB below at C2 to 3 dB below at the top.
- **Flute 8′:** Pykett describes weaker even harmonics than odd ones. The model does that up to C3. From C4 its second harmonic is the stronger one.
- **Salicional 8′: same fault as the Principals.** Pykett shows the first four harmonics of a keen string rising steadily. The model's second and fourth are holes, 9 to 17 dB below their neighbours at C2.
- **Reeds** fall slowly at first and then faster in Pykett's description. The Trumpet falls most steeply at the start and flattens higher up. No numbers were found.

**Cause to look for:** the even harmonics come from the labium's offset against the jet (`offset` in `VOICES`), in half-widths of the jet. A first guess, not tested: in the bass the offset does too little, and the jet's edge (`edge`, `rolloff`) blurs too little. Both are voicing values nobody has judged by ear.

## Next

1. The maintainer's ear: Principal 8′ and Salicional 8′ in the lowest two octaves (hollow, like a clarinet?), then Flute 8′ and Subbass 16′, played detached. `cargo run --release -p instruments-pipe-organ --example listen -- single DIR` writes these four stops, dry, one file each.
2. If confirmed, revoice the Principals and strings for even harmonics by the published physics of the offset, not to this one chart, and compare with a second measured pipe.
3. More measured spectra with pitch and conditions. Pykett's article on flutes and his Figures 2 to 4 on strings could not be read: his site now asks for a check that automated visitors do not pass, which was respected. Opened in a browser, they may answer the questions on flutes, strings and reeds.

No recordings were used. Freesound and Wikimedia Commons hold a few short organ recordings but no chromatic ranks. The free sample sets for GrandOrgue state different licences, one of them non-commercial.
