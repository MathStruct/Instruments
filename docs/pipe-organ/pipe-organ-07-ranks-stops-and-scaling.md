---
title: "Pipe organ 07 — Ranks, stops and scaling: from one pipe to an instrument"
---
# Pipe organ 07 — Ranks, stops and scaling: from one pipe to an instrument

> [!tip] Builds on
> [[pipe-organ-01-the-air-column|01]]–[[pipe-organ-06-the-reed-pipe|06]] (one pipe). Next: [[pipe-organ-08-the-wind-system|08 The wind system]].

## Ranks, stops, divisions

- A **rank** is a set of pipes of one kind, **one pipe per key**: a manual of 56–61 keys (C2–G6 or C2–C7) needs 56–61 pipes per rank, the pedal (C1–F3 or G3) 30–32.
- A **stop** is the control that switches a rank (or several, for a mixture) on: drawing it opens the rank's **slider** in the wind chest ([[pipe-organ-08-the-wind-system|page 08]]).
- A **division** is one manual (or the pedal) with its own chest and stops: Great (*Hauptwerk*), Swell (*Schwellwerk*, in a box with shutters), Positive or Choir, Pedal. **Couplers** let one keyboard play another division's pipes.
- The **disposition** is the organ's stop list. A medium church organ has 20–40 stops and 1,000–2,500 pipes; the largest have tens of thousands.

In the model, the sounding unit is the **pipe** (rank × key), and the player's controls are keys, stops and couplers. Which disposition to build is the organ spec's first question ([[pipe-organ-00-overview|page 00]]).

## Footage, mutations and mixtures: the original additive synthesizer

Each rank sounds at a fixed interval above or below the key, named by the length of its lowest open pipe ([[pipe-organ-00-overview|page 00]], *Footage*):

| Footage | Sounds | Harmonic of 8′ | Typical name |
| --- | --- | --- | --- |
| 16′ | octave below | ½ | Bourdon, Subbass, Principal 16′ |
| 8′ | unison | 1 | Principal, Gedackt, Trumpet |
| 4′ | octave | 2 | Octave, Flute 4′ |
| 2⅔′ | twelfth | 3 | Quint, Nasard |
| 2′ | two octaves | 4 | Superoctave, Doublette |
| 1⅗′ | seventeenth | 5 | Terz, Tierce |
| 1⅓′ | nineteenth | 6 | Larigot, Quinte |
| 1′ | three octaves | 8 | Sifflöte |

Ranks that sound a **non-octave** harmonic are **mutations**; organists combine them with unison ranks to build new timbres from harmonics — additive synthesis, centuries before electronics. Mutations are tuned to be beatless against their unison ranks, i.e. close to the exact harmonic ratio.

A **mixture** is one stop with several ranks (III–VI) of high octaves and fifths per key, the crown of the principal chorus (*plenum*). Its pipes would become impossibly small in the treble, so each rank **breaks back** an octave or a fifth at fixed keys (*repetition*): towards the top a mixture adds weight in the unison region rather than brightness. The break points are part of the disposition. A **cornet** is a mixture without breaks (8′ 4′ 2⅔′ 2′ 1⅗′), a solo colour.

A **celeste** (*Voix céleste*, *Unda maris*) is a rank deliberately tuned a few cents sharp or flat of another, so the two **beat** at one to a few hertz: a shimmer ([[pipe-organ-09-coupled-pipes|page 09]] on why the two do not simply lock together).

## Stop families

| Family | Pipes | Scale | Sound |
| --- | --- | --- | --- |
| **Principals** (diapasons) | open metal flues | medium | the organ's core: full, singing |
| **Flutes** | open, stopped or half-stopped, metal or wood | wide | soft, few harmonics; stopped flutes hollow |
| **Strings** | open, narrow, often with beards | narrow | thin, rich in harmonics, slow speech |
| **Reeds** | beating reeds with resonators | — | [[pipe-organ-06-the-reed-pipe\|page 06]] |

Wooden pipes are square in section; for the plane waves below cut-off ([[pipe-organ-01-the-air-column|page 01]]) only the cross-section area and perimeter matter (wall losses: perimeter/area), so they need no new physics, only different constants.

## Scaling across the compass

If all pipes of a rank were copies of the lowest one scaled by length, the treble pipes would be very narrow and thin-toned. Builders therefore let the **diameter shrink more slowly than the length**. **Töpfer's normal scale** (19th century, still the reference) halves the diameter on the **17th pipe** (16 semitones up), while the length halves every octave (12 semitones); its 8′ C has $D \approx 155$ mm. Real ranks deviate from it in a smooth, deliberate way (wider in the treble for flutes, narrower for strings), described by the **scale offset** in semitones against normal scale.

The mouth is scaled too: its **width** is a fraction of the circumference (about ¼ for principals, less for strings, more for flutes) and the **cut-up** a fraction of the mouth's width, adjusted to the wind pressure ([[pipe-organ-04-the-flue-jet-and-labium|page 04]]). The model's per-pipe geometry is therefore a handful of smooth curves per rank — scale, mouth width, cut-up, offset, toe — plus small per-pipe deviations from voicing. That is a strong prior for fitting ([[pipe-organ-12-fitting-to-recordings|page 12]]).

## Tuning and temperament

Every pipe is tuned once, by the organ's tuner, to a **temperament**: equal temperament, or a historical one (meantone, Werckmeister, Kirnberger, Vallotti) in which some keys are pure and others harsh. Historical organs also have their own **pitch standard** (a′ between about 415 and 465 Hz). Real pipes sit within a few cents of the target and stay there for months, except the reeds ([[pipe-organ-06-the-reed-pipe|page 06]]).

In the model every pipe's frequency is a parameter, so the temperament, the pitch standard and microtuning (the piano already speaks MTS-ESP, [[t-049-mts-esp-and-scala|T-049]]) cost nothing at run time — but changing a self-oscillating pipe's pitch means changing its delay lengths smoothly ([[pipe-organ-13-real-time-implementation|page 13]]).

## What we have now

The structure of a whole instrument: pipes grouped into ranks with smooth geometry curves, stops and couplers that choose ranks, and a tuning per pipe. Next: the wind that all of them share.
