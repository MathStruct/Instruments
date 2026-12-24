---
title: "Electric piano 20 — The circuits: every component value, read from the schematics"
---
# Electric piano 20 — The circuits: every component value, read from the schematics

> [!important] What this page is for
> The schematics' values and connections, so that [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]] to [[e-022-clavinet-preamp|E-022]] can be built **without the scans**. What the circuits do to the sound is on [[electric-piano-08-preamp-amplifier-and-speaker|08]], [[electric-piano-09-tremolo-and-stereo-vibrato|09]] and [[electric-piano-18-the-clavinet-pickups-and-preamp|18]].

**How to read it.** Each line is one part between two nodes. `gnd` is ground; B, C, E are a transistor's base, collector and emitter. Transistors are NPN unless marked. Values were read from scans by eye, once (2026-12-24). Those marked **?** are hard to read or a guess. *Derived* marks our own reasoning. Check a stage first by its DC voltages, where the schematic prints them. Tolerances are ±10 % for the Rhodes unless noted. Power supplies are left out; their rails are given.

## Wurlitzer 200A

From the 200A's schematic in [WSM]. The numbers are the schematic's.

### Reed-bar preamp (supply +15 V, reeds' plate +150 V)

| Part | From – to | Value |
| --- | --- | --- |
| R1 | plate (all reeds) – a | 22 kΩ |
| R2 | +150 V – a | 1 MΩ |
| C1 | a – B1 | 22 nF |
| D1 | f – B1 (cathode at B1) | protection, 25 V |
| C2 | B1 – f | 220 pF |
| R3 | B1 – k | 470 kΩ |
| C3 | B1 – C1ₜ | 100 pF |
| R4 | +15 V – C1ₜ | 150 kΩ |
| R5 | E1 – f | 33 kΩ |
| C5 | E1 – m | 4.7 µF |
| – | C1ₜ – B2 | wire |
| C4 | B2 – C2ₜ | 100 pF |
| R6 | +15 V – C2ₜ | 1.8 kΩ |
| R7 | E2 – k | 270 Ω |
| R8 | k – gnd | 820 Ω |
| C7 | E2 – gnd | 22 µF |
| C6 | C2ₜ – o | 4.7 µF |
| R10 | o – m | 56 kΩ |
| R9 | o – output | 6.8 kΩ |

C1ₜ and C2ₜ are the collectors of TR-1 and TR-2. Printed voltages: B1 2.45, E1 1.95, C1ₜ = B2 4.1, E2 3.4, C2ₜ 8.8 V.

- **Node f** joins D1, C2 and the foot of R5. The scan shows no ground symbol there. The printed voltages only fit if it is ground: 1.95 V over 33 kΩ is 59 µA, and 10.9 V over 150 kΩ is 73 µA (*derived*).
- **Node m sets the gain.** The output returns through R10 to m, and C5 couples m to TR-1's emitter. The less resistance from m to ground, the less feedback and the more gain. This is where the tremolo acts.

### Tremolo ("vibrato")

| Part | From – to | Value |
| --- | --- | --- |
| depth pot | m – gnd, wiper w | 50 kΩ |
| – | m – w | 18 kΩ |
| LDR of LG-1 | w – gnd | light-dependent |
| C16, C17 | B3 – p – out | 0.12 µF each |
| R12 | p – gnd | 27 kΩ |
| R13, R14 | B3 – q – out | 680 kΩ each |
| C18 | q – gnd | 0.12 µF |
| R15 | B3 – gnd | 680 kΩ |
| R16 | E3 = B4 – gnd | 10 kΩ |
| R17 | out – LED cathode | 4.7 kΩ, trimmer |
| R18 | +15 V – LED anode | 680 Ω |

TR-3 and TR-4 are a Darlington pair with both collectors at `out`; E4 is grounded. The LED branch is the only load that feeds them. Printed: B3 1.25 V, B4 0.68 V, `out` 5.9 V, nearly a sine of 11.5 V peak to peak.

### Power amplifier (±22.5 V) and output

- **Volume** 10 kΩ; input through C8 4.7 µF; at TR-7's base C9 1 nF and R27 15 kΩ to ground.
- **Input pair** TR-7, TR-8 (PNP), emitters joined and fed from +15 V through R28 (10 kΩ, chosen so that the output rests at 0 V). TR-7's collector: R29 1 kΩ to −22.5 V and TR-14's base. TR-8's collector: straight to −22.5 V **?**
- **Feedback:** output through R31 15 kΩ to TR-8's base; from there R30 220 Ω and C10 22 µF to ground. Gain 1 + 15 000/220 ≈ 69 (*derived*).
- **Voltage stage** TR-14, emitter at −22.5 V, C11 100 pF collector to base. Load R32 + R33, 1.8 kΩ each, to +22.5 V, their middle bootstrapped from the output by C12 100 µF.
- **Bias** TR-9 with R34 160 Ω (optionally 1 kΩ parallel) and R35 220 Ω.
- **Output:** TR-10 (NPN) drives TR-11 (PNP), TR-12 (PNP) drives TR-13 (NPN); R36, R39 270 Ω; C13, C14 100 pF; R37, R38 0.47 Ω, each with a fuse; R40 12 Ω and C15 0.1 µF from the output to ground.
- **Load:** two 16 Ω speakers in parallel; with headphones an 8 Ω resistor instead, the phones through 470 Ω.

### Auxiliary output

C23 1 µF and R41 27 kΩ into TR-15 (collector 120 kΩ to +15 V, emitter 1.8 kΩ, 39 pF base to collector) and TR-16 (collector 680 Ω, 39 pF, emitter 120 Ω + 180 Ω to ground, 47 µF across them). 15 kΩ from TR-15's emitter side and 56 kΩ from the output close the loops **?**; out through 4.7 µF. Printed: about 0.4 V AC at most.

## Rhodes: the harp and the passive Stage piano

| Part | Value | Source |
| --- | --- | --- |
| Pickup | about 180 Ω each | [VV-P] |
| Harp | parallel groups of three, in series; about 2.5 kΩ | [RSM ch. 10, fig. 10-5] |
| Harp of one 1973 Stage 88 | 0.854 H, 2.1 kΩ | [MOR] |
| The top 13 pickups of early harps | a branch of their own, parallel to the rest through 4.7 nF | [MOR] |
| Volume pot | 10 kΩ | [MOR] |
| Early tone control | 1 µF treble cut, as on a guitar | [MOR] |
| Later "Bass Boost" | 47 nF in series, 50 kΩ pot **?** | [MOR]; 339 Hz into 10 kΩ |

## Rhodes Suitcase, 80 W ("Peterson")

### Preamp [RSM fig. 11-8], supply +25 V

All transistors are selected 2N3392, the lamp drivers 2N3053.

1. **Input:** 0.22 µF to the base of T1; base 390 kΩ to the local supply and 33 kΩ to ground; collector 12 kΩ, emitter 1.5 kΩ, 330 pF collector to base. T2 follows its collector, emitter 4.7 kΩ. Local supply: 3.3 kΩ from +25 V, 100 µF.
2. **Tone stage** (an inverting stage with the network in its feedback): T2's emitter through 5 µF to the head of two branches.
   - *Treble:* 6.8 kΩ – 100 kΩ linear pot – 6.8 kΩ (R2B) to the stage's output; wiper through 4.7 nF to the summing point.
   - *Bass:* 6.8 kΩ – 100 kΩ linear pot – 6.8 kΩ (R2A) to the output; 0.1 µF from the wiper to each end; wiper through 22 kΩ to the summing point.
   - Summing point through 47 nF to the base of a Darlington pair; base 390 kΩ to ground, 1 MΩ to the collectors; collectors 12 kΩ to the local supply.
3. **Rumble and hiss filter:** 6.8 kΩ, 68 kΩ into the base of a follower, 470 pF base to ground, 4.7 nF from between the resistors to its emitter; emitter 6.8 kΩ. That is a second-order low-pass at about 5 kHz, Q about 0.5·√(4.7 nF/470 pF)·(2√(6.8·68)/(6.8 + 68)) ≈ 0.9 (*derived*, ideal follower).
4. **Volume:** 100 kΩ linear, with 10 kΩ + 1 nF from its top to its foot; the foot through 100 Ω and 1 µF to ground.
5. **Buffer** T: 0.22 µF in, base 100 kΩ / 100 kΩ, emitter 4.7 kΩ, 5 µF out to node v; 3.3 kΩ from v to ground.

**Vibrato.** From v one ORP 61 light-dependent resistor leads to each channel; 47 kΩ from each channel to node i, 10 kΩ from v to i, and the *intensity* pot (50 kΩ reverse log) from i to ground. Each channel goes through 0.22 µF to a follower (base 100 kΩ, emitter 4.7 kΩ) and 5 µF out.

**Its oscillator** is a multivibrator: collectors 2.2 kΩ, cross-coupled by 5 µF each, bases through 22 kΩ each to a common node, which the *speed* pot (50 kΩ reverse log) joins to the oscillator's supply (470 Ω from +25 V, 50 µF). 10 kΩ from each collector to a 2N3053, each lighting one lamp (no. 19). Across each lamp's supply 150 Ω and 50 µF. So the lamps alternate, with soft edges from the filaments and the resistors' own inertia.

### Power module [RSM fig. 11-9], ±35 V, 16 Ω

Input pot 10 kΩ, 6.4 µF. T1 2N3391A (collector 6.8 kΩ, emitter 100 Ω), T2 2N3405 (emitter 27 Ω + 47 Ω, 100 pF collector to base; 68 kΩ from T1's base to between the 27 and 47 Ω) with a **driver transformer**, 1.2 kΩ **?** across its primary. Two output transistors in series (PNP), each base bias 2.7 Ω / 820 Ω, emitter 0.5 Ω with a positive temperature coefficient, 10 nF collector to base. Feedback to T1's emitter: 5.6 kΩ ∥ 1200 pF from the output, and 22 kΩ from T2's collector. 270 Ω across the output. The transformer's data are unknown.

## Rhodes Suitcase, 100 W ("Janus I")

### Preamp [RSM fig. 11-1], ±15 V, op-amps (MC1458 type)

1. **Input:** C1 0.1 µF, R1 10 kΩ into an inverting stage; feedback 220 kΩ ∥ 120 pF: gain −22, corners 159 Hz and 6.0 kHz (*derived*, from a source of low impedance). Out through 100 Ω, 1 nF to ground, 5 µF.
2. **Volume:** 5 kΩ audio taper, 5 µF.
3. **Tone,** an inverting stage. *Bass:* 4.7 kΩ – 50 kΩ linear with 47 nF across it – 4.7 kΩ; wiper through 39 kΩ to the inverting input. *Treble:* 10 nF – 50 kΩ linear – 10 nF; wiper through 5.6 kΩ to the same input.
4. **Vibrato:** C16 1 µF to node v. From v the light-dependent resistor of each coupler to its channel; R24 3.3 kΩ from v to node i; 10 kΩ from each channel to i; *intensity* 25 kΩ reverse audio from i to ground. Each channel through 100 kΩ into an inverting stage with 220 kΩ: gain −2.2. Out through 100 Ω, 1 nF.
5. **Its oscillator:** an op-amp switches (1 MΩ to ground and 470 kΩ from the output at the + input) and charges C3 10 µF through 1 kΩ + the *speed* pot (100 kΩ reverse audio); 100 kΩ to the − input, 10 nF from there to the output. The ramp on C3 goes through 10 nF **?** and 1 MΩ to the + input of a second stage (1 MΩ to ground; gain 1 + 100 kΩ/10 kΩ, 0.22 µF across the 100 kΩ). This drives both couplers through 2.2 kΩ each, one through a diode from the positive side, the other through two diodes from the negative side.

### Power amplifier, each channel [RSM fig. 11-3], ±30 V, 50 W

Input 4.7 kΩ, 5 µF; 100 kΩ to ground. Long-tailed pair Q1, Q3 (collectors 820 Ω, tail current from Q2 with 330 Ω and two diodes). Feedback 100 kΩ ∥ 10 pF from the output to Q1's base, which is also the input: the gain is about 100/4.7 = 21, inverting (*derived*). Q3's base: 3.3 kΩ + offset pot 100 kΩ, 1 µF. Q4 (PNP, 33 Ω) and the current source Q5 (68 Ω), 4.7 nF from Q4's collector to +30 V, four diodes with 150 Ω + 500 Ω bias pot. Drivers with 100 Ω, output 2 × 2N6254 (quasi-complementary), 4.7 Ω, 0.5 Ω, 120 pF.

## Rhodes Suitcase before 1969 ("Jordan") [RSM fig. 11-17]

One channel, its tremolo mono: input 33 kΩ to a **junction FET** (SU722 **?**) to ground, then 10 kΩ and 0.15 µF; Darlington stages with 12 kΩ collectors around the same tone network as the 80 W model's (6.8 kΩ, 100 kΩ pots, 0.1 µF, 22 kΩ, 5 nF); low-pass 6.8 kΩ, 68 kΩ, 5 nF, 470 pF; loudness 100 kΩ with 10 kΩ + 10 nF. Oscillator: a twin-T with 820 kΩ twice, 0.15 µF twice, 0.22 µF and the 100 kΩ rate pot. The drawing's note on the input: 0.2 V peak at most. Power amplifier: differential pair, quasi-complementary, 4 Ω at least.

## Clavinet D6 and E7

From the redrawn schematics of the Chicago Electric Piano Co. (2015). The two instruments differ only where the table has two values.

| Part | From – to | D6 | E7 |
| --- | --- | --- | --- |
| pickups | two of six coils in series, switched as on [[electric-piano-18-the-clavinet-pickups-and-preamp\|page 18]] | | |
| transformer | pickups – s | 1 : 15, Beyer TR 145 | same |
| C | s – B1 | 10 nF | same |
| R | B1 – gnd | 100 kΩ | none |
| R ∥ C | B1 – C1ₜ | 3.9 MΩ ∥ 8.2 pF | 1 MΩ ∥ 8.2 pF |
| R | supply – C1ₜ | 51 kΩ | 12 kΩ |
| T1 | emitter at gnd | BC 550C | same |
| C | C1ₜ – t | 0.22 µF | same |
| *soft* | t – t₁ | 30 kΩ ∥ 0.1 µF | same |
| *medium* | t₁ – t₂ | 10 kΩ ∥ 15 nF | same |
| *treble* | t₂ – t₃ | 2 H ∥ 4.7 nF | same |
| *brilliant* | t₃ – gnd | 0.6 H | same |
| R + C | t – B2 | 30 kΩ + 10 nF | same |
| R | supply – B2 | 120 kΩ | 620 kΩ |
| R | B2 – gnd | 20 kΩ | 100 kΩ |
| R | supply – C2ₜ | 10 kΩ | same |
| R | E2 – e | 820 Ω | 2.2 kΩ |
| R ∥ C | e – gnd | 1 kΩ ∥ 6.8 µF | same |
| T2 | | BC 148B | BC 550C |
| C, pot | C2ₜ – pot, 100 kΩ to gnd | 0.22 µF, linear | 0.22 µF, log |
| supply | | 9 V battery, 100 µF | 9 V, regulated from 8.2 V |

A switch shorts its section when the tab is off. The second stage loads the network with 30 kΩ + 10 nF and its input, about 17 kΩ in the D6 before the transistor's own (*derived*); that load and the first stage's output impedance belong into the filter. The coils' winding resistances are not given.

## What the schematics do not give

- the light-dependent resistors' curves and time constants (ORP 61, LG-1, the 100 W couplers), which decide the tremolo's shape;
- the driver transformer of the 80 W amplifier, the Clavinet's transformer beyond its ratio, the inductors' losses;
- current gains; the 2N3392 and BC 550C are high-gain types, their data sheets give ranges;
- speakers and cabinets beyond impedance and size.

## Sources

Keys as on [[electric-piano-15-parameters-and-sources|page 15]]. The Rhodes figures of chapter 11 are images at fenderrhodes.com; the 200A's schematic is the last but one page of the [WSM] scan; the Clavinet's are on chicagoelectricpiano.com. Values are facts and cited; the drawings themselves are not in this repository.
