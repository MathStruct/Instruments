---
title: "Electric piano 15 — Parameters and their sources: what is published, what varies, what must be measured"
---
# Electric piano 15 — Parameters and their sources: what is published, what varies, what must be measured

> [!important] What this page is for
> The figures of pages 00–14 checked against service manuals, schematics and papers ([[e-001-check-the-series-figures|E-001]], 2026-12-23), as the starting values of the first models ([[e-009-bar-pickup-reference-model|E-009]]) and the list of gaps to fill from other sources ([[e-005-values-from-published-sources|E-005]]).

**Verdicts.** *Sourced*: a primary source gives it (manual, schematic, or a paper that measured it). *Varies*: sources or instruments differ, or only secondary sources give it; the range is stated. *Derived*: calculated here from sourced values, with the assumptions named. *Unknown*: no usable source found. A value used in somebody's simulation is not a measurement and is marked as such. Sources are the keys in square brackets, listed at the end.

## Rhodes

| Quantity | Value | Verdict | Source and remarks |
| --- | --- | --- | --- |
| Keys and range | 73: E1–E7, 41 Hz–2.6 kHz; 88: A0–C8. The 73 are tone bars 8–80 of the 88 | sourced | [RSM ch. 6], [SW11] |
| Tine length | 157 mm (longest) to 18 mm (shortest), 88 keys | sourced | [SH11], [SW11]. [RSM fig. 6-2] draws every key's length: its seven lowest are equal, and its shortest-to-longest ratio agrees (0.12 against 0.115). Our copy has no reliable scale, so only ratios can be read from it: all lengths on [[electric-piano-21-what-the-sources-contain\|page 21]] |
| Tine diameter | 1.5 mm, wider at the base (1974 instrument); 1.905 mm (0.075″) piano wire in the original design | varies | [SH11]; [RSM ch. 7]. The base was first ground to a taper, later swaged |
| Tuning spring range | up to 1½ steps either way | sourced | [RSM ch. 5]. Its mass: not given; the tine lengths imply about 0.18 bar masses in the bass, falling to none in the treble (derived, [[electric-piano-21-what-the-sources-contain\|page 21]]) |
| Tuning | equal temperament at the factory, not stretched | sourced | [RSM ch. 5], which also gives an optional stretch |
| Tonebar pitch | same as the tine's; the tine may be tuned up to two semitones off "without any appreciable loss of support" | varies | [RSM ch. 1]. [SH11] calls the two matched, [SW11] calls them different |
| Tonebar mass and dimensions | — | unknown | drawings only, without dimensions |
| Overtone ratios $f_2/f_1$, $f_3/f_1$, key F1 | 7.11 and 20.25 | varies (second hand) | Measured by [G20], read as quoted in [AAU]. No single tip mass on a uniform bar gives both: $\mu = 0.23$ fits the first, $0.19$ the second ([[electric-piano-01-the-clamped-bar\|page 01]]). One key only |
| Decay of the fundamental ($T_{60}$) | E♭2 27 s, E♭3 10 s, E♭4 11 s, E♭5 8 s, E♭6 3 s | derived | $T_{60} = \ln(1000)\,Q/(\pi f)$ from the $Q$ (about 730–2200) of a 1974 Stage 88 in [SH11]; one instrument, a single exponential assumed |
| Decay of the upper modes | "quickly" [SH11], "extremely short" [PM17b] | unknown | no figure found. [PM17b] ascribes the inharmonic partials to the tonebar, not the tine |
| Tip displacement | up to 50 mm for the longest tine, under 1 mm for the shortest | varies | [SW11], without method, or whether peak or peak to peak. The manual speaks of a "wide arc" in the bass and gives no figure |
| Strike line | 57 mm from the tone generator's edge at the lowest key, 3.2 mm at the highest | sourced | [RSM ch. 4] |
| Strike point over tine length | about 0.36 (bass) to 0.18 (treble) | derived | strike line over the lengths above; both ends only, combining two instruments, and taking the manual's reference edge as the clamp |
| Hammer tip hardness | five zones by tone bar number: 1–30 30 durometer, 31–40 50, 41–50 70, 51–64 90, 65–88 wrapped (extra hard) | sourced | [RSM ch. 4], 1979. The change points were a matter of taste; the scale (Shore A?) is not named |
| Hammer tip height | 6.35 mm in the bass, rising by zone to 11.1 mm | sourced | [RSM ch. 4] |
| Neoprene tips | since early 1971, felt before | sourced | [RSM ch. 8] |
| Escapement | bass 4.8–9.5 mm, middle 1.6–3.2 mm, treble 0.8–2.4 mm | sourced | [RSM ch. 10], early design; ch. 4 gives 6.4–9.5 mm and 0.8–2.4 mm for the two ends |
| Key dip; damper clearance | 9.5 ± 0.8 mm; 9.5–12.7 mm | sourced | [RSM ch. 4] |
| Hammer mass, tip stiffness, exponent, contact time | — | unknown | [F15] simulates 5 g and [AAU] 11 g; neither is a measurement of a Rhodes hammer |
| Pickup gap (axial) | 1.6–3.2 mm; from March 1972 down to 0.5 mm in the middle and upper range | sourced | [RSM ch. 4] |
| Voicing (tine height at the pickup) | "slightly above dead center" | sourced, no number | [RSM ch. 4, fig. 4-8]: far off axis gives the fundamental, on axis the overtone |
| Pickup pole | pointed | sourced, no dimensions | [RSM fig. 4-8]. The field is roughly bell-shaped in a finite-element model [PM17b]; its width: unknown |
| Pickup DC resistance | about 180 Ω each | varies | [VV-P], a repair shop's guide; a second report says 175 Ω |
| Pickup wiring | parallel groups of three, the groups in series (24 or so groups for 73 keys) | sourced | [RSM fig. 10-5], [SH11]. Originally groups of about six |
| Harp impedance | about 2500 Ω after the change to groups of three | sourced | [RSM ch. 10] |
| Harp inductance | 0.85 H with 2.1 kΩ DC, one 1973 Stage 88 | varies | [MOR], one instrument. Its wiring is not described (early harps had a separate branch for the top 13 pickups), so no value per pickup can be derived |
| Stage volume and tone network | early: 1 µF treble cut; late ("Bass Boost"): 47 nF in series, 10 kΩ volume pot; bass-cut corner 339 Hz into the 10 kΩ alone | varies | [MOR], one technician's notes. The writer found no official schematic, and neither did we |
| Suitcase amplifiers | before 1969 (Jordan), 80 W (Peterson), 2 × 50 W ("100 Watt Suitcase and Janus I") | sourced (types), varies (years) | [RSM contents]; [FR]: 50 W 1966–69, 80 W until 1977 |
| Suitcase circuits | all component values of the 80 W and 100 W preamps and power amplifiers | sourced | [RSM figs. 11-1, 11-3, 11-8, 11-9]. Rails ±35 V into 16 Ω (80 W), ±30 V (100 W) |
| Suitcase vibrato element | 80 W: two lamps with light-dependent resistors (ORP 61); 100 W: two LED couplers. Driven in antiphase, one per channel | sourced | [RSM figs. 11-8, 11-1]. Rise and fall times, gain curves: unknown |
| Suitcase vibrato rate | 80 W: about 2–7 Hz; 100 W: about 0.3 Hz upwards, nominally to 30 Hz | derived | multivibrator with ideal switches and the speed pot feeding the midpoint of its two 22 kΩ resistors; relaxation oscillator with an ideal op-amp. Rough, above all the 100 W model's upper end |
| Suitcase vibrato waveform | 80 W: a multivibrator switches the lamps; 100 W: an RC ramp, amplified and filtered, drives the LEDs through diodes, so its shape changes with the rate | sourced (circuit) | [RSM figs. 11-8, 11-1]. The gain curves themselves: unknown |
| Suitcase speakers | four 12-inch, by common account | unknown | no source read here describes the cabinet |

## Wurlitzer

[WSM] covers the 200 series and includes the 200A's schematic, so the two are kept apart.

| Quantity | Value | Verdict | Source and remarks |
| --- | --- | --- | --- |
| Keys and range | 64, A1–C7 | sourced | [WSM p. 1], notes 13 to 76 of the piano (200 series); 64 reeds in [VV-R] for the 200A too |
| Reed material | Swedish (Sandvik) steel | sourced | [WSM p. 2] |
| Reed cross-section | blanks 0.5–0.86 mm thick, 2.5–3.9 mm wide, wider in the bass; the middle and treble are then ground thinner | varies | [VV-R], a parts maker's survey of 200 and 200A. The 200A's middle and treble blanks are thicker than the 200's. Reed lengths and ground thickness: unknown |
| Tip mass | lead or solder, a pyramid; its mass | unknown | [VV-T] describes tuning only |
| Pitch drop from moving a reed forward | 2–5 cents | varies | [VV-T] |
| Hammers | maple plies covered with felt | sourced | [WSM p. 2] |
| Blow distance; let-off; key dip | 27.4 mm; 3.2 mm; 9.5 mm | sourced | [WSM p. 17] |
| Hammer mass, felt stiffness, contact time, strike point | — | unknown | the strike point is adjustable |
| Plate voltage | 200: 160–170 V; 200A: 150 V | sourced | [WSM p. 4]; [WSM 200A schematic] |
| Bias network, 200A | 150 V through 1 MΩ; the plate through 22 kΩ and 22 nF to the preamp's input (470 kΩ, 220 pF) | sourced | [WSM 200A schematic] |
| Plate capacitance, all reeds | 240 pF | varies | one forum measurement [GDIY]. Per reed, and its change with position: unknown |
| Input high-pass | roughly 1–2 kHz, illustrative | derived | one pole: 240 pF, with or without 220 pF added, into 1 MΩ ∥ 490 kΩ. In the circuit the 220 pF sits behind 22 kΩ, and the transistor loads the input; simulate the circuit before using a number |
| Preamp, 200A | two transistors on the reed bar, 15 V supply, direct coupled with feedback | sourced | [WSM 200A schematic], all component values |
| Tremolo rate | 200: 5.75 Hz, preset; 200A: about 5 Hz | sourced; derived | [WSM p. 4]; for the 200A, the frequency where its oscillator's RC network turns the phase by 180°, loading neglected |
| Tremolo element | 200: a diode shunting the feedback; 200A: an LED with a light-dependent resistor (LG-1) | sourced | [WSM p. 4]; [WSM 200A schematic]. The LDR's time constants: unknown |
| Tremolo depth | 50 kΩ control (200A) | sourced | [WSM 200A schematic]. Depth in dB: unknown |
| Power amplifier, 200A | complementary push-pull on ±22.5 V, 0.47 Ω emitter resistors | sourced | [WSM 200A schematic]. No output power is given; into 8 Ω these rails allow at most 32 W (derived), less in practice |
| Speakers | 200: two 4 × 8 inch; 200A: two 16 Ω in parallel, 4 × 6 inch | sourced | [WSM p. 2]; [WSM 200A schematic] |
| Output taps, 200A | the earphone jack follows the power amplifier; the auxiliary output has its own stage before it | sourced | [WSM 200A schematic] |
| Reed motion | nearly sinusoidal; higher modes small, torsion not seen | sourced, no figures | [PM17b], high-speed camera, EP200 series |
| Capacitance curve | falls on both sides of the plate, unequally; the reed's section is not symmetric | sourced (finite-element model) | [PM17b] fig. 9, without a scale |
| Reed decay, tip displacement, overtone ratios | — | unknown | [PM17] may give some; not read (below) |

## Measured on jRhodes3d

From the 1977 Mark I of [[electric-piano-12-fitting-to-recordings|page 12]] (jRhodes3d by Jeff Learman, CC BY 4.0), own measurement in [[e-003-data-survey-and-licences|E-003]]: averages over successive 0.1 s at each harmonic, straight-line fit in dB, softest layer (nearly linear), from 0.3 to 3 s after the strike or until −70 dB of full scale (C7: 1.35 s). One instrument, after an equaliser and noise removal.

| Key | F1 | B1 | E2 | A2 | D3 | G3 | B3 | D4 | F4 | B4 | E5 | A5 | D6 | G6 | C7 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| $T_{60}$ of the fundamental (s) | 33 | 33 | 42 | 33 | 24 | 25 | 18 | 19 | 17 | 14 | 6 | 10 | 9 | 4 | 1.6 |

- **The decay is close to a single exponential** in the soft layers from A2 to D6 (standard deviation at most 0.1 dB over 0.3–3 s). No tine–tonebar beat is visible there. G6 and C7 deviate more, up to 1.3 dB.
- **Loud bass notes grow before they decay.** At forte the fundamental of F1 to A2 *rises* for the first seconds (2–4 dB per second on E2) while its harmonics fall from above it. The saturating pickup of [[electric-piano-04-the-rhodes-pickup|page 04]] predicts exactly this: the tine swings past the curve, and the fundamental recovers as the swing shrinks. It is the likely cause, not a proven one. A raw DI would rule out the recording chain; only the tine's motion measured alongside separates the pickup from a decay of the tine that depends on its swing.
- **Pitch depends on amplitude in the bass.** F1 rests at 43.23 Hz; in the loud layers it runs at 43.7–43.95 Hz for the first seconds, up to 28 cents sharp, and not monotonically. B1 reaches +10 cents, G3 +1; E2 and A2 start a few cents flat and pass above their resting pitch. From F4 up the sign turns and stays below 1 cent. The second harmonic drifts with it, which points to the tine's motion rather than the pickup. The linear bar cannot do this. Candidates: the magnet's pull on the tine, a negative spring that a wide swing averages out, and geometric stiffening ([[electric-piano-01-the-clamped-bar|page 01]]).

- **Fitted to all strokes together** ([[e-016-fit-the-rhodes|E-016]]): rest positions of 0.3 to 1.1 widths of the bell, swings of the hardest strokes from 4.8 widths at F1 to 1.0 at D3, a line at 1.7 to 1.4 times the fundamental from B1 to B4, and the second bending mode at about 7.3 times from A2 to E5.

## What this changes in the model

1. **The bass tine may move by centimetres, not a millimetre or two.** If [SW11] holds, the longest tines swing by a sizeable part of their own length. The linear bar of [[electric-piano-01-the-clamped-bar|page 01]] is then doubtful for the lowest keys at forte, and the tine may leave the pickup's field for part of each cycle, giving a pulse per pass. The pickup map must behave far outside its centre ([[e-006-spike-pickup-map|E-006]]).
2. **The bass is not struck near the clamp.** If the strike line is measured from the clamp, the hammer lands at about a third of the length, where it drives the fundamental better than close to the clamp ([[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]]).
3. **The tonebar need not be tuned exactly.** The strong two-mode beating of [[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]] is a hypothesis; one decaying mode per key may be enough for the first model.
4. **The Rhodes' low-pass comes from inductance against load, not mainly from a resonance.** For the one measured harp, 0.85 H and 2.1 kΩ into a 10 kΩ volume pot give a corner near 2 kHz, and with that load there is no resonant peak. Into a very high impedance instead, a cable of 300–1000 pF would resonate at 5–10 kHz. Both are ideal calculations; the tone control shifts them.
5. **The Wurlitzer's input is a high-pass over much of the keyboard**, not a detail of the low end. For small changes of capacitance, the input voltage follows the derivative of the capacitance well below the corner, and the capacitance itself well above it ([[electric-piano-06-the-wurlitzer-pickup|page 06]]).

## Missing values (for E-005)

In order of what the first models miss most:

1. Pickup curves: Rhodes flux and Wurlitzer capacitance against tip position, with pole and slot dimensions.
2. Tip displacement against key velocity, bass, middle and treble, both instruments.
3. Wurlitzer reeds: length, tip mass, decay and overtone ratios.
4. Hammers of both: mass, contact time, force against compression; strike point per key.
5. Rhodes upper-mode decays, and whether a second mode near the fundamental exists.
6. Damped decay rates and release noise of both.
7. Tremolo gain curves: 200A (rate, depth, rise and fall of the LDR) and Suitcase (rate range, left against right).
8. Harp inductance and capacitance; frequency responses of the Stage network, preamps and amplifiers; speaker responses.

## Sources

What each contains, and what is still unread: [[electric-piano-21-what-the-sources-contain|page 21]]. All component values: [[electric-piano-20-circuits-and-component-values|page 20]].

Read for this page:

- **[RSM]** *Rhodes Service Manual*, CBS Musical Instruments, 1979, P/N 34.0119.000. An OCR copy (fenderrhodes.com/org/manual2.pdf); obvious misprints in its metric conversions were corrected from the inches. The schematics of chapter 11 are separate images on the same site.
- **[WSM]** *Wurlitzer 200/200A service manual*, The Wurlitzer Company, DeKalb, with amplifier schematics 1968–69 and the 200A's (scan by tropicalfishvintage.com).
- **[SH11]** G. Shear, master's thesis on the electromagnetically sustained Rhodes piano, University of California, Santa Barbara (2011).
- **[SW11]** G. Shear, M. Wright, "The electromagnetically sustained Rhodes piano", Proc. NIME (2011).
- **[F15]** A. Falaize, T. Hélie, "Guaranteed-passive simulation of an electro-mechanical piano: a port-Hamiltonian approach", Proc. DAFx-15 (2015). Its parameters are assumed, not measured on a Rhodes.
- **[PM17b]** F. Pfeifle, M. Münster, "Tone Production of the Wurlitzer and Rhodes E-Pianos", DAGA 2017, Kiel, pp. 556–559. The short, open version of [PM17]; its traces have no amplitude scale.
- **[AAU]** T. Sønderbo, master's thesis on a real-time physical model of the Rhodes, Aalborg University. Assumed parameters; quotes [G20].

Secondary, for single values: **[VV-P]**, **[VV-R]**, **[VV-T]** Vintage Vibe's pickup guide (2020), reed survey and reed tuning guide; **[MOR]** D. Morrin's repair notes; **[GDIY]** groupdiy.com, thread "Wurlitzer 200A preamp"; **[FR]** fenderrhodes.com, amplifier pages (seen as search extracts).

Exist and look essential, but **not read**: **[G20]** Gabrielli et al. 2020 and **[PM17]** Pfeifle & Münster 2017 (no free copy found), and Pfeifle's DAFx-17 paper (open, but the server did not answer). All are on [[electric-piano-00-overview|page 00]]'s list. They come first in [[e-005-values-from-published-sources|E-005]] if they can be had: they cover overtones over the whole Rhodes keyboard, and tine and reed motion.

As for the piano, values are cited one by one; no third-party table is copied ([[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]).
