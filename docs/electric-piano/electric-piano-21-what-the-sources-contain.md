---
title: "Electric piano 21 — The sources in short: what each contains, what was taken, what is still unread"
---
# Electric piano 21 — The sources in short: what each contains, what was taken, what is still unread

> [!important] What this page is for
> So that nobody has to read the papers and manuals again. It says **where each source's content now lives**, adds the figures that had no page yet, and names what a source does **not** contain, so that it is not searched twice. Verdicts per value: [[electric-piano-15-parameters-and-sources|page 15]]. Circuits: [[electric-piano-20-circuits-and-component-values|page 20]].

## Where to find what

| Question | Page |
| --- | --- |
| Rhodes and Wurlitzer: every figure with its verdict | [[electric-piano-15-parameters-and-sources\|15]] |
| Clavinet: string, tangent, release, pickups, cost | [[electric-piano-16-the-clavinet-string-tangent-and-anvil\|16]]–[[electric-piano-19-the-clavinet-fitting-real-time-and-cost\|19]], and below |
| Component values of all amplifiers | [[electric-piano-20-circuits-and-component-values\|20]] |
| Free recordings, their quality and licences | [[electric-piano-12-fitting-to-recordings\|12]], `training/data-sources.toml` |
| Harmonics and decays measured on a Rhodes | `training/results/epiano/`, [[e-015-note-analysis-bars-and-pickups\|E-015]] |
| Values used in the first two models, each with its source | `training/src/epiano/PublishedPianos.jl`, and `[[values]]` in the model files |

## Rhodes: what the manual's charts say

**Tine lengths** [RSM fig. 6-2]. The chart draws the cut length of every tine as a bar. Measured in the scan and scaled so that the longest is 157 mm ([SH11]), it gives (*derived*):

| Tone bar | 1–8 | 12 | 16 | 20 | 24 | 28 | 32 | 36 | 40 | 44 | 48 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| MIDI key | 21–28 | 32 | 36 | 40 | 44 | 48 | 52 | 56 | 60 | 64 | 68 |
| Length (mm) | 157 | 142 | 127 | 112 | 102 | 91 | 81 | 72 | 66 | 59 | 54 |

| Tone bar | 52 | 56 | 60 | 64 | 68 | 72 | 76 | 80 | 84 | 88 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| MIDI key | 72 | 76 | 80 | 84 | 88 | 92 | 96 | 100 | 104 | 108 |
| Length (mm) | 47 | 44 | 40 | 36 | 32 | 28 | 26 | 23.5 | 21 | 19 |

Good to about 1 mm. Two checks against others: [SH11] gives 18 mm for the shortest, where this reading has 19; [AAU] read 156.4 and 22.6 mm for tone bars 8 and 80 from the same chart, where this one has 157 and 23.5.

**The tip mass follows from the lengths** (*derived*). A steel cantilever of 1.905 mm wire ([RSM ch. 7]) and these lengths, with a speed of sound of 5050 m/s in the bar, would sound at 55 Hz instead of 41 at E1. The tuning spring makes up the difference: a tip mass of about 0.18 bar masses at E1 and E2, 0.14 at E3, 0.09 at E4, 0.03 at E5, about none at E6. **At the top it breaks down:** the bare tine of E7 would sound at 2.4 kHz, below its 2.6, which no added mass can mend. An error of 1 mm in the length is 9 % of the pitch there, and the free length may be shorter than the cut one. In the bass the estimate is close to the 0.19–0.23 that one key's overtones give (page 15), and the trend says that the mass **falls towards the treble**, while the first model assumes 0.21 everywhere. With 1.5 mm wire [SH11] the bass would leave the spring only 0.02 bar masses, and everything from E3 up would sound too low, so 1.5 mm does not fit this chart. The taper at the base, and what counts as the clamp, are neglected. To be used in [[e-009-bar-pickup-reference-model|E-009]] or [[e-016-fit-the-rhodes|E-016]].

**Tuning** [RSM ch. 5]: the factory tunes to **equal temperament, not stretched**. For those who want it the manual offers a stretch: −20 cents at A0, −8 at A1, −3 at A2, −2 at A3, 0 at A4, +2 at A5, +6 at A6, +23 at A7, +30 at C8. That belongs to the setup controls ([[e-024-voicing-setup-and-age|E-024]]), not to the model.

## Rhodes: measured decays

$Q$ of one 1974 Stage 88 [SH11]: E♭2 949, E♭3 731, E♭4 1520, E♭5 2175, E♭6 1761; in the middle B3 1101, C4 1238, D♭4 1040, D4 1156 (some of these with a modified tonebar, which the author found to make no difference). With $T_{60} = \ln(1000)\,Q/(\pi f)$ the four middle keys give 8.3–10.4 s. $Q$ jumps from key to key by a quarter, so a smooth line through five keys is a mean, not a measurement.

## Clavinet: the figures of [G13] not on pages 16–19

Gabrielli, Välimäki, Penttinen, Squartini and Bilbao, EURASIP J. Adv. Signal Process. 2013:103, open access under CC BY 2.0. One Hohner D6 in a semi-anechoic room, recorded at its output and with a microphone.

- **Inharmonicity** $B$, their table 1: F1 $5\cdot10^{-4}$, A1 $2\cdot10^{-4}$, D3 $9\cdot10^{-5}$ below and $10^{-4}$ above the change from wound to plain strings (between the 23rd and the 24th key), F5 $9\cdot10^{-5}$, E6 $8\cdot10^{-5}$; linear between them. Measured on eight keys from partials 2–7.
- **Spectrum:** the second partial is always more than 3 dB above the first, the third often above the second. On A2 the pickup's comb takes out every fifth partial (first notch near 544 Hz).
- **Ripple in the decays:** $T_{60}$ varies over the partials with a period of two to three partials.
- **Strike pulse,** a fit to the pickup's output, joined with its mirror image: $f(x) = -2.69\cdot10^{-8}x^6 + 2.53\cdot10^{-6}x^5 - 9.54\cdot10^{-5}x^4 + 1.74\cdot10^{-3}x^3 - 1.44\cdot10^{-2}x^2 + 4.50\cdot10^{-2}x - 3.50\cdot10^{-2}$, $x$ in samples, then stretched to $N = f_s\,d/v$, with $v$ = 1–4 m/s linear in MIDI velocity. **$d$ is not given,** nor the range of $x$. By its own words it is a description of the output, not of the force; our contact model ([[e-007-spike-clavinet-string|E-007]]) does not use it.
- **Pickup curve,** a simulation: the flux falls from 0.0795 T at the pickup to about 0.074 T at 1.5 cm, close to an exponential. As a polynomial in the displacement they print $0.7951,\ -1.544,\ 181.8,\ -9508,\ 1.817\cdot10^5$ for $x^0$ to $x^4$. With $x$ in metres and 0.07951 as the first it reproduces their figure 13 (0.0795 T at 0, 0.0744 T at 1.5 cm), so the printed 0.7951 is probably a misprint (*derived*). The constant is not heard, as the output is the derivative. A horizontal motion gives 25 dB less than a vertical one. The string moves at most 1 mm peak to peak.
- **Release:** three semitones down on every key. **Knock:** one sample for all keys, below 1.2 kHz.
- **Listening:** their factor for telling model and recording apart is 53 % on average and 58 % for those who know the instrument, where 50 % is guessing.
- **Not in the paper:** string lengths, gauges, tension, the pickups' distances in millimetres, the way of the tangent, the force of a held key, damping by the yarn, the mute.

[Tillman 1999/2004] adds the switch positions and that the preamp is unshielded. The **owner's manual** adds: output 100 mV; the pitch depends on the key's pressure; the slider is meant for its end positions; the strings are rather slack; tuning pins about an octave to the left of their keys.

## Wurlitzer: the little there is

[WSM] and the parts makers' guides are on page 15. From the guides on voicing: a reed resting inside the slot, not centred between the plate's sides, gives a strong unwanted harmonic; bending the plate up or down against the reed changes each note's timbre; the hammer's strike point is set by feel, by warming its glue. Tuned to within −2 and +3 cents. Nobody gives a figure for the slot, the reeds' lengths or the solder.

## Simulations: numbers that are nobody's measurement

Useful as orders of magnitude, never as a source for a parameter:

- [AAU]: hammer 11 g, 4 m/s at most, contact force $1.5\cdot10^{11}\,x^{2.8}$ N with hysteresis, damper as a spring of 100 N/m with 0.5 kg/s. It lengthens the tines to tune them, and its pickup is a filter with a tanh.
- [F15]: hammer 5 g; flux through the coil falling with the cube of the distance; a passive (port-Hamiltonian) scheme. No comparison with an instrument.
- [PM17b]: finite elements for both pickups. Three findings: tine and reed move nearly in sines, the timbre comes from the pickup, and both curves are lopsided. The figures have no scales.

## Read, and of no use here

[NIME 2012] (Shear and Wright, the second paper: sustaining tines by feedback; no new parameters) · Prokop, Brno (new shapes of tines, plucked; qualitative) · Batchelor et al. 2024 (guitar pickups and wire gauges).

## Exist, and not read

| Source | Why it matters | State (2026-12-24) |
| --- | --- | --- |
| **[G20]** Gabrielli et al. 2020, JASA, the Rhodes | overtones over the whole keyboard, pickup model | no free copy found |
| **[PM17]** Pfeifle & Münster 2017, book chapter | motion of tine and reed with scales | no free copy found |
| Pfeifle, DAFx-17, the Wurlitzer | reed and capacitance model | open, but the server sends no PDF |
| Remaggi et al., DAFx-12, the Clavinet's pickup | pickup distances and impedance | the server sends another paper under its name |
| Bilbao & Rath, AES 128 (2010), the Clavinet | a contact model | not free |
| d'Alessandro 2010, JASA, the clavichord | tangent motion and pressure, for want of Clavinet figures | not tried |

The first two are on the maintainer's list. When one arrives, add its figures to page 15 or here and strike it from this table.
