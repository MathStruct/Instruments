---
title: "Pipe organ 00 — How a pipe organ makes sound, and the order in which we model it"
---
# Pipe organ 00 — How a pipe organ makes sound, and the order in which we model it

> [!important] What this series is for
> The fourth physical instrument ([[roadmap|Roadmap]], [[spec-005-pipe-organ|Spec 005]]) is a **pipe organ made by physical modelling**, explained the way the [[piano-00-overview|piano series]] explains the piano: each page one mechanism, its physics, what it does to the sound, and how to compute it, starting with the simplest model that makes a tone. The pages build on each other; read them in order. Where the piano series already explains something (delay lines, fractional delays, fitting, the real-time rules), these pages link to it instead of repeating it.

> [!info] What is decided and built
> The pages were written before the organ and weigh options. The decisions are in [[spec-005-pipe-organ|Spec 005]]; where a page and the spec differ, the spec holds.

## How the organ differs from the piano

A piano string is struck once and then **decays freely**: a linear resonator with an impulse. An organ pipe is **blown**: as long as the key is held, a steady stream of air keeps it sounding, and the pipe **oscillates by itself**: a nonlinear feedback loop between an air jet (or a reed) and the air column settles into a stable periodic tone, a *limit cycle*. That changes almost everything:

| | Piano | Pipe organ |
| --- | --- | --- |
| Excitation | one strike, then free decay | continuous wind, **self-sustained** oscillation |
| Nonlinearity | small (hammer felt, tension modulation) | **essential**: without it there is no tone |
| Player's control | hammer speed per note | none over the loudness (only on/off, and the pallet's speed in a mechanical action) |
| Partials | inharmonic, each with its own decay | **exactly harmonic** in steady state (the oscillation locks them) |
| Character lives in | decays, beating, soundboard | the **attack** ("speech"), the steady spectrum, breath noise, wind |
| Sounding units | 88 keys of 1–3 strings | thousands of pipes: one per key **per stop** |
| Room | not part of the instrument | built and voiced **for** its room |

## The chain from key to ear

```text
                blower ──▶ reservoir ──▶ wind trunk ──▶ wind chest ◀── stop action (slider opens a rank)
                                                         │
key ──▶ action ──▶ pallet (valve) opens the note's channel
                                                         │
                         pipe foot ──▶ flue: jet ──▶ labium ◀──▶ air column (pipe body) ──▶ mouth + open end radiate
                                   └▶ reed: tongue ◀──▶ shallot ◀──▶ resonator ──▶ bell radiates
                                                         │
                                         other pipes, case, swell box ──▶ room ──▶ ear / mic
```

1. A **blower** fills a **reservoir** (a weighted or sprung bellows) that holds the wind at a nearly constant pressure, typically 50–100 mm water column (0.5–1 kPa); the **wind trunk** carries it to the **wind chest**.
2. Drawing a **stop** opens one **rank** of pipes (one pipe per key) to the chest. Pressing a **key** opens the note's **pallet**, a valve that lets wind into the channel under all pipes of that note.
3. Wind enters the **pipe foot** through the toe hole. In a **flue pipe** it leaves through a narrow slit as a flat **jet** that blows across the **mouth** onto a sharp edge, the **labium**. In a **reed pipe** it sets a brass **tongue** beating against a **shallot**.
4. The **air column** in the pipe body (or the reed's resonator) is the resonator: it sets the pitch of a flue pipe and colours the reed's tone. Jet or reed and air column drive each other into a **self-sustained oscillation**.
5. Sound leaves through the **mouth** and the **open end** (two sources), from pipes spread over metres of chest, inside a **case**, sometimes inside a **swell box** with shutters.
6. The **room** — usually a large, reverberant church — is where the organ's sound is completed.

## The series

| Page | Adds | Why it matters |
| --- | --- | --- |
| [[pipe-organ-01-the-air-column\|01 The air column]] | open and stopped pipes, end corrections, scale | where pitch and the basic spectrum come from |
| [[pipe-organ-02-the-pipe-as-a-waveguide\|02 The pipe as a waveguide]] | bore as delay lines, end reflections, conical bores | the cheapest exact simulation of 01 |
| [[pipe-organ-03-losses-and-radiation\|03 Losses and radiation]] | wall losses, radiation impedance, the Q of a pipe | how strongly the resonator holds each harmonic |
| [[pipe-organ-04-the-flue-jet-and-labium\|04 The flue: jet and labium]] | jet drive, phase condition, the nonlinearity | how a flue pipe oscillates at all |
| [[pipe-organ-05-speech-attack-noise-voicing\|05 Speech: attack, noise and voicing]] | onset, chiff, breath noise, voicing parameters | what an organist hears first |
| [[pipe-organ-06-the-reed-pipe\|06 The reed pipe]] | beating reed, shallot, resonators | trumpets, oboes, krummhorns |
| [[pipe-organ-07-ranks-stops-and-scaling\|07 Ranks, stops and scaling]] | stop families, footage, mixtures, scaling, tuning | from one pipe to an instrument |
| [[pipe-organ-08-the-wind-system\|08 The wind system]] | reservoir, trunk, chest, pallet, wind sag, tremulant | the organ "breathes" |
| [[pipe-organ-09-coupled-pipes\|09 Coupled pipes]] | synchronisation, celestes, chest coupling | pipes are not independent |
| [[pipe-organ-10-action-swell-and-noises\|10 Action, swell and noises]] | pallet profile, release, swell box, mechanical noises | control and realism around the pipe |
| [[pipe-organ-11-placement-radiation-and-room\|11 Placement, radiation and room]] | two sources per pipe, pipe layout, case, church | the spatial organ, and what belongs to it |
| [[pipe-organ-12-fitting-to-recordings\|12 Fitting to recordings]] | data, per-pipe analysis, fitting a self-oscillator | turning recordings into parameters |
| [[pipe-organ-13-real-time-implementation\|13 Real-time implementation]] | numerical method, pipe states, nonlinearity at audio rate | from equations to a CLAP plugin |
| [[pipe-organ-14-computational-cost\|14 Computational cost]] | where the effort lies, savings, quality levels | a full organ on a desktop, a small one on a Raspberry Pi |

## Units and symbols used throughout

| Symbol | Meaning | Typical value |
| --- | --- | --- |
| $c$ | speed of sound in air, $\approx 331.3 + 0.606\,\vartheta$ m/s at $\vartheta$ °C | 343 m/s at 20 °C |
| $\rho$ | density of air | 1.2 kg/m³ |
| $L$ | length of the pipe body (mouth to top) | 8′ C (C2, 65.4 Hz): ≈ 2.4 m |
| $a$, $D$ | radius and diameter of the pipe | 8′ C principal: $D \approx$ 155 mm (Töpfer's normal scale) |
| $p_w$ | wind pressure in the chest (mm water column: 1 mm ≈ 9.81 Pa) | 80 mm ≈ 785 Pa |
| $U$ | jet velocity at the flue exit, $\sqrt{2 p_w/\rho}$ (pressure loss in the foot ignored) | ≈ 36 m/s at 785 Pa |
| $h$ | flue (windway) thickness | 0.3–1 mm |
| $W$ | cut-up: distance from flue exit to labium edge | 2–15 mm |
| $f_s$ | sample rate | 48 kHz |

**Footage.** Organ pitches are named by the nominal length of an open pipe at the lowest key, C2 (manuals) or C1 (pedal): **8′** sounds at written pitch, **4′** an octave higher, **16′** an octave lower, **2⅔′** a twelfth higher ([[pipe-organ-07-ranks-stops-and-scaling|page 07]]). A foot is 0.305 m; the 8′ name rounds the real ≈ 2.4–2.5 m.

## Questions for the organ spec

Answered in [[spec-005-pipe-organ|Spec 005]]: a generic organ, no recordings, physical from the start, a room that can be switched off. Question 5 is [[o-010-timing-on-the-raspberry-pi-3|O-010]].

1. **Which organ?** One historical style (north German baroque, French symphonic, English romantic) or a generic two-manual-and-pedal disposition. It decides the stop list, the wind pressure, the temperament and the action ([[pipe-organ-07-ranks-stops-and-scaling|07]], [[pipe-organ-10-action-swell-and-noises|10]]).
2. **Which data?** Organ recordings with a licence that allows fitting and redistributing parameters ([[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]); see [[pipe-organ-12-fitting-to-recordings|page 12]].
3. **Measured first, physical later?** The piano shipped a measured model before the physical one; the organ's analogue would be a measured steady spectrum with a modelled attack before the self-oscillating pipe ([[pipe-organ-13-real-time-implementation|page 13]], *Stages*).
4. **Room or no room?** For the piano the reverb is the user's choice ([[piano-11-radiation-and-room|Piano 11]]); an organ without its room sounds wrong ([[pipe-organ-11-placement-radiation-and-room|page 11]]).
5. **How many pipes on the Raspberry Pi?** [[pipe-organ-14-computational-cost|Page 14]].

## Literature

- N. H. Fletcher, T. D. Rossing, *The Physics of Musical Instruments*, ch. 8 (pipes and horns), 16 (flue instruments), 17 (pipe organs), 13 (reeds).
- N. H. Fletcher, "Sound production by organ flue pipes", JASA 60 (1976); "Jet-drive mechanism in organ pipes", JASA 60 (1976).
- J. W. Coltman, "Jet drive mechanisms in edge tones and organ pipes", JASA 60 (1976).
- M.-P. Verge, A. Hirschberg, R. Caussé, "Sound production in recorderlike instruments II: a simulation model", JASA 101 (1997).
- B. Fabre, A. Hirschberg, A. P. J. Wijnands, "Vortex shedding in steady oscillation of a flue organ pipe", Acustica 82 (1996).
- B. Fabre, J. Gilbert, A. Hirschberg, X. Pelorson, "Aeroacoustics of musical instruments", Annu. Rev. Fluid Mech. 44 (2012).
- A. W. Nolle, T. L. Finch, "Starting transients of flue organ pipes in relation to pressure rise time", JASA 91 (1992).
- M. Castellengo, "Acoustical analysis of initial transients in flute-like instruments", Acta Acustica 85 (1999).
- H. Levine, J. Schwinger, "On the radiation of sound from an unflanged circular pipe", Phys. Rev. 73 (1948).
- J. Abel, S. Bergweiler, R. Gerhard-Multhaupt, "Synchronization of organ pipes: experimental observations and modeling", JASA 119 (2006).
- J. O. Smith, *Physical Audio Signal Processing* (online, CCRMA) — waveguides, the bore, reeds and jets as nonlinear junctions.
- V. Välimäki, J. Pakarinen, C. Erkut, M. Karjalainen, "Discrete-time modelling of musical instruments", Rep. Prog. Phys. 69 (2006).
- J. Angster, A. Miklós and co-workers (Fraunhofer IBP): measurements of flue pipe scaling, voicing and wind systems.
