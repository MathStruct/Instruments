---
title: "Piano 10 — Mechanical noises: the attack and release beyond the strings"
---
# Piano 10 — Mechanical noises: the attack and release beyond the strings

> [!tip] Builds on
> [[piano-06-bridge-and-soundboard|06 Soundboard]], [[piano-09-dampers-pedals-sympathetic|09 Dampers]]. Next: [[piano-11-radiation-and-room|11 Radiation and room]].

A piano is a machine with about 10,000 parts, and the machine is audible. Listening to a recording with the strings muted would show:

| Noise | Where it comes from | When | Character |
| --- | --- | --- | --- |
| **Key bottom** ("thump") | the key hitting the key bed, transmitted through the case | right after the hammer strike, louder when playing hard | low, dull knock |
| **Hammer knock** | the impact itself shakes the bridge and soundboard directly, not via the string's vibration | at the strike | broadband click; dominates the treble attack, where the string sound is short |
| **Action noise** | felts, pins and the escapement | key down and up | faint clicks |
| **Damper noise** | felt leaving and landing on the string | key down, key up, pedal | soft swish and thud |
| **Pedal noise** | the pedal mechanism and the damper rail lifting all dampers | pedal down and up | low thump plus a faint string "breath" |

They are quiet but perceptually important: a model without them sounds "synthetic" mostly in the **treble attack** and in **repeated notes**.

## Should we model them?

Yes, but not from first principles. A full mechanical model of the action costs a lot and gives little. Two options:

1. **Short noise events through the soundboard model**: each noise is a short excitation burst (synthesised or extracted from recordings), injected at the bridge, so it gets the soundboard's colour ([[piano-06-bridge-and-soundboard|page 06]]) and the room's treatment for free.
2. **Hammer knock from the hammer model**: once the hammer is coupled to the string ([[piano-05-the-hammer|page 05]]), feeding a fraction of the hammer force into the bridge directly reproduces the knock physically.

Their level scales with velocity; their timing follows the key and pedal events.

## What is built (T-063, T-057)

Because [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]] keeps recordings out of the repository, the measured model (format v6, `salamander-c5`) uses **parametric third-octave band noise** fitted in Julia to Salamander Grand Piano V3 (CC BY 4.0) plus physical string excitation:

- **Hammer knock & key bottom** ([[t-063-parametric-attack|T-063]], [[t-065-attack-rises-with-the-contact|T-065]]): 28 third-octave bands (31 Hz–16 kHz, 0–0.5 s) fitted to the struck-note residuals, rising with each note's hammer contact.
- **Key release / action return** ([[t-057-mechanical-noises|T-057]]): 28-band envelopes fitted to onset-aligned `rel1–88.wav` (30 sampled keys, 0–0.25 s, SFZ −37 dB), sharing the attack's RBJ filterbank, scaled by strike velocity and hold-time decay; controlled by *Key release noise* (id 18, 0–200 %).
- **Pedal noise & string breath** ([[t-057-mechanical-noises|T-057]]): pedal-down and pedal-up mechanical thumps fitted to `pedalD1–2.wav` and `pedalU1–2.wav` (0–0.5 s, SFZ −20 / −19 dB) on the shared filterbank, driven by continuous CC 64 hysteresis and speed scaling; plus a **physical string breath** (146 damped low partials excited over a 30 ms Hann rise when the sustain pedal lifts the dampers) so the lingering breath matches the piano's tuning and damps naturally when the pedal rises. Controlled by *Pedal noise* (id 19, 0–200 %).
