---
title: "Pipe organ 09 — Coupled pipes: synchronisation, beats and the chorus of many pipes"
---
# Pipe organ 09 — Coupled pipes: synchronisation, beats and the chorus of many pipes

> [!tip] Builds on
> [[pipe-organ-04-the-flue-jet-and-labium|04 The flue]] (a self-sustained oscillator), [[pipe-organ-08-the-wind-system|08 The wind system]] (the shared chest). The piano's counterpart: [[piano-07-unisons-and-coupled-strings|Piano 07]] and [[piano-09-dampers-pedals-sympathetic|Piano 09]]. Next: [[pipe-organ-10-action-swell-and-noises|10 Action, swell and noises]].

## Self-sustained oscillators synchronise

Two piano strings of a unison are **passive** resonators: coupled through the bridge they beat and exchange energy, but each keeps decaying ([[piano-07-unisons-and-coupled-strings|Piano 07]]). Two organ pipes are **self-sustained oscillators**, and coupled self-sustained oscillators can do something passive ones cannot: **lock to one common frequency**. Organ builders call it *Mitnahme* ("pulling along"). Abel, Bergweiler & Gerhard-Multhaupt (2006) measured it on two pipes side by side and modelled it as two coupled self-oscillators:

- If the two pipes' own frequencies differ by **less than a locking range** (proportional to the coupling strength), both sound at **one frequency** between them, with a fixed phase difference. No beats.
- Near the edge of the range they lock intermittently: irregular beats.
- Further apart they **beat**, at a rate somewhat lower than the plain difference of their frequencies (each pulls the other).
- Whether the locked pair sounds in phase or in antiphase changes the radiated sum: two strongly coupled pipes can even **weaken each other**.

For the organ this explains why a **celeste** ([[pipe-organ-07-ranks-stops-and-scaling|page 07]]) has to be tuned far enough from its partner to escape the locking range, why two similar ranks drawn together do not simply add their levels, and why pipes of nearly the same pitch are not placed side by side on the chest.

## The paths of coupling

| Path | How | Strength |
| --- | --- | --- |
| **Acoustic near field** | the sound from one pipe's mouth pushes on the neighbour's jet | strongest for neighbouring pipes with close pitch; falls fast with distance |
| **Shared channel** | all ranks of one key stand on one channel; each pipe's oscillating flow modulates the channel pressure ([[pipe-organ-08-the-wind-system\|page 08]]) | couples the pipes of **one key** (unison, octave, mutation ranks) |
| **Shared chest and reservoir** | the slow pressure variations (sag, tremulant) | couples **all** pipes, but at low frequencies only: it modulates, it does not lock |
| **Silent pipes** | pipes of undrawn stops are still open resonators near the sounding ones | weak sympathetic resonance; probably negligible |

The second path suggests **octave and mutation locking** (1:2, 1:3 frequency ratios) between ranks of the same key; synchronisation theory allows it, but how strong it is in organs needs measurement before the model relies on it.

## The chorus of many pipes

A full organ chord sounds rich partly because it is made of **many slightly mistuned oscillators**: real pipes sit a few cents off their nominal pitch, and pipes of different ranks on the same key beat slowly against each other or lock, depending on how close they are. A model in which every rank is tuned exactly to the same pitch, or in which ranks are copies of each other, sounds static. So every pipe keeps its **own small detuning** (fitted or drawn from a measured spread, [[pipe-organ-12-fitting-to-recordings|page 12]]), and the coupling decides which pairs beat and which lock.

## In the model

- **Channel and chest coupling** come for free if the wind network of page 08 runs at audio rate for the channel: each pipe draws its flow from the channel pressure and feeds its oscillating flow back.
- **Near-field coupling** is a sparse matrix: each pipe receives a small, delayed fraction of the mouth flow (or radiated pressure) of its few neighbours on the chest, added to its jet's input. The neighbours follow from the pipe layout ([[pipe-organ-11-placement-radiation-and-room|page 11]]); the coupling constants are fitted, or set by ear.
- Without any coupling the pipes still work; coupling is a later stage, worth it for celestes, duplicated ranks and the plenum ([[pipe-organ-13-real-time-implementation|page 13]], *Stages*).

## What we have now

Pipes that interact: they lock or beat, depending on their tuning and placement, and the organ's chorus comes from many slightly different pipes. Next: the controls around the pipes and the noises they make.
