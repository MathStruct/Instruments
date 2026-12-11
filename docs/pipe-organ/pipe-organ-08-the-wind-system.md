---
title: "Pipe organ 08 — The wind system: reservoir, trunk and chest, wind sag and the tremulant"
---
# Pipe organ 08 — The wind system: reservoir, trunk and chest, wind sag and the tremulant

> [!tip] Builds on
> [[pipe-organ-04-the-flue-jet-and-labium|04]] (the jet's speed comes from the foot pressure), [[pipe-organ-05-speech-attack-noise-voicing|05]] (the attack follows the pressure rise), [[pipe-organ-07-ranks-stops-and-scaling|07]] (ranks and divisions). Next: [[pipe-organ-09-coupled-pipes|09 Coupled pipes]].

So far each pipe was blown at a fixed pressure. In a real organ all pipes of a division hang on **one wind system**, a chain of volumes and ducts whose pressure moves when pipes start and stop. A model that ignores it sounds like a synthesizer; one that includes it "breathes".

## The chain

```text
blower ──▶ regulator valve ──▶ reservoir ──▶ wind trunk ──▶ wind chest ──▶ pallet ──▶ channel ──▶ slider ──▶ toe hole ──▶ pipe foot
           (opens when the      (bellows,     (duct:         (volume)       per key    under all     per rank     per pipe
            plate sinks)         weights or    inertance)                               ranks of
                                 springs)                                               that key
```

- The **blower** supplies more air than the organ can use; the **reservoir** — a bellows whose top plate is loaded by weights or springs — sets the pressure, and a **regulator valve** (curtain or cone valve) admits air when the plate sinks.
- The **wind trunk** is a duct: the air in it has mass.
- In a **slider chest**, each key has a **channel** that runs under all the ranks of its division; the **pallet** at its end opens it. Each rank has a **slider**, a perforated strip that, when the stop is drawn, lines its holes up with the channels and the pipes' toe holes.

Typical pressures: 50–90 mm water column for classical flue work, 100–250 mm for romantic reeds and solo stops, several hundred mm for the loudest high-pressure reeds.

## As an acoustic circuit

At the low frequencies where the wind system moves (below ~50 Hz) it is a lumped network, the acoustic analogue of an electric circuit:

| Element | Physics | Value |
| --- | --- | --- |
| volume $V$ (reservoir, chest, channel, foot) | compliance: pressure rises with stored air | $C = V/(\rho c^2)$ |
| duct of length $l$, area $S$ (trunk, channel) | inertance: the air's mass | $M = \rho l/S$ |
| orifice of area $A$ (pallet, toe hole, regulator) | nonlinear resistance | $\Delta p = \tfrac{\rho}{2}\,\big(Q/(C_d A)\big)^2$ |
| reservoir plate | mass-spring on the volume | plate mass, spring rate, area |
| each sounding pipe | a **load** drawing a jet flow $\propto \sqrt{p_f}$, plus an oscillating part at the pipe's frequency | from the pipe model |

The network has its own **resonances**, typically a few hertz to a few tens of hertz (plate on the air spring, trunk inertance on the chest volume), damped by the orifices.

## Wind sag and "breathing"

When a large chord with many stops is played, the pipes suddenly draw much more air. The pressure in the chest **dips**, the regulator and plate react, and the pressure recovers with a damped oscillation at the network's resonance. Every sounding pipe follows: flue pipes go **slightly flat and softer** during the dip ([[pipe-organ-04-the-flue-jet-and-labium|page 04]]: pitch rises with pressure), reeds change loudness. On a single held note, adding a full chord makes it waver.

- Modern organs with steady regulators and concussion bellows keep this small.
- Many historical organs, and builders following them, want a **flexible wind**: an audible, musical give under heavy chords. It is one of the most characteristic sounds of such instruments and is absent from most sample-based organs, because it is an interaction between pipes, not a property of one pipe.

In the model the wind system is **one small network per division** (a handful of state variables, cheap), and each pipe reads its **foot pressure** from it every sample; each pipe's flow is in turn a load on it. The foot itself, a small volume behind the toe hole, is the low-pass that shapes the attack ([[pipe-organ-05-speech-attack-noise-voicing|page 05]]).

## The tremulant

A **tremulant** is a device in the wind trunk — a valve that periodically vents wind, or a weighted flap that beats — which modulates the pressure at **4–7 Hz**. Every pipe on that wind gets a periodic pressure change, and answers with its own mix of pitch and amplitude modulation: flutes mostly amplitude, reeds and strings differently. Because of that it sounds unlike an output LFO. In the model, the tremulant is an oscillating element **in the wind network**, not an effect on the audio.

## The chest and the pipe's oscillation

The chest and channel also see the pipes' **audio-frequency** pressure fluctuations: each pipe's oscillating flow returns a little pressure into the channel it shares with the other ranks of the same key, and into the chest. That small path is one of the ways pipes influence each other ([[pipe-organ-09-coupled-pipes|page 09]]). The slow part of the wind network (sag, tremulant) could run at a reduced rate; the audio-frequency coupling cannot ([[pipe-organ-13-real-time-implementation|page 13]]).

## What we have now

Pipes that share their wind: chords sag, tremulants modulate, and every pipe's attack follows the real pressure rise in its foot. Next: the other ways pipes couple.
