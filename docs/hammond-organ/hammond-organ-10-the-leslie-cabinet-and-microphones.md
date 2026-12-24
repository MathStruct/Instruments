---
title: "Hammond organ 10 — The Leslie cabinet and microphones: amplifier, crossover, speed changes, and what is recorded"
---
# Hammond organ 10 — The Leslie cabinet and microphones: amplifier, crossover, speed changes, and what is recorded

> [!tip] Builds on
> [[hammond-organ-08-preamp-expression-and-overdrive|08]] (valve stages), [[hammond-organ-09-the-leslie-rotors|09]] (one rotor). Room and microphones for the piano: [[piano-11-radiation-and-room|Piano 11]]. Next: [[hammond-organ-11-manuals-pedals-models-and-ageing|11 Manuals, pedals, models and ageing]].

Page 09 turned one rotor at a constant speed. A real Leslie is two rotors in a wooden box, fed by a valve power amplifier through a passive crossover, switched by the player between two speeds that take seconds to reach, and heard either in the room or — on almost every record — through two or three close microphones. This page assembles the cabinet.

## The chain inside

```text
organ ──▶ Leslie amplifier (valves, power stage, output transformer)
              │
              ├─▶ crossover high-pass (≈ 800 Hz) ──▶ compression driver ──▶ rotating horn  ──┐
              └─▶ crossover low-pass            ──▶ woofer            ──▶ rotating drum   ──┴─▶ cabinet (upper and lower compartments, louvres)
```

- **The amplifier** is a valve power amplifier (about 40 W in the 122) with an output transformer. Driven hard by the organ's preamp it saturates; with the preamp it is the second half of the Hammond's overdrive ([[hammond-organ-08-preamp-expression-and-overdrive|page 08]], same modelling choices). The power stage's **sag** (the supply voltage dropping under load) compresses loud chords.
- **The crossover** is passive, after the amplifier: its slopes are gentle, so around 800 Hz both rotors play the same band and their different modulations overlap.
- **The drivers** colour each band: the compression driver and horn are peaky and bright; the woofer in the drum and the bass compartment give a boxy, resonant bass. Fixed filters per band, fitted.
- **The cabinet** has its own resonances and leaks; the upper compartment's louvres and the lower compartment's openings are the reflections and paths of page 09.

## Speed changes

The player switches between **slow** (chorale), **fast** (tremolo) and on some models **stop** (brake), with a half-moon switch or a pedal. Each rotor's speed follows its motor through the belt and the rotor's inertia, a first-order (or slightly overshooting) approach to the new speed:

$$
\dot\Omega = \frac{\Omega_\text{target} - \Omega}{T_\text{acc}} \quad\text{(with } T_\text{acc} \ne T_\text{dec}\text{)} ,
$$

with the **horn quick** (about 1 s) and the **drum slow** (several seconds), each with its own acceleration and deceleration constant. The transition — the horn already spinning while the drum still winds up, the two rotations beating — is one of the most played effects of the instrument, and the reason the speeds and constants must be fitted rather than guessed ([[hammond-organ-12-fitting-to-recordings|page 12]]). The rotor angle $\theta$ is the integral of $\Omega$, kept continuous across changes and across blocks; with *stop*, each rotor halts at wherever it is, which changes the static tone.

The exponential form is confirmed by two public-domain recordings of a Leslie starting from rest: 0.02 and 0.04 Hz rms from the fit, over 0 to 5.9 Hz. Its cabinet is not named and its rotor is slower (time constant 8–9 s), so its constants are not used.

## What is recorded: microphones

A Hammond on a record is almost always the Leslie **close-miked**: one or two microphones on the horn compartment (left and right of the cabinet, for stereo) and one on the bass compartment, mixed. What these hear differs from a listener in the room — more Doppler and beam, less room. The model therefore offers **virtual microphones**, as the pipe organ does ([[pipe-organ-11-placement-radiation-and-room|Pipe organ 11]]):

- each microphone is an output point for page 09's paths of both rotors (its own delays, directivity angles and reflections);
- a typical set: horn left, horn right, drum; their angles around the cabinet set the stereo image of the rotation;
- a **room** perspective (a listener a few metres away) adds the room's early reflections and, if the spec wants it, a reverb shared with the other instruments ([[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], a reverb crate).

## Is the Leslie part of the instrument?

Question 2 on [[hammond-organ-00-overview|page 00]]. Arguments for building it in: almost everyone hears a Hammond through one; its speed changes are played from the keyboard; its amplifier's overdrive is part of the organ's. Arguments for making it optional: players with a real Leslie or a favourite rotary plugin want the **dry organ** (preamp output, with or without the console's own speaker); some styles use the Hammond without one. The likely answer is **built in, with a bypass** that sends the preamp's output (optionally through a model of the console's internal speaker) — the spec decides.

## What we have now

The full signal path: tonewheels, keys, percussion, vibrato, preamp, Leslie amplifier, two rotors with their speed changes, a cabinet and microphones. What remains is the instrument around it, and the work of fitting and computing it.
