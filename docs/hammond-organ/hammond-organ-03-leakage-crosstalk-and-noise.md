---
title: "Hammond organ 03 — Leakage, crosstalk and noise: the dirt a clean additive organ lacks"
---
# Hammond organ 03 — Leakage, crosstalk and noise: the dirt a clean additive organ lacks

> [!tip] Builds on
> [[hammond-organ-02-the-tonewheel-and-its-pickup|02 The tonewheel and its pickup]]. Next: [[hammond-organ-04-drawbars-busbars-and-the-mix|04 Drawbars, busbars and the mix]].

Play one key with one drawbar on a real Hammond and the sound is not one sine: quiet, unrelated pitches sit underneath it, a faint hum and hiss behind it. A digital organ without them sounds sterile, which is why every serious tonewheel emulation models **leakage**. This page adds it.

## Where leakage comes from

A wheel's signal travels from its pickup through the generator's filter section and a long run of wiring to the key contacts ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]). On the way, other wheels' signals couple in:

- **Magnetic crosstalk between pickups.** The two wheels of a compartment ([[hammond-organ-01-the-tonewheel-generator|page 01]]) and neighbouring compartments sit centimetres apart; each pickup sees a little of the neighbouring wheel's flux variation.
- **Capacitive and inductive coupling in the wiring** — the filter section, the terminal strips, the cable harness to the manuals — between wires carrying different wheels.
- **The filters themselves** ([[hammond-organ-02-the-tonewheel-and-its-pickup|page 02]]): a leaked signal on a filtered wheel's wire is shaped by that wheel's resonance, so on the upper wheels mainly the leaks near its own pitch get through; on the unfiltered low wheels, leaks from much higher wheels can be heard.

The levels are low — typically **−35 to −60 dB** against the wheel's own tone in the literature, varying with the wheel, the instrument and its age — but they are always present whenever a key is down, and they are not harmonics of the note. Because each leaked component is another wheel's frequency, it beats slowly against the note's own drawbar harmonics where they fall close.

## As a model

Since every wheel is a running oscillator, each **wheel output** $\tilde e_i$ (what reaches the contacts) is the wheel's own signal plus small, fixed contributions from a few others:

$$
\tilde e_i(t) = e_i(t) + \sum_{j \in \mathcal{N}(i)} \lambda_{ij}\, e_j(t - \tau_{ij}) ,
$$

with $\mathcal N(i)$ the handful of wheels that leak into $i$ (compartment partner, neighbouring compartments, wheels on the same terminal strip) and $\lambda_{ij}$ a small gain. Because $e_j$ is periodic at a fixed frequency, the delay $\tau_{ij}$ and any filtering reduce to a **gain and phase per leak**: no filter runs at audio rate. The matrix $\Lambda = (\lambda_{ij})$ is sparse and fixed per instrument; its pattern follows the generator's layout, its values come from measurement ([[hammond-organ-12-fitting-to-recordings|page 12]]).

**Which wheels.** In a public-domain recording of one M-100 note (wheels 49, 68 and 77, line output), the leaks are the nearest wheels **a fifth up and down**: ten of the twelve expected ones sound, the median 53 dB below the wheel they accompany, while semitone neighbours are at −70 dB or missing. The likely reason is that the generator's compartments follow each other in fifths; the service manual's text does not give their order. Chords on a second M-100 mostly agree. The engine uses the compartment partner and these four neighbours.

Leakage happens **before** the keys: when two keys use the same wheel, they share its leakage too. That is why it is modelled per wheel, not per note, and it costs the same whether one key or twenty are held ([[hammond-organ-14-computational-cost|page 14]]).

## Noise and hum

- **Hum.** Mains-frequency hum and its harmonics (60, 120, 180 Hz …) enter through the power supply and the motor's field; on a well-kept instrument far below the music, on a neglected one audible in quiet passages. A few fixed sinusoids, locked to the mains just like the wheels.
- **Generator noise.** A faint broadband hiss from the preamp valves ([[hammond-organ-08-preamp-expression-and-overdrive|page 08]]), present whether keys are down or not; the expression pedal scales the music more than the hiss.
- **Mechanical noise.** The generator and motor are audible acoustically as a soft whir near the instrument; a recording from microphones on the Leslie usually does not pick it up. A recorded loop at most.
- **Contact crackle.** Dirty contacts make noise only while they are switching or carrying signal: part of [[hammond-organ-05-key-contacts-and-key-click|page 05]].

## How much dirt?

Leakage, hum and crackle are the most **instrument-specific** part of a Hammond: a freshly restored organ is nearly clean, an old one in a club is not, and players choose between them. The model should therefore expose one or two macro controls (leakage level, noise level) that scale the fitted matrix and sources, and the spec decides the default ([[hammond-organ-00-overview|page 00]], question 5; [[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]).

## What we have now

Wheel outputs that carry a little of their neighbours and a little hum, as they reach the key contacts. Next: how the keys and drawbars combine them into a tone.
