---
title: "Electric piano 00 — How a Rhodes and a Wurlitzer make sound, and the order in which we model them"
---
# Electric piano 00 — How a Rhodes and a Wurlitzer make sound, and the order in which we model them

> [!important] What this series is for
> The second physical instrument, after the piano ([[roadmap|Roadmap]], T-031), is an **electromechanical piano of the Rhodes and Wurlitzer kind**, explained the way the [[piano-00-overview|piano series]] explains the piano: each page one mechanism, its physics, what it does to the sound, and how to compute it, starting with the simplest model that makes a tone. Read the pages in order. The electric piano shares much with the piano — keys, hammers, dampers, modal resonators, 88 key states instead of voices — and these pages link to the piano pages for all of that instead of repeating it. Circuits and amplifiers are shared with the [[hammond-organ-00-overview|Hammond series]].

> [!warning] Planning material, not decisions
> What is to be built is decided in [[spec-006-electric-pianos|Spec 006]] (accepted 2026-12-24). These pages came before it: where one weighs options, the spec has the answer. Figures were checked against service manuals and papers in [[e-001-check-the-series-figures|E-001]]; [[electric-piano-15-parameters-and-sources|page 15]] lists each with its source, its range or the note that it is unknown. The open questions are collected at the end of this page.

## How the electric piano differs from the piano

A piano's strings are nearly silent on their own; the **soundboard** radiates them ([[piano-06-bridge-and-soundboard|Piano 06]]). An electric piano has no soundboard. A hammer strikes a small **steel bar** — a **tine** in the Rhodes, a **reed** in the Wurlitzer — and a **pickup** next to the bar's tip turns its motion into a voltage, which an amplifier and a loudspeaker make audible. The bar alone is barely audible in the room.

| | Piano | Rhodes | Wurlitzer |
| --- | --- | --- | --- |
| Vibrating part | 1–3 strings per key | a **tine** (thin steel rod) coupled to a **tonebar**: a lopsided tuning fork | a flat steel **reed** with a lump of solder at its tip |
| Restoring force | string tension (stiffness a correction) | bending stiffness only | bending stiffness only |
| Struck by | felt hammer | neoprene hammer tip (felt before 1971) | felt hammer, a miniature piano action |
| Modes of the vibrator | nearly harmonic, slightly stretched | **far from harmonic**: the second at 7.1 × the first on one measured key | the same; ratios unknown |
| Heard through | soundboard, air, room | **electromagnetic pickup** per tine → passive tone control → an external amplifier | **electrostatic pickup** (one charged comb for all reeds) → built-in preamp, amplifier, speakers |
| Where the harmonics come from | the string's own partials | mostly the **pickup's nonlinearity** | mostly the **pickup's nonlinearity** |
| Main nonlinearity | the hammer felt | the pickup: magnetic flux against tine position | the pickup: capacitance against reed position; the amplifier |
| Built-in effect | — | Suitcase models: stereo "vibrato" (auto-pan) | tremolo (labelled "vibrato") |
| Range | 88 keys, A0–C8 | 73 keys E1–E7 (Mark I Stage 73), 88 keys A0–C8 | 64 keys A1–C7 (200A) |

The main idea of the series follows from the fifth and sixth rows: **the vibrating bar is almost a linear modal system, as a piano string is, but the timbre is made by the pickup**, a nonlinear function of the bar's position, one per key. A soft note moves the tine a little and the pickup is nearly linear: a round, almost sinusoidal tone. A hard note swings the tine across the pickup's field and the output fills with harmonics: the Rhodes **bark**, the Wurlitzer **growl**. Sampling captures this only in velocity layers; a model reproduces it from one mechanism.

## Is a Yamaha CP-70 or CP-80 an electric piano?

**Physically it is a piano; it is an electric piano only in how you hear it.** The CP-70 (73 keys) and CP-80 (88 keys) are **electric grands**: a real grand action, felt hammers and steel strings on an iron frame, but no proper soundboard and shorter strings than an acoustic grand, so they fit on a stage. Each string rests on a **piezoelectric pickup** at the bridge; you hear the pickups' signal through a preamplifier, its EQ and an amplifier, not a soundboard in a room. Other electric grands (Kawai's EP series, Baldwin's electropiano), and acoustic pianos fitted with bridge pickups, work the same way.

So, for modelling:

- **The vibrating parts are the piano's.** Strings, hammers, unisons, dampers and inharmonicity are exactly the [[piano-00-overview|piano series]]. The bass strings are shorter than a grand's, so they are stiffer relative to their length and more inharmonic ([[piano-04-stiffness-and-inharmonicity|Piano 04]]). That stiffness and the missing soundboard give the CP its bright, clangy tone.
- **What changes is the output.** The soundboard convolution and the room ([[piano-06-bridge-and-soundboard|Piano 06]], [[piano-11-radiation-and-room|Piano 11]]) are replaced by the **bridge force** at each pickup, a nearly linear piezo transducer, and the preamp and amplifier of [[electric-piano-08-preamp-amplifier-and-speaker|page 08]].
- **It does not share the Rhodes' and Wurlitzer's core**: no bars, no nonlinear pickup per key.

On stage and in catalogues the CP sits with the electric pianos. In this project it fits best as a **variant of the piano** ([[spec-001-physical-piano|Spec 001]]'s engine, refitted, with a pickup output instead of a soundboard), reusing this series' amplifier pages. Which spec owns it is a question for the maintainer (question 2 below). [[electric-piano-11-models-relatives-and-ageing|Page 11]] covers it and the other relatives (Clavinet, Pianet).

## The chain from key to ear

```text
key ──▶ action ──▶ hammer ──▶ tine + tonebar (Rhodes) / reed (Wurlitzer) ──▶ tip displacement x_k(t)
                                                                                  │
            pickup per key: magnet + coil (Rhodes) / charged comb (Wurlitzer) ◀───┘   nonlinear in x_k
                                  │  all keys summed on one wire (Rhodes) or one plate (Wurlitzer)
       ┌──────────────────────────┼─────────────────────────────────────┐
 Rhodes Stage:              Rhodes Suitcase:                     Wurlitzer 200A:
 passive tone control       preamp ──▶ stereo vibrato            preamp ──▶ tremolo
 ──▶ external amp           ──▶ power amp ──▶ 4×12″ cabinet       ──▶ power amp ──▶ two small speakers
       └──────────────────────────┼─────────────────────────────────────┘
                         DI or microphones ──▶ room
dampers and the sustain pedal act on the bars
```

1. The **key** throws a **hammer** at the bar ([[electric-piano-03-the-hammer-and-the-strike|page 03]]). The bar is a beam clamped at one end ([[electric-piano-01-the-clamped-bar|page 01]]): in the Rhodes a tine coupled to a tonebar ([[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]]), in the Wurlitzer a reed with a tip mass ([[electric-piano-05-the-wurlitzer-reed|page 05]]).
2. A **pickup** at the bar's tip converts its position into a signal, nonlinearly: magnetic in the Rhodes ([[electric-piano-04-the-rhodes-pickup|page 04]]), electrostatic in the Wurlitzer ([[electric-piano-06-the-wurlitzer-pickup|page 06]]).
3. **Dampers** stop the bars on key release; the **sustain pedal** lifts them all ([[electric-piano-07-dampers-pedal-and-noises|page 07]]).
4. The summed pickup signal goes through a **preamp**, an **amplifier** and a **speaker** ([[electric-piano-08-preamp-amplifier-and-speaker|page 08]]), with a **tremolo** or **stereo vibrato** on the way ([[electric-piano-09-tremolo-and-stereo-vibrato|page 09]]), and reaches the listener directly (DI) or through microphones ([[electric-piano-10-di-microphones-and-the-acoustic-sound|page 10]]).

## The series

| Page | Adds | Why it matters |
| --- | --- | --- |
| [[electric-piano-01-the-clamped-bar\|01 The clamped bar]] | beam bending, inharmonic modes, tip masses | why tines and reeds are not strings |
| [[electric-piano-02-the-rhodes-tine-and-tonebar\|02 The Rhodes tine and tonebar]] | two coupled oscillators, tuning spring, sustain | the Rhodes' long, clean tone |
| [[electric-piano-03-the-hammer-and-the-strike\|03 The hammer and the strike]] | rubber and felt tips, contact time, velocity | the attack, and what velocity really changes |
| [[electric-piano-04-the-rhodes-pickup\|04 The Rhodes pickup]] | flux against position, voicing, bark | where the Rhodes' timbre comes from |
| [[electric-piano-05-the-wurlitzer-reed\|05 The Wurlitzer reed]] | flat reed, solder tuning, no resonator | the Wurlitzer's vibrator |
| [[electric-piano-06-the-wurlitzer-pickup\|06 The Wurlitzer pickup]] | capacitance against position, the shared plate | where the Wurlitzer's timbre comes from |
| [[electric-piano-07-dampers-pedal-and-noises\|07 Dampers, pedal and noises]] | damper felts, sustain pedal, thumps | note-off and the instrument's mechanics |
| [[electric-piano-08-preamp-amplifier-and-speaker\|08 Preamp, amplifier and speaker]] | passive tone circuits, built-in and external amplifiers, overdrive, cabinets | the half of the sound that is electronics |
| [[electric-piano-09-tremolo-and-stereo-vibrato\|09 Tremolo and stereo vibrato]] | the Wurlitzer's opto tremolo, the Suitcase's auto-pan | the built-in modulation |
| [[electric-piano-10-di-microphones-and-the-acoustic-sound\|10 DI, microphones and the acoustic sound]] | what a recording contains | what we listen to and fit against |
| [[electric-piano-11-models-relatives-and-ageing\|11 Models, relatives and ageing]] | Rhodes and Wurlitzer models, the CP-70/80, Clavinet, Pianet, worn instruments | from one instrument to a family |
| [[electric-piano-12-fitting-to-recordings\|12 Fitting to recordings]] | data, measuring an instrument, fitting bar, pickup and circuit | turning recordings into parameters |
| [[electric-piano-13-real-time-implementation\|13 Real-time implementation]] | key states, the pickup per key, circuits, golden vectors | from equations to the plugin |
| [[electric-piano-14-computational-cost\|14 Computational cost]] | where the effort lies, savings, quality levels | the instrument on a desktop and on a Raspberry Pi |
| [[electric-piano-15-parameters-and-sources\|15 Parameters and their sources]] | every figure with its source, and the gaps | the first models' starting values |
| [[electric-piano-16-the-clavinet-string-tangent-and-anvil\|16 The Clavinet: string, tangent, anvil]] | a moving termination, stiff string, key pressure | an instrument of its own, sharing pickup and circuit ideas |
| [[electric-piano-17-the-clavinet-release-and-yarn\|17 The Clavinet: release and yarn]] | the string grows at key-up, the mute | the drop and snap at the end of each note |
| [[electric-piano-18-the-clavinet-pickups-and-preamp\|18 The Clavinet: pickups and preamp]] | two combs, four settings, four tone tabs, sources | most of its range of tone |
| [[electric-piano-19-the-clavinet-fitting-real-time-and-cost\|19 The Clavinet: fitting, real time, cost]] | what differs from pages 12–14 | choices for its spec |
| [[electric-piano-20-circuits-and-component-values\|20 Circuits and component values]] | every part of the preamps, tremolos and amplifiers | building them without the scans |
| [[electric-piano-21-what-the-sources-contain\|21 The sources in short]] | what each paper and manual holds, tine lengths, tuning, Clavinet figures, what is unread | not reading them again |

## Units and symbols used throughout

| Symbol | Meaning | Typical value |
| --- | --- | --- |
| $x_k$ | displacement of key $k$'s bar tip from its rest position | Rhodes: under 1 mm in the treble, perhaps centimetres in the bass ([[electric-piano-15-parameters-and-sources\|page 15]]); Wurlitzer: unknown |
| $f_1$ | fundamental of the bar | Rhodes E1: 41.2 Hz; Wurlitzer A1: 55 Hz |
| $\beta_n L$ | eigenvalue of bending mode $n$ of a clamped–free bar | 1.875, 4.694, 7.855 |
| $\mu$ | tip mass over the bar's own mass | 0 (bare bar) to ~0.3; roughly 0.2 for one measured Rhodes key |
| $\Phi(x)$ | magnetic flux through a Rhodes pickup coil against tine position | bell-shaped, page 04 |
| $C(x)$ | capacitance between a Wurlitzer reed and the pickup plate | bell-shaped, page 06 |
| $x_0$ | rest position of the tip relative to the pickup's centre: the **voicing** | set per key by the technician |
| $V_b$ | DC voltage on the Wurlitzer pickup plate | 150 V (200A), 160–170 V (200) |
| $f_s$ | sample rate | 48 kHz |

## Questions for the electric piano spec

> [!info] Answered
> By [[spec-006-electric-pianos|Spec 006]], accepted on 2026-12-24. The questions stay here for their reasons.

1. **Which instruments?** A Rhodes Mark I Stage 73 and a Wurlitzer 200A are the references most players mean. They share one structure (modal bar, hammer, nonlinear pickup per key, circuits), so **one engine with two models** is natural. Suitcase, Mark II, 88-key and 140B are variants ([[electric-piano-11-models-relatives-and-ageing|page 11]]).
2. **Where does the CP-70/80 belong?** As argued above: probably a **piano variant** (Spec 001's engine with a pickup output), not this spec.
3. **Is the amplifier part of the instrument?** The Wurlitzer has its own, and a Rhodes Stage has none: its players choose an amplifier, a DI, or both. The likely answer is: the DI signal always, and built-in amplifier and speaker models that can be bypassed ([[electric-piano-08-preamp-amplifier-and-speaker|page 08]]).
4. **Which data?** One free set can be fitted, for the Rhodes; none for the Wurlitzer or the Clavinet ([[electric-piano-12-fitting-to-recordings|page 12]]). Nothing can be recorded or measured for this project, and recordings alone leave ambiguities ([[electric-piano-12-fitting-to-recordings|page 12]]).
5. **Voicing as a control?** Technicians set each pickup's position and the hammer tips. Exposing *voicing* per key and globally is a natural editor feature, like the piano's note edits ([[t-047-editor-inspector|T-047]]).
6. **How much circuit?** Behavioural first, circuit-level where a comparison shows a difference, as for the Hammond ([[electric-piano-13-real-time-implementation|page 13]], *Stages*).
7. **Clean or old?** A restored instrument and a worn one differ in hammer tips, damper felts, voicing and noise; an *age* setting could cover both ([[electric-piano-11-models-relatives-and-ageing|page 11]]).
8. **What runs on the Raspberry Pi?** Probably the whole instrument at a high level ([[electric-piano-14-computational-cost|page 14]]).
9. **The Clavinet's own questions** are at the end of [[electric-piano-19-the-clavinet-fitting-real-time-and-cost|page 19]].

## Literature

- *Rhodes Service Manual*, CBS Musical Instruments (1979); *Wurlitzer 200/200A service manual* with schematics, The Wurlitzer Company. (A 140B schematic exists but was not checked.)
- N. H. Fletcher, T. D. Rossing, *The Physics of Musical Instruments*, 2nd ed., Springer (1998) — bars and their modes.
- A. Chaigne, J. Kergomard, *Acoustics of Musical Instruments*, Springer (2016) — beams, contact, damping.
- A. Falaize, T. Hélie, "Passive simulation of the nonlinear port-Hamiltonian modeling of a Rhodes piano", *Journal of Sound and Vibration* 390, 289–309 (2017) — hammer, tine and pickup as one energy-consistent model.
- L. Gabrielli, M. Cantarini, P. Castellini, S. Squartini, "The Rhodes electric piano: Analysis and simulation of the inharmonic overtones", *J. Acoust. Soc. Am.* 148(5), 3052–3064 (2020) — vibrometer measurements of tine and tonebar, overtones over the whole keyboard.
- G. Shear, M. Wright, "The electromagnetically sustained Rhodes piano", Proc. NIME (2011), and Shear's master's thesis (UC Santa Barbara, 2011) — tine dimensions, $Q$ values, voicing.
- F. Pfeifle, M. Münster, "Tone production of the Wurlitzer and Rhodes e-pianos", in A. Schneider (ed.), *Studies in Musical Acoustics and Psychoacoustics*, Springer (2017), pp. 75–107, with a short open version in Proc. DAGA 2017, 556–559 — high-speed camera measurements of a Rhodes Mark II and a Wurlitzer EP300, pickup nonlinearity.
- F. Pfeifle, "Real-time Physical Model of a Wurlitzer and Rhodes Electronic Piano" (title as in the DAFx archive), Proc. DAFx-17 (2017).
- L. Gabrielli, V. Välimäki, H. Penttinen, S. Squartini, S. Bilbao, "A digital waveguide-based approach for Clavinet modeling and synthesis", *EURASIP Journal on Advances in Signal Processing* 2013:103.
- B. Bank, S. Zambon, F. Fontana, "A modal-based real-time piano synthesizer", *IEEE Trans. Audio, Speech, Lang. Process.* 18(4), 809–821 (2010) — the modal engine this series reuses.
- For circuits, amplifiers and anti-aliasing: the literature on [[hammond-organ-00-overview|Hammond organ 00]] (Yeh et al.; Pakarinen & Yeh; Parker et al.; Werner).

> [!info] Checked on 2026-12-23
> The figures and the literature entries for the electric piano were checked in [[e-001-check-the-series-figures|E-001]]; the results, the values still unknown and the papers not read yet are on [[electric-piano-15-parameters-and-sources|page 15]]. The books by Fletcher & Rossing and Chaigne & Kergomard were checked as references only, not for single figures.
