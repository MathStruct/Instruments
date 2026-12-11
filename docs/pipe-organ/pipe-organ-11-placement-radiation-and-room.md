---
title: "Pipe organ 11 — Placement, radiation and room: the spatial organ, and what belongs to it"
---
# Pipe organ 11 — Placement, radiation and room: the spatial organ, and what belongs to it

> [!tip] Builds on
> [[pipe-organ-03-losses-and-radiation|03 Radiation]], [[pipe-organ-07-ranks-stops-and-scaling|07 Ranks]]. The piano's counterpart: [[piano-11-radiation-and-room|Piano 11]]. Next: [[pipe-organ-12-fitting-to-recordings|12 Fitting to recordings]].

## Two sources per pipe

An open flue pipe radiates from **two** openings, the mouth and the top, separated by about the pipe's length. For an open pipe's harmonic $n$ the volume flows out of the two ends are **in phase for odd $n$** (the fundamental "breathes" in and out of both ends together) and **in antiphase for even $n$**. Each harmonic therefore has its own **directivity**: a pattern of lobes and nulls that depends on the length in wavelengths and on where the listener stands, and the two ends radiate different spectra (the mouth, with its large end correction, is the duller source). A **stopped** pipe radiates from the mouth only; a **reed** pipe from the top of its resonator.

**Model:** two outputs per open flue pipe (mouth and top, each through its own radiation filter, [[pipe-organ-03-losses-and-radiation|page 03]]), one for stopped and reed pipes; each output reaches each virtual microphone with its own delay and gain.

## Where the pipes stand

Unlike the piano's single soundboard, an organ's sound comes from **thousands of points spread over metres**:

- On a chest the pipes of a rank are usually not in chromatic order: commonly the **C side** (C, D, E, …) stands on one half and the **C♯ side** on the other, the largest pipes at the outside or in the middle. A chromatic scale therefore jumps left and right.
- **Divisions stand in different places**: the Great in the main case, the Positive often in a separate case behind the organist's back (*Rückpositiv*), the Pedal in towers at the sides or behind, the Swell inside its box ([[pipe-organ-10-action-swell-and-noises|page 10]]).
- The **façade** (*prospect*) pipes, usually principals, stand in the open, the rest behind them.
- The **case** reflects, blends and projects; a pipe deep inside a case reaches the listener more indirectly than a façade pipe.

**Model:** a position per pipe (derived from a layout per rank: which side, which order, which height), giving per-pipe delays and gains to each virtual microphone. With two to four microphones that is cheap — a few delay taps per pipe — and it gives the organ its natural, wide stereo image without any panning rules. The layout also defines the **neighbours** for near-field coupling ([[pipe-organ-09-coupled-pipes|page 09]]).

## The room belongs to the organ — but how much of it?

An organ is built and **voiced in its room**: the voicer adjusts each pipe on site, listening in the nave, with 3–8 s of reverberation. Pipes that sound balanced there sound different dry. For the piano the decision was clear: the reverb is not part of the instrument ([[piano-11-radiation-and-room|Piano 11]]). For the organ the spec has to choose ([[pipe-organ-00-overview|page 00]], question 4):

| Option | What it gives | What it costs |
| --- | --- | --- |
| **Dry**, reverb is the user's choice (as the piano) | full control; the user's reverb plugin | a dry organ needs a good long reverb to sound right; voicing must then be fitted to dry-like data |
| **Early reflections only** (case, gallery, nearby walls) | depth and blend without a fixed room | a small, short convolution or a few taps per division |
| **Full room** (a long impulse response per division and microphone) | the organ as heard in its church | long convolutions (several seconds, several channels): CPU and memory; licences of measured responses |

## The room in recordings

Most organ recordings are **reverberant**. Two consequences for fitting ([[pipe-organ-12-fitting-to-recordings|page 12]]):

- A steady pipe tone is a set of harmonics, and a reverberant room's transfer function **fluctuates by many decibels between nearby frequencies**. Each harmonic of each pipe is therefore multiplied by an almost random room gain: the measured spectrum of one pipe is the pipe's spectrum times the room at that pipe's harmonics. Smoothing over neighbouring pipes and fitting curves per rank ([[pipe-organ-07-ranks-stops-and-scaling|page 07]]) separates the two only on average.
- The **release** of a pipe is hidden under the room's decay; the pipe's own $Q$ can only be read from close or dry recordings.

## What we have now

A pipe that radiates from one or two places, an organ whose pipes stand in a layout, virtual microphones that hear them with their own delays, and the room as an explicit choice. Next: where the numbers come from.
