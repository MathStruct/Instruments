---
title: "Spec 005 — A small pipe organ whose pipes sound by themselves"
---
# Spec 005 — A small pipe organ whose pipes sound by themselves

> [!info] Status
> Written from the maintainer's decisions (2026-12-23). First version built (O-002 to O-006); it has not been compared with recordings of real pipes, and its independent review is pending.

## Decisions (maintainer, 2026-12-23)

1. **Method:** physical from the start. Flue and reed pipes oscillate by themselves, with parameters from published physics and pipe scaling. No recordings, so the model file is MIT ([[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]).
2. **Organ:** small and generic, two manuals and pedal, equal temperament by default, with the Raspberry Pi 3 as the target.
3. **Order:** built before the piano is finished, in a crate of its own. The piano's sound stays bit-identical. The general event rework ([[t-123-events-for-the-next-instruments|T-123]]) and engine structure ([[t-122-engine-structure-before-new-kinds|T-122]]) stay open.
4. **Room:** built in, on by default, can be switched off.
5. **Tasks of the organ** are numbered **O-001, O-002, …** ([[backlog-organ-pipes|Organ pipes]]).

These answer the questions of [[pipe-organ-00-overview|Pipe organ 00]].

## Disposition

| Division | MIDI channel | Compass | Stops |
| --- | --- | --- | --- |
| Great | 1, and every channel but 2 and 3 | C2–G6, 56 keys | Principal 8′, Gedackt 8′, Octave 4′, Quint 2⅔′, Superoctave 2′, Mixture III, Trumpet 8′ |
| Swell (enclosed) | 2 | C2–G6, 56 keys | Flute 8′, Salicional 8′, Voix céleste 8′, Flute 4′, Oboe 8′ |
| Pedal | 3 | C2–F4 as written, 30 keys | Subbass 16′, Octave bass 8′, Posaune 16′ |

Couplers: Swell to Great, Great to Pedal, Swell to Pedal. 15 stops, 17 ranks, 874 pipes. The controls are in `crates/pipe-organ/src/params.rs`.

## Where the numbers come from

Every constant in `training/src/organ/PipeOrgan.jl` is marked as one of these:

| Kind | Examples |
| --- | --- |
| **Published** law or value | wall losses, radiation at an open end, end corrections, jet wave speed 0.4 of the jet's, jet profile, jet drive, vortex loss, Töpfer's normal scale, mouth width ¼ of the circumference |
| **Estimate** of the right order, not measured | flue width, reed tongue opening, width and damping, resonator radii, swell box attenuation, trunk and chest dynamics, reverberation times |
| **Voicing**, chosen from the computed spectrum and speech time | cut-up (jet travel in periods), growth rate, labium offset, edge blur, breath noise, level per stop |

No parameter was fitted to a recording.

## Requirements

1. No allocation, lock or I/O on the audio thread. The output does not depend on the host's block size.
2. Every pipe within 1 cent of its target at host rates of 44.1, 48, 88.2, 96, 176.4 and 192 kHz, and every stop within 3 cents when retuned between 415 and 466 Hz. Loudness within 1 dB at every rate from 32 to 384 kHz.
3. Drawing or cancelling a stop or coupler acts on keys already held.
4. Loudness does not depend on key velocity. The *Touch* control lets a slow key open its valve more slowly.
5. MIDI controller 11 moves the swell box on any channel unless the player has mapped it to something else.
6. Rust matches the Julia reference through golden vectors.

## Known weaknesses

- **Slow bass speech.** Computed time to 70 % of the final amplitude: Principal 8′ 0.36 s at C2, Subbass 16′ 0.79 s at its lowest key. In periods, principals and strings agree with published averages; the open flutes and the lowest Subbass pipe are 1.5 to 2 times slower than the mean for flutes ([[o007-pipe-speech|comparison]]).
- **Principals and Salicional too hollow in the bass:** their even harmonics are far weaker than the odd ones, which published descriptions exclude for principals, and the Principals' upper harmonics are stronger than in the one measured spectrum found ([[o007-pipe-speech|comparison]]). Not judged by ear yet.
- **Treble pitch follows the wind strongly:** 10 % more pressure raises the highest principals by up to 12 cents.
- At rates that are no multiple of 44.1 or 48 kHz (32, 64, 384 kHz), pipes sounding above about 3 kHz are up to 5 cents off; the others stay within about 0.5 cent.
- Pipes do not influence each other except through the wind ([[pipe-organ-09-coupled-pipes|Pipe organ 09]]), and there is no action noise.

## Acceptance

Built: requirements 1–6 have tests. Open: independent review by two model families, listening by the maintainer, comparison with single real pipes (O-007), timing on the Pi 3 ([[o-010-timing-on-the-raspberry-pi-3|O-010]]), a DAW and a real MIDI keyboard.
