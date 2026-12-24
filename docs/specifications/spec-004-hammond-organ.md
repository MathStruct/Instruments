---
title: "Spec 004 — A console tonewheel organ with its Leslie, modelled stage by stage"
---
# Spec 004 — A console tonewheel organ with its Leslie, modelled stage by stage

> [!info] Status
> Written 2026-12-23 at the maintainer's request to start the Hammond before the piano is finished, on a branch of its own. The answers below are working defaults, not yet confirmed one by one; requirements found on the way are added here.

## Goal

The **Tonewheel Organ**, an instrument in the *Instruments* plugin and app whose sound comes only from a model of its mechanism and circuits, as explained in the [[hammond-organ-00-overview|Hammond organ series]]. No samples.

## Answers to the series' questions

| | Question ([[hammond-organ-00-overview\|page 00]]) | Default |
| --- | --- | --- |
| 1 | Which instrument? | Console B-3/C-3: 91 wheels, two 61-key manuals, 25 pedals. Spinets only if asked for |
| 2 | Leslie? | Built in, can be switched off (then the dry console output) |
| 3 | Data? | None yet. Documented constants and marked estimates, replaced by measurements in [[h-004-measured-parameters\|H-004]] |
| 4 | How much circuit? | Vibrato line as a circuit from the start (it is cheap, see below); valves behavioural |
| 5 | Clean or old? | Nearly clean by default, one *age* control (leakage first) |
| 6 | Raspberry Pi 3? | The whole instrument on one core is the aim; not measured |

## Requirements

1. **Wheels, not voices:** 91 oscillators with the gears' exact frequency ratios, running all the time; octaves stay phase-locked. Keys only switch them.
2. **Busbar network:** a shared wheel does not double, chords give way ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]).
3. **Click by switching:** no added click sample. The key's speed sets how far apart the contacts touch and how they bounce, never the level (bounce added 2026-12-23, after the measurements on [[hammond-organ-05-key-contacts-and-key-click|page 05]]).
4. **Percussion** with a single trigger, one envelope for the manual, and the 1′ drawbar silent.
5. **Vibrato** V1–V3 and C1–C3, per manual; the pedals follow the lower manual (corrected 2026-12-23 from the service manual, [[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]).
6. **Overdrive** after the mix, so that chords intermodulate; aliases below −50 dB for the highest wheel driven hard at 48 kHz.
7. **Leslie:** two rotors with their own speeds and ramps, stop, slow and fast; two microphones with adjustable distance and spread.
8. **Real time:** no allocation, lock or I/O after construction; bit-identical output for any block slicing; 22.05 to 192 kHz.
9. **Provenance:** every constant is marked documented, measured by others or estimated.
10. **Open to experiments** (added 2026-12-23): the values that differ between organs or are estimated can be changed by the player; the defaults are the model's ([[h-008-settings-to-experiment|H-008]]).

## Out of scope for now

Room reverb ([[t-121-reverb-crate|T-121]]), editor, spinet models, circuit-level valves.
