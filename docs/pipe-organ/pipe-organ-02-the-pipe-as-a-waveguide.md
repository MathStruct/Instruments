---
title: "Pipe organ 02 — The pipe as a waveguide: delay lines, end reflections, conical bores"
---
# Pipe organ 02 — The pipe as a waveguide: delay lines, end reflections, conical bores

> [!tip] Builds on
> [[pipe-organ-01-the-air-column|01 The air column]] and [[piano-02-digital-waveguide|Piano 02]] (delay lines, the fractional delay). Next: [[pipe-organ-03-losses-and-radiation|03 Losses and radiation]].

## The bore as two delay lines

The air column's two travelling pressure waves become two delay lines exactly as the string's waves do on [[piano-02-digital-waveguide|Piano 02]]: $M = L_\text{eff} f_s / c$ samples each, the loop $N = 2M$ samples long. For the 8′ C at 48 kHz, $N = 48000/65.4 \approx 734$ samples; for the top pipe of an 8′ rank on a 61-note manual (C7, 2093 Hz) $N \approx 23$, and a 2′ rank's top pipe two octaves higher has $N \approx 6$: the fractional delay described there is essential.

What differs from the string is the reflection at each end:

```text
             p⁺ ──▶ z^-M ──▶─┐
  mouth  R_m                   R_t  top (open: −1·lowpass, stopped: +1)
             p⁻ ◀── z^-M ◀───┘
```

| End | Reflection of pressure $R$ | In the loop |
| --- | --- | --- |
| ideal closed | $+1$ | no change |
| ideal open | $-1$ | inversion |
| real open end | $-R(\omega)$, $\lvert R \rvert$ falls from 1 as $ka$ grows; phase gives the end correction | a low-order **lowpass**, plus a little delay |
| mouth | like an open end with a larger correction, **and** the place where the jet drives the column | the **junction** with the excitation (page 04) |

An open–open loop has two inversions (they cancel): period $N$, all harmonics. An open–closed loop has one: the wave must travel the loop twice to return upright, so the period is $2N$ and only odd harmonics survive — the stopped pipe of page 01, for free.

## Impedance: where the source sits decides the resonances

What the exciter "sees" at its end of the pipe is the **input impedance** $Z_\text{in}(\omega) = P/Q$ (pressure over volume flow). It has peaks and dips at alternate frequencies, and **which** of them the instrument plays on depends on the kind of source:

- A **flue** pipe is driven by the jet at the **mouth**, an open end. The jet acts like a **flow source** in parallel with the mouth's opening; the pipe sounds where the mouth sees an **impedance minimum** (admittance maximum).
- A **reed** is a **pressure-controlled valve** at a **closed** end; the pipe sounds near **impedance maxima**.

For a cylinder the two series happen to coincide with "open pipe" and "stopped pipe" above. Writing the model as a waveguide with a **junction at the source** keeps this straight without computing $Z_\text{in}$ explicitly: the exciter reads the incoming wave from the line, computes its flow or pressure, and writes the outgoing wave back ([[pipe-organ-04-the-flue-jet-and-labium|04]], [[pipe-organ-06-the-reed-pipe|06]]).

## Conical bores

Reed resonators are often **conical** (Trumpet, Posaune, Oboe), sometimes cylindrical (Krummhorn, Clarinet), sometimes very short (Regal, Vox humana). In a cone the waves are **spherical**: pressure falls as $1/r$ along the bore. The wave equation for $r\,p$ is again the 1-D one, so a cone is still two delay lines, with two differences:

- A **complete** cone closed at the apex has the resonances of an **open** pipe of the same length (all harmonics), although the narrow end is closed. That is why a conical reed pipe has all harmonics and a cylindrical one (Krummhorn) mostly odd ones.
- A **truncated** cone (every real resonator: the shallot end is not a point) needs a one-pole **junction filter** at the truncation (Smith, *Physical Audio Signal Processing*, "conical acoustic tubes"; the scattering at a change of taper). It is cheap, but must be designed carefully: it can be unstable on its own and only the full loop is stable.

Flared bells and tapered flue pipes (Spitzflöte, Gemshorn: conical, narrowing to the top) are approximated by a few cylindrical or conical sections joined by **scattering junctions**: at each change of cross-section a fraction of the wave is reflected, $k = (S_1 - S_2)/(S_1 + S_2)$.

## What we have now

A lossless bore computed exactly by two delay lines, with the right resonances for open, stopped and conical pipes, and a junction where an exciter will connect. Next: the losses and the radiation that make its resonances finite and its sound audible.
