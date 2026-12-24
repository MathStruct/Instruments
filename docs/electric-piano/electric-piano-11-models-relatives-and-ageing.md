---
title: "Electric piano 11 — Models, relatives and ageing: Rhodes and Wurlitzer variants, the CP-70/80, and worn instruments"
---
# Electric piano 11 — Models, relatives and ageing: Rhodes and Wurlitzer variants, the CP-70/80, and worn instruments

> [!tip] Builds on
> all pages before. Next: [[electric-piano-12-fitting-to-recordings|12 Fitting to recordings]].

The Rhodes and the Wurlitzer were made over decades in many versions, and there are relatives built on other mechanisms. This page sorts them into what the models of pages 01–10 cover, what a parameter change covers, and what would need its own model. Years vary between sources and production runs; except for the neoprene tips and the 200's 1968 schematic they come from secondary sources.

## Rhodes variants

| Variant | Differences from the reference (Mark I Stage 73) | In the model |
| --- | --- | --- |
| **Mark I Stage 73 / 88** | the reference; 88 keys extend the range to A0–C8 | key count and per-key parameters |
| **Mark I Suitcase 73 / 88** | same harp; built-in preamp, stereo vibrato, amplifier and 4×12″ cabinet | output chain ([[electric-piano-08-preamp-amplifier-and-speaker\|page 08]], [[electric-piano-09-tremolo-and-stereo-vibrato\|page 09]]) |
| **Earlier instruments** (until about 1971) | felt hammer tips, thicker tines without a swaged base, pickups in larger parallel groups | hammer and pickup parameters |
| **Mark II** (from late 1979) | flat lid; otherwise close to the last Mark I | refitted parameters |
| **Mark V** (about 1984) | redesigned action and hammers | refitted parameters |
| **Piano Bass** (32 keys) | bass range only | a subset |

Most Rhodes variants differ in **parameters** (tips, voicing, tines, pickups), not in structure. A second fitted Rhodes is a new model file, not new code.

## Wurlitzer variants

| Variant | Differences from the reference (200A) | In the model |
| --- | --- | --- |
| **120, 140, 145** (late 1950s–1960s) | earlier reeds and actions; some with valve amplifiers, different pickup voltage | reeds, pickup and amplifier refitted; possibly a valve preamp |
| **140B** | transistor amplifier, an earlier reed and pickup design | parameters and amplifier |
| **200** (late 1960s) | the 200A's predecessor | parameters and amplifier |
| **200A** (from about 1974) | the reference | — |
| **206 / 207** (classroom models) | as 200A with teacher/student wiring | not needed |
| **270** ("Butterfly", a console) | console cabinet and speakers | speaker model |

## The electric grands: Yamaha CP-70/80 and others

The CP-70 and CP-80, Kawai's EP series and similar instruments are **pianos with pickups**, as argued on [[electric-piano-00-overview|page 00]]: grand actions, felt hammers, real strings, a piezoelectric pickup at the bridge, no soundboard to speak of. None of pages 01–07 applies to them. Pages 08–10 do: preamp, EQ, amplifier, DI.

A CP model would be built from:

- the piano engine's strings, hammers, unisons and dampers ([[piano-13-real-time-implementation|Piano 13]]), fitted to a CP's recorded notes. They differ from a grand in **shorter, more inharmonic bass strings** and a different hammer voicing;
- **instead of** the soundboard convolution, a **pickup output**: the bridge force per string group, through a nearly linear piezo transducer and its preamp. The piezo is a charge source into a high-impedance input: roughly a high-pass, with the preamp's EQ after it;
- the amplifier and DI stages of [[electric-piano-08-preamp-amplifier-and-speaker|page 08]].

Since this is a piano engine with a different output stage, it fits more naturally as a **piano variant** (Spec 001's engine with a new output, a new model file) than in the electric-piano spec. That is question 2 for the spec ([[electric-piano-00-overview|page 00]]). Acoustic pianos fitted with bridge or soundboard pickups are the same case.

## Other relatives with their own mechanisms

| Instrument | Mechanism | Relation to this series |
| --- | --- | --- |
| **Hohner Clavinet** | a string struck and held by a rubber tip against a metal anvil, so the vibrating length is set by the tip; magnetic pickups on the string, a yarn damper at one end | struck string as in the piano, magnetic pickup as in the Rhodes; its own model (Gabrielli et al. 2013) |
| **Hohner Pianet** | reeds **plucked** by adhesive pads that stick and release; capacitive pickups (later models magnetic) | the bar and pickup of this series with a different excitation |
| **Hohner Electra-Piano, RMI Electra-piano** | strings with pickups, or electronic | not covered |

Of these, the Clavinet is in T-031 (its pages: [[electric-piano-16-the-clavinet-string-tangent-and-anvil|16]]–[[electric-piano-19-the-clavinet-fitting-real-time-and-cost|19]]); the others are not. The Pianet needs least: a new excitation (stick and release) on the bars and pickups of pages 01–06. The Clavinet needs more: a string with a moving termination.

## Ageing and setup

An electric piano's sound depends on its **setup** at least as much as on its model, and old instruments drift:

- **Hammer tips**: rubber hardens and grooves, giving a brighter, clackier attack and a stronger ping; felt (Wurlitzer, early Rhodes) compacts. Fitted as harder $K$ and higher $p$ ([[electric-piano-03-the-hammer-and-the-strike|page 03]]).
- **Voicing drift**: pickups move and reeds settle, changing each key's $x_0$ — the balance of fundamental and harmonics, and the point where bark begins. This shows as uneven keys.
- **Tonebar tuning and grommets** (Rhodes): hardened grommets, and perhaps a drifted tonebar, give short or dead notes; how much detuning it takes is open ([[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]]).
- **Broken and replaced bars**: tines and reeds break from fatigue at the clamp. A replacement often differs in decay, ping and voicing from its neighbours.
- **Damper felts**: worn felts damp incompletely or buzz.
- **Electronics**: dried capacitors cause hum and changed frequency responses; scratchy volume and tone controls; on the Wurlitzer, a contaminated pickup plate causes crackle.

As for the Hammond ([[hammond-organ-11-manuals-pedals-models-and-ageing|Hammond organ 11]]), an **age** and a **setup** control could draw per-key deviations from fitted distributions, fixed per instance, so the same key is uneven in the same way all evening. A *voicing* control per key and globally ([[electric-piano-00-overview|page 00]], question 5) is the deliberate version of the same parameters.

## What we have now

A map of the family: Rhodes and Wurlitzer variants are mostly new parameters on one structure; the CP-70/80 is a piano with a different output stage; the Clavinet and Pianet would need their own excitation models; and ageing is a set of per-key deviations from a well-set-up instrument.
