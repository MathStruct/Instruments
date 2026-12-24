---
title: "Hammond organ 01 — The tonewheel generator: motor, gears and 91 wheels, and the Hammond's own tuning"
---
# Hammond organ 01 — The tonewheel generator: motor, gears and 91 wheels, and the Hammond's own tuning

> [!tip] Builds on
> [[hammond-organ-00-overview|00 Overview]]. Next: [[hammond-organ-02-the-tonewheel-and-its-pickup|02 The tonewheel and its pickup]].

The simplest model of a Hammond is a bank of sine oscillators, one per wheel. This page fixes **which frequencies** that bank has. They come from a motor and twelve gear ratios, not from a tuning table, and the result is a temperament of its own.

## The mechanism

- A **synchronous motor** runs in lock with the mains: at 60 Hz the driving shaft turns at **1200 rpm, 20 rev/s**. A small separate starting motor brings it up to speed (the organist holds *Start*, then switches *Run*); once running, the speed is as steady as the mains frequency.
- The shaft carries **24 driving gears**; each meshes with two driven gears, and each driven gear turns a short shaft in a **compartment** that holds **two tonewheels** with the same gear ratio: 48 compartments, 96 wheel positions. A flexible coupling (springs, felt) between gear and wheel pair filters the gear's jitter.
- There are **12 gear ratios**, one per note name. All C wheels turn at the C ratio, all C♯ wheels at the C♯ ratio, and so on; the octaves come from the **number of teeth**: 2, 4, 8, 16, 32, 64, 128 per wheel, doubling per octave.
- A console generator has **91 sounding wheels**, wheel 1 = C1 (32.7 Hz) to wheel 91 = F♯8 (5.92 kHz); the other five positions hold dummy wheels for mechanical balance.

A wheel's frequency is

$$
f = f_\text{shaft}\; r_k\; T ,
$$

with $f_\text{shaft}$ the shaft speed, $r_k$ the gear ratio of note name $k$ and $T$ the number of teeth.

## The gear ratios and the Hammond's tuning

The twelve ratios as given in the literature (and to be checked against the service manual), with the frequency of the 16-tooth wheel and its distance from equal temperament at A4 = 440 Hz:

| Note | Ratio | $r_k$ | $f$ at $T = 16$ (Hz) | Equal-tempered (Hz) | Deviation (cents) |
| --- | --- | --- | --- | --- | --- |
| C | 85/104 | 0.81731 | 261.54 | 261.63 | −0.58 |
| C♯ | 71/82 | 0.86585 | 277.07 | 277.18 | −0.68 |
| D | 67/73 | 0.91781 | 293.70 | 293.66 | +0.20 |
| D♯ | 105/108 | 0.97222 | 311.11 | 311.13 | −0.09 |
| E | 69/67 | 1.02985 | 329.55 | 329.63 | −0.40 |
| F | 84/77 | 1.09091 | 349.09 | 349.23 | −0.68 |
| F♯ | 74/64 | 1.15625 | 370.00 | 369.99 | +0.03 |
| G | 98/80 | 1.22500 | 392.00 | 392.00 | +0.02 |
| G♯ | 96/74 | 1.29730 | 415.14 | 415.30 | −0.71 |
| A | 88/64 | 1.37500 | 440.00 | 440.00 | 0.00 |
| A♯ | 67/46 | 1.45652 | 466.09 | 466.16 | −0.29 |
| B | 108/70 | 1.54286 | 493.71 | 493.88 | −0.59 |

Two recorded M-100 organs confirm C, C♯, D, F♯, G, G♯, A, A♯ and B to a few millionths ([[hammond-organ-12-fitting-to-recordings|page 12]]). E is also quoted as 103/100, on this page too until 2026-12-23; both organs have 69/67, 145 millionths lower. F and D♯ were hardly or not played in them.

So every note is within **one cent** of equal temperament, and every octave is **exact** (teeth double). Small as they are, these errors are the instrument's: they make two wheels a "fifth" apart beat at a fixed, reproducible rate, the same on every Hammond.

**The top wheels.** Above 128 teeth the wheels would become too fine, so the highest seven wheels (C8–F♯8) have **192 teeth** and run on the gears of the note a fifth below (C8 on the F gear, C♯8 on the F♯ gear, …): $192 = 128 \times \tfrac32$, and a gear ratio a tempered fifth down times $\tfrac32$ lands about **1–2 cents sharp**. The top of the instrument is therefore slightly sharp against the rest — a detail a sine-bank tuned from a table would miss.

**Mains frequency.** Pitch follows the mains: a 1 % low supply makes the whole organ 17 cents flat. Instruments for 50 Hz countries ran with a different motor or gearing; old organs on an unstable supply drift together, as one. In the model the shaft speed is one global parameter (*tune*), and a slow random drift of it is an optional effect.

**Start-up.** Switching *Run* while holding a chord lets the shaft run up from a few rev/s to synchronous speed in a second or two: every wheel glides up together. A rarely used but recognisable effect; also the *stop* ramp when the motor is switched off. Both are a ramp of $f_\text{shaft}$ in the model.

## One oscillator per wheel, not per key

Because the wheels turn all the time, the bank has **91 oscillators for the whole organ**, independent of how many keys are held:

- A wheel's **phase** is a property of the wheel, not of the note. A key that closes onto a wheel joins it wherever it is in its cycle ([[hammond-organ-05-key-contacts-and-key-click|page 05]]).
- Two keys that use the **same wheel** (C3's 8′ and C2's 4′ are both wheel 25) get the **same signal**, perfectly coherent: no beating, no chorus, and not twice the level ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]).
- The relative phases between wheels drift continuously (their frequencies are incommensurate), so the waveform of a held chord slowly changes shape even though nothing changes in the spectrum's magnitudes.

The wheels' initial phases at power-on are arbitrary; a model can start them at random (seeded, for reproducible renders) and then let them run. A wheel is an oscillator with a phase increment $\Delta\phi = 2\pi f/f_s$ per sample; with 91 of them this is the cheapest part of the instrument ([[hammond-organ-14-computational-cost|page 14]]).

## Mechanical imperfections

- **Flutter.** The flexible coupling and the gear mesh let each wheel pair's speed wobble slightly, giving a small, slow frequency modulation per compartment. Usually inaudible on its own; it shows in recordings as a jitter of a fraction of a cent.
- **Eccentricity.** A wheel that is not perfectly centred passes its pickup at a varying distance, so its output is **amplitude-modulated at the wheel's rotation rate** ($f/T$): a 2-tooth wheel 1 at 32.7 Hz rotates at 16.3 Hz. Most audible on the low wheels with few teeth.
- **Shared compartments.** The two wheels on one driven shaft share any speed fluctuation exactly; their pickups sit close together, which matters for leakage ([[hammond-organ-03-leakage-crosstalk-and-noise|page 03]]).

## What we have now

91 sine oscillators at the Hammond's own frequencies, running continuously, with one global speed. That is already recognisable as a "sine organ" once keys switch them on; the next page makes each one sound like a tonewheel rather than a sine.
