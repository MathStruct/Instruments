---
title: "Piano 09 — Dampers, pedals and sympathetic resonance: the piano as one body"
---
# Piano 09 — Dampers, pedals and sympathetic resonance: the piano as one body

> [!tip] Builds on
> [[piano-06-bridge-and-soundboard|06 Bridge]], [[piano-07-unisons-and-coupled-strings|07 Unisons]]. Next: [[piano-10-mechanical-noises|10 Mechanical noises]].

## Dampers and note-off

Each note (except the top ~1.5–2 octaves, whose strings decay quickly anyway) has a felt **damper** resting on its strings. Pressing the key lifts it; releasing the key drops it back.

- **Release** is not instant silence: the felt needs some tens to hundreds of milliseconds to absorb the vibration, high partials go first, and bass strings, being heavy, take longest. Dampers are less effective on low wound strings, so released bass notes "ring out" audibly.
- The undamped top notes keep sounding after release and respond to everything else that's played.
- **Model:** on release, cross-fade each partial's decay rate from its free value to a much larger damped value over a few milliseconds, with partial- and key-dependent damped rates; add a small release noise ([[piano-10-mechanical-noises|page 10]]).

## The sustain pedal

The right pedal lifts **all** dampers. Every string on the piano is then free to vibrate, and the bridge couples them ([[piano-06-bridge-and-soundboard|page 06]]): whenever a played note has a partial close to a partial of another string, that string is set ringing. This **sympathetic resonance** produces the halo of a pedalled chord and is clearly audible even on a single note — the difference between "note with pedal" and "note without pedal" is a good test of a model. Pressing the pedal also produces a soft noise and, on a real piano, excites the strings slightly as the damper felts leave them.

**Half-pedalling**: pianists use intermediate pedal positions where the dampers touch lightly; this damps high partials more than low ones.

**Built ([[t-010-pedals|T-010]]):** CC64 is the pedal's travel; inside a half-pedal zone (default 35–65 % of the travel, two parameters) a released key's decay blends linearly from its damped to its free rate. The zone is a placeholder: no recording we may ship shows half-pedalling, and the blend is the same for all partials, because T-039 found the damped rates independent of frequency. The damped rates themselves are about three times slower than on two other recorded pianos ([[t-127-damper-motion-and-release-velocity|T-127]]).

## The other pedals

- **Una corda** (left pedal, grand piano): shifts the whole action sideways so the hammer hits **two of three** strings (on older instruments one) and with a less compacted part of the felt. Softer and duller; the unstruck string is excited only through the bridge, which changes the two-stage decay ([[piano-07-unisons-and-coupled-strings|page 07]]).
- **Sostenuto** (middle pedal): keeps up only the dampers of keys that were down when it was pressed.

**Built ([[t-010-pedals|T-010]]):** the sostenuto catches the keys held at the moment it goes down (not the dampers the sustain pedal holds up). Until the model has physical strings (T-058), the soft pedal is measured, not mechanical: a strike with it down is played at the velocity whose level is *Soft pedal depth* lower (default 3 dB), so it also has that softer strike's duller timbre; ringing notes are unchanged.
- On uprights the left pedal moves the hammers closer to the strings instead (shorter throw, softer).

## Duplex scaling

The string sections beyond the speaking length (between bridge and hitch pins, and on some pianos specially tuned *duplex* or *aliquot* lengths) are free to vibrate too. Excited through the bridge, they add a faint high shimmer in the treble. In the Salamander recordings a few fixed lines between 1.7 and 2.2 kHz ring on after any treble note, 30 to 56 dB below it ([[t-131-duplex-scale-and-pitch-glide|T-131]]); no model has them.

## Modelling sympathetic resonance

| Approach | How | Cost |
| --- | --- | --- |
| **Full coupling** | all ~230 strings coupled through a modal bridge/soundboard | far too expensive at full detail |
| **Resonator bank** (practical) | for each undamped string keep only its lowest few partials as resonators, all fed by the summed bridge signal and all summed into the output | modest: a few hundred resonators, only while the pedal is down |
| **Approximate reverb-like** | a feedback network tuned to the string frequencies | cheapest, least exact |

**Plan:** the engine already keeps one state per key ([[piano-13-real-time-implementation|Piano 13]]); with the pedal down, the bridge signal drives the low partials of all undamped keys directly, so a sympathetically excited key that is then struck continues from that state. Dampers switch each key's partials between free and damped decay, or blend them while the pedal is half down (T-010).

**Built ([[t-056-sympathetic-resonance|T-056]]):** sample-by-sample passive resistive bridge on `ModeState` coupling the `prompt` partials 1–16 below 4 kHz of every undamped or partly damped key ($w_k < 1$, weight $1 - w_k$: sustain, half-pedal, silent-key holds, sostenuto, and the undamped treble F#6–C8). Coupling strength is derived from Salamander's fitted radiation loss $\max(\sigma_{\text{prompt}} - \sigma_{\text{slow}}, 0)$ with default fraction $\eta_0 = 0.25$ at *Sympathetic resonance* = 100 % (parameter 17, 0–200 %, smoothed on the audio thread); self-terms are subtracted so an isolated key keeps its measured decay.
