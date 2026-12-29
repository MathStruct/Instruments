---
title: "Spec 006 — The electric pianos (Tine Piano, Reed Piano, Electric Clavichord)"
---
# Spec 006 — The electric pianos (Tine Piano, Reed Piano, Electric Clavichord)

> [!info] Status: accepted
> Accepted by the maintainer on 2026-12-24 with all recommendations and the names below ([[e-004-electric-piano-spec|E-004]]). It is orientation for a first running version, not a complete design. Thresholds and budgets marked *to be confirmed* stay open until they are measured.

## Decisions

| | Question | Decision |
| --- | --- | --- |
| D1 | Which instruments are the references? | Rhodes Mark I Stage 73, Wurlitzer 200A, Clavinet D6 |
| D3 | CP-70/80 here? | No: a variant of the piano (maintainer, 2026-12-24), tasks from [[t-134-electric-grand-sources-and-decisions\|T-134]] |
| D4 | Amplifiers? | The direct signal always; built-in chains that can be bypassed; an external valve amplifier is decided in [[e-021-external-valve-amplifier\|E-021]] |
| D5 | How deep do the circuits go? | Behaviour first; circuit level only where a comparison shows a difference |
| D6 | Voicing, setup and age as controls? | Yes, after the first fits ([[e-024-voicing-setup-and-age\|E-024]]) |
| D7 | First models from published values? | Yes, so that something plays before there is data; fitted ones replace them |
| D8 | Raspberry Pi 3? | All three playable on it at *Low*, to be confirmed by a measurement there: the spikes ran on a desktop only |
| D9 | Sustain pedal on the Clavinet, which has none? | Ignored by default; an option *Hold* that lets keys stay down |
| D10 | Aftertouch as pitch pressure on the Clavinet? | Built in, off by default; its range is unknown on the instrument |
| D11 | All four tone tabs off on the Clavinet? | Silent, as on the instrument, with a hint in the editor |
| D12 | Hum and noise? | Off by default |
| D13 | Where does the data for the Wurlitzer and the Clavinet come from? | **Changed on 2026-12-24:** only from what is freely available; the maintainer cannot record. Published values for both ([[e-005-values-from-published-sources\|E-005]]); for the Wurlitzer also a partial fit to a small free set ([[e-017-fit-the-wurlitzer\|E-017]]) |

## Goal

Two instruments in the one plugin and app ([[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]]), whose first models are purely physical, without samples (other kinds stay possible, [[adr-0010-interchangeable-model-kinds|ADR-0010]]):

- ***Electric Piano***, with the **Tine Piano** (after the Rhodes) and the **Reed Piano** (after the Wurlitzer) as its models: struck bars, each with a nonlinear pickup.
- ***Electric Clavichord*** (after the Clavinet): struck strings whose sounding length the key makes, with two linear pickups.

How they work is explained in the series [[electric-piano-00-overview|Electric piano 00–19]].

## Names

Rhodes, Wurlitzer and Clavinet are names of other makers' products. As for the Tonewheel Organ, the product uses plain descriptions of the kind of instrument:

| Real instrument | Name in the product | Planned code name |
| --- | --- | --- |
| Rhodes | **Tine Piano**, a model of the *Electric Piano* | `TinePiano` |
| Wurlitzer | **Reed Piano**, a model of the *Electric Piano* | `ReedPiano` |
| Clavinet | **Electric Clavichord**, an instrument of its own | `ElectricClavichord` |

- Since 2026-12-27 there are two Tine Pianos (maintainer): *Bright Tine Piano*, from published values, and *Warm Tine Piano*, fitted to recordings ([[e-016-fit-the-rhodes|E-016]]).
- This holds for product, plugin, instrument and model names, presets, parameter labels, translations, model files, crates and types of the engines, logo and web address. It also rules out nicknames and model names of the originals (*Wurly*, *Clav*, *Stage 73*, *Suitcase*, *200A*, *D6*).
- The explanatory pages, tasks, sources and reference code keep the real names where they describe the real instruments, and so does this spec.
- Texts for users name the originals at most in a description, with a note that the project is not affiliated with their owners.
- The names were compared with a web search only, not with trademark registers. That, and a look by someone who knows the law, belongs to [[e-028-ship-the-electric-pianos|E-028]].

## Requirements

1. **Playable:** note on and off with velocity. *Electric Piano*: sustain with half pedal. *Electric Clavichord*: mute slider, tone tabs, pickup switches; pedal and pressure as in D9 and D10. Release velocity, once the platform passes it on, sets the speed of the key's return.
2. **Range:** the reference's own keys (Rhodes 73, Wurlitzer 64, Clavinet 60). Other keys are silent.
3. **Bars** ([[electric-piano-13-real-time-implementation|Electric piano 13]]): per key a hammer pulse that depends on velocity, a few decaying modes, and a **pickup curve of its own**, applied to that key's motion before the sum. The curve is evaluated at twice the rate with one shared decimator at host rates below 88.2 kHz, and at the host rate from there up. *Low* uses the host rate always, without bar modes above 12 kHz, and accepts some aliases. Evidence and limits: [[e-006-spike-pickup-map|E-006]].
4. **Strings:** the sounding length changes when the key lands and leaves, repeated notes included. Either one set of modes of the whole string with the tip as a contact ([[e-010-clavinet-reference-model|E-010]], closer to the reference in most cases, its contact loop costs 9 to 14 times E-007's released modes per sample), or a held and a released set with a projection at every change ([[e-007-spike-clavinet-string|E-007]]). The first needs its contact only while the key moves, shortly after, and when the string lifts off under a weak finger; otherwise the string continues on modes of its own. The release drops by about three semitones.
5. **Electronics:** the passive network and the preamp are part of the sound; amplifier, tremolo or vibrato and speaker can be bypassed. The Suitcase's vibrato is stereo.
6. **Models are files** with golden vectors from Julia ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]). Every value says whether it is measured, published, fitted or estimated. Licences follow [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]].
7. **Real time:** no allocation, locks or I/O on the audio thread; host rates from 44.1 to 192 kHz and blocks from 1 to 4096 samples; no voice stealing: one state per key.
8. **Quality levels** Ultra, High, Medium, Low as in [[electric-piano-14-computational-cost|Electric piano 14]].

## Controls, first set

| Electric Piano | Electric Clavichord |
| --- | --- |
| Model (Tine Piano, Reed Piano) | Pickups (four combinations) |
| Tuning, volume | Tone tabs (four), volume |
| Tone (bass boost on the Tine Piano) | Mute |
| Tremolo or vibrato: rate, depth | Tuning |
| Amplifier: on, drive | Amplifier: on, drive |
| Decay, hammer hardness, release noise | Decay, release noise |

Voicing per key, setup and age follow with D6. Rate and depth are ordinary parameters. The editor reuses the piano's shell ([[spec-003-piano-editor|Spec 003]]).

## Budget, to be confirmed

| | Target |
| --- | --- |
| Latency | the decimator's group delay, below 1 ms, reported to the host |
| CPU, desktop | all keys sounding, without amplifier, below 5 % of one core at 48 kHz |
| CPU, Raspberry Pi 3 | at *Low*, with amplifier: ten minutes at 48 kHz and 256-sample blocks, with ten-note chords twice a second (pedal down on the *Electric Piano*), without a missed deadline |

## Acceptance

- **Physics, testable now:** bar modes agree with beam theory; for a single bar mode swinging at most 0.05 bell widths around a rest position of 0.3, the second and third harmonics decay two and three times as fast as the fundamental; two keys do not intermodulate before the amplifier; under the same small swing a rest position of 0 gives the octave, one of 0.5 the fundamental; the Clavinet's fundamental lies 3.0 ± 0.1 semitones lower in the 100 ms after release, with the yarn's damping turned down for the test.
- **Against recordings**, once there are any: fundamentals within a few cents, decays and the change of the harmonics with velocity like the recordings on held-out notes. Thresholds are set after the first fits, before the final ones are scored.
- **Listening:** a blinded comparison by the maintainer.
- `clap-validator` and `vst3-validator` pass.

## Out of scope

CP-70/80, Rhodes Mark II, V and 88, Wurlitzer 140B, Pianet and Hohner's other instruments; effect pedals (phaser, wah, chorus); room reverb beyond the platform's own; neural components.
