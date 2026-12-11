---
title: "Pipe organ 05 — Speech: the attack, the breath noise and what voicing changes"
---
# Pipe organ 05 — Speech: the attack, the breath noise and what voicing changes

> [!tip] Builds on
> [[pipe-organ-04-the-flue-jet-and-labium|04 The flue]]. Next: [[pipe-organ-06-the-reed-pipe|06 The reed pipe]]. The piano's counterpart, the sound around the tone: [[piano-10-mechanical-noises|Piano 10]].

The steady tone of a flue pipe is a periodic waveform. Much of what makes a rank recognisable — and an organ sound like a real instrument rather than an additive synthesizer — is the **speech** (how the tone starts) and the **noise** that never leaves it. Organ builders spend most of their **voicing** time on exactly these.

## The attack

When the pallet opens, the pressure in the pipe foot does not jump: it rises over a few to some tens of milliseconds, set by the pallet's opening speed ([[pipe-organ-10-action-swell-and-noises|page 10]]), the channel, and the foot's volume behind the **toe hole** (a small reservoir behind an orifice: a low-pass on the pressure). During that rise:

1. **The first puff** of flow into the mouth excites all resonances of the pipe at once, briefly at their own, slightly inharmonic frequencies ([[pipe-organ-01-the-air-column|page 01]]).
2. **The jet is slow at first.** With $U$ still low, the jet delay is long and the loop's phase favours a **higher** resonance: many pipes speak first on the octave or twelfth, or with an edge tone, before the fundamental takes over. This short **precursor** is the organ's **chiff**, strongest in small, lightly voiced baroque pipes (Castellengo 1999; Nolle & Finch 1992 show how it depends on the pressure rise time).
3. **Build-up.** The fundamental grows at a rate set by how far the jet's gain exceeds the losses: a few to some tens of **periods** to reach steady state, similar across the compass. In **time** that is very different: treble pipes speak within a few milliseconds, 16′ pipes need of the order of a hundred, which organists feel as the bass "speaking late".
4. **Locking.** As the nonlinearity saturates, the harmonics lock to the fundamental and the spectrum settles. A slight pitch rise during the attack (the pressure still rising, [[pipe-organ-04-the-flue-jet-and-labium|page 04]]) is common.

A slow pallet (gentle key in a mechanical action) gives a softer start with less precursor; a fast one a sharper chiff. In the model the attack is **not a separate envelope**: it emerges from the foot pressure's rise driving the self-oscillating pipe — provided the foot and pallet dynamics are modelled ([[pipe-organ-08-the-wind-system|page 08]]).

## Breath noise

The jet is turbulent: its fluctuations act as a broadband noise source at the mouth. Part of the noise is radiated directly (the "air" in the sound, a few tens of dB below the harmonics, strongest in flutes), part is **filtered by the pipe's resonances** and appears as narrow noise bands around the harmonics. The noise also slightly jitters the amplitude and phase of the harmonics: the steady tone is periodic only on average.

**Model:** a noise term added to the jet deflection $\eta$ (or to $Q_j$), scaled with the jet speed (turbulence noise grows strongly with $U$) and low-pass shaped; the pipe's resonances then shape it automatically, because it enters the loop at the right place. A small part added directly at the output covers the directly radiated hiss. Levels are fitted between the harmonics of the recorded steady tone ([[pipe-organ-12-fitting-to-recordings|page 12]]).

## Voicing: what the builder adjusts, and what it is in the model

Voicing sets each pipe so that it speaks promptly, at the right loudness and colour, and evenly across the rank. The tools, and the parameter each one moves:

| Voicing tool | What it changes physically | Model parameter |
| --- | --- | --- |
| **Toe hole** (opened or closed in) | pressure in the foot → jet speed → loudness and speed of speech | foot pressure $p_f$, foot time constant |
| **Flue width** | jet thickness and flow | $h$, $b$, jet flow $2bHU$ |
| **Cut-up** (mouth height) | jet delay; low cut-up = bright and prone to overblow, high = dull and slow | $W$, so $\tau$ |
| **Languid height, upper lip in/out** | where the jet meets the edge | offset $y_0$ (even harmonics, promptness) |
| **Nicks** (small notches in the languid's edge) | break up large jet structures: less chiff and edge tone, smoother, slightly slower speech; more noise in some styles | precursor strength, noise level (not in the 1-D model: fitted) |
| **Ears, beards, rollers** at the mouth | stabilise the jet in narrow pipes, allow a low cut-up without overblowing | wider stable range of $fW/U$ (fitted) |
| **Tuning** (slide, scroll, cone, stopper) | effective length | $L_\text{eff}$, pipe frequency |

A well-voiced rank is **even**: neighbouring pipes have similar loudness, colour and speech. In the model these parameters are therefore smooth curves over the compass, with small per-pipe deviations — the same structure as the piano's per-key curves ([[piano-12-fitting-to-recordings|Piano 12]], step 2).

## Release

When the pallet closes, the foot pressure falls, the jet slows and stops driving, and the pipe rings down with its resonances' $Q$ ([[pipe-organ-03-losses-and-radiation|page 03]]); low pipes may drop slightly in pitch on the way. The release is short compared with the room's reverberation, but on a dry recording or in fast playing it is audible.

## What we have now

A flue pipe that speaks, breathes and dies away like a real one, with its character controlled by a handful of voicing parameters. Next: the other family of organ pipes, the reeds.
