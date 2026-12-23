---
title: "Electric piano 08 — Preamp, amplifier and speaker: the half of the sound that is electronics"
---
# Electric piano 08 — Preamp, amplifier and speaker: the half of the sound that is electronics

> [!tip] Builds on
> [[electric-piano-04-the-rhodes-pickup|04]] and [[electric-piano-06-the-wurlitzer-pickup|06]] (the pickups), [[hammond-organ-08-preamp-expression-and-overdrive|Hammond organ 08]] (modelling valve and transistor stages). Next: [[electric-piano-09-tremolo-and-stereo-vibrato|09 Tremolo and stereo vibrato]].

An electric piano's pickup signal is never heard directly. It passes through at least one network of resistors, capacitors and inductors, usually through an amplifier and a loudspeaker, and often through an overdriven one. Players and engineers treat that chain as part of the instrument: a Rhodes through a clean DI and the same Rhodes through a cranked guitar amplifier are two different sounds.

## Three typical chains

1. **Rhodes Stage piano: passive.** The harp's pickup network feeds a volume control and a passive tone control, then the instrument cable. The later control, labelled **Bass Boost**, is really a bass cut that is turned down (47 nF against a 10 kΩ volume control); early instruments had a treble cut instead ([[electric-piano-15-parameters-and-sources|page 15]]). There is no amplifier inside. The player chooses one, classically a valve guitar or keyboard amplifier, or a DI box into a mixing console. The pickups' inductance, the tone control, the cable's capacitance and the amplifier's input impedance together set the resonance of [[electric-piano-04-the-rhodes-pickup|page 04]].
2. **Rhodes Suitcase piano: built in.** The same harp feeds a built-in **preamp**, the **stereo vibrato** ([[electric-piano-09-tremolo-and-stereo-vibrato|page 09]]), a stereo **power amplifier** (80 W, later 2 × 50 W; the first, 50 W design was mono) and a cabinet, by common account with four 12-inch speakers, on which the piano stands.
3. **Wurlitzer 200A: built in.** The pickup plate feeds a two-transistor **preamp** right on the reed bar, whose gain the **tremolo** modulates, then a small **power amplifier** and **two small speakers** in the case facing the player; the auxiliary output is taken before the power amplifier, while the earphone jack comes after it, so a recording from the earphone jack contains the power amplifier. At high volume the built-in power amplifier and speakers distort audibly, and that is part of the Wurlitzer sound on many records.

## Modelling the stages

The methods are those of the Hammond's preamp ([[hammond-organ-08-preamp-expression-and-overdrive|Hammond organ 08]]), applied to other circuits:

- **Linear passive networks** (pickup network, tone control, cable, bias network, input high-pass): exact discrete-time equivalents of the schematic, as a state-space system or a wave digital filter, with component values from the service manual and checked by measurement. The volume and tone controls change coefficients, so the coefficient swap of [[t-016-parameter-changes-and-coefficient-swap|T-016]] applies.
- **Amplifiers** (Suitcase preamp and power amplifier, Wurlitzer preamp and power amplifier, the external guitar amplifier). Each can be **behavioural**, a Wiener–Hammerstein chain of linear filter, static nonlinearity and linear filter, fitted to measurements, or **circuit-level**, solving the transistor or valve circuit with the DK method or wave digital filters. Behavioural comes first. Circuit-level models are kept for stages where the bias moves audibly with the signal, such as a class-AB power stage near clipping, or sag in a valve amplifier's supply.
- **Aliasing.** Overdrive creates harmonics: use ADAA on static nonlinearities, or oversample the nonlinear stages 2–4×, as in [[hammond-organ-08-preamp-expression-and-overdrive|Hammond organ 08]].

## Speakers and cabinets

A loudspeaker in its cabinet is, to a first approximation, a **linear filter**: a measured impulse response or a fitted low-order model, different for every microphone position. Small speakers driven hard, like the Wurlitzer's, add their own distortion and compression. That is a small static nonlinearity before the impulse response, to be included only if measurements show it. The Suitcase's cabinet is stereo, and the vibrato pans between the sides, so its model has two outputs ([[electric-piano-10-di-microphones-and-the-acoustic-sound|page 10]]).

## Which chains to include

Question 3 of [[electric-piano-00-overview|page 00]]. The pickup signal (the "DI") is the instrument and is always available. The likely set of built-in models:

| Chain | Instrument | Why |
| --- | --- | --- |
| DI: pickups + passive network, no amplifier | Rhodes Stage, Wurlitzer line out | the clean reference, and for users with their own amp |
| Suitcase: preamp, vibrato, amplifier, 4×12″ | Rhodes | the stereo Rhodes sound |
| 200A built-in: preamp, tremolo, amplifier, speakers | Wurlitzer | the Wurlitzer sound as most people know it |
| One external valve amplifier | Rhodes Stage | the overdriven stage Rhodes; possibly reused from a later guitar-amp model, not built specially |

All of it is deterministic, so Julia and Rust can be compared sample by sample, with tolerances per stage ([[electric-piano-13-real-time-implementation|page 13]]).

## What we have now

The full signal path of each instrument as it was built: pickup network, preamp, power amplifier and speaker, linear where the circuit is linear and with fitted or circuit-level nonlinearities where it is driven. Next, the built-in modulation effects.
