---
title: "H-004 — Replace the estimates by documented or measured values"
---
# H-004 — Replace the estimates by documented or measured values

**Status:** in progress · **Scope:** julia, data · **Depends on:** H-002

**What:** Everything marked *estimate* in the crate gets a documented or measured value.

**Done 2026-12-23**, from the consoles' service manual (HO-495, restored scan, Internet Archive item HSM4952016) and three papers:

| Value | Source |
| --- | --- |
| vibrato line, taps, chorus ([[hammond-organ-07-vibrato-and-chorus-scanner\|07]]) | Werner, Dunkel, Germain, DAFx-16 |
| scanner speed, 412 rpm | service manual |
| percussion decay, recharge, +50 % when fast, coupling, after the vibrato ([[hammond-organ-06-percussion\|06]]) | service manual |
| preamplifier response, closed expression pedal ([[hammond-organ-08-preamp-expression-and-overdrive\|08]]) | service manual |
| wheel levels 1–12, scatter ([[hammond-organ-04-drawbars-busbars-and-the-mix\|04]]) | service manual, Table V |
| tone control ([[hammond-organ-08-preamp-expression-and-overdrive\|08]]) | service manual; checked against two organs |
| wheels of the manuals and pedals, pedal resistors, pedals with the lower manual's vibrato | service manual |
| closing order and spread of the contacts, bounce, late bounce ([[hammond-organ-05-key-contacts-and-key-click\|05]]) | Moro, McPherson, Sandler, JASA 2017, read from figures |
| horn directivity ([[hammond-organ-09-the-leslie-rotors\|09]]) | Smith, Serafin, Abel, Berners, DAFx-02, read from a figure |

From recordings (list, licences and method: [[hammond-organ-12-fitting-to-recordings|12]]):

| Value | Source |
| --- | --- |
| gear of E, 69/67 instead of 103/100 ([[hammond-organ-01-the-tonewheel-generator\|01]]) | two M-100 organs |
| which wheels leak into which ([[hammond-organ-03-leakage-crosstalk-and-noise\|03]]) | one M-100 note, CC0 |
| wobble of all wheels in amplitude and phase; it was only on wheels up to 16 teeth, at most 1 % | the same: two wheels |
| third harmonic, −57 dB instead of −40 dB | the same: one wheel |

These rest on one or two wheels of one spinet organ; a console may differ.

**Checked against measurements, 2026-12-26** (nothing had to change):

| Value | Engine | Measured |
| --- | --- | --- |
| noise below one 8′ drawbar at middle C | 49 dB at the default *Noise* of 30 %, 38 dB at 100 %; 40 to 80 % covers the measured range | 40 to 46 dB on a B-3 at its preamplifier, pedal down: 24 mV before a repair, 13 mV after it, against 2.5 V ([M. Michalzik](https://www.bymm.de/documents/24/De_Humming_a_B3_V1_12b.pdf)) |
| noise with the pedal closed | unchanged | only 8.5 dB less (the same, before the repair) |
| percussion soft against normal | half | 1.5–2.8 V against 3.0–5.5 V, L-100 ([service manual of the L series](https://archive.org/details/hammond_lseries-sm)) |

The L-100's manual also gives its percussion as 1.5 to 3.4 times the level of its lowest key with one drawbar. That is another preamplifier and another wheel, so it says little about the consoles.

**Contradiction resolved 2026-12-23:** a C-3's preamplifier was measured brighter than the circuit computed here. Other measurements show why: it depends on what feeds the preamplifier and on the tone control ([[hammond-organ-08-preamp-expression-and-overdrive|08]]). The circuit stays; the tone control is new.

**Wheel levels again, 2026-12-23:** from the generators of ten consoles and with each contact's wire, instead of Table V for wheels 13 and up; this also replaces the estimate for wheels 44–70 ([[h-009-key-resistances|H-009]]).

## Checked against Julia, 2026-12-24

`training/src/organ/TonewheelOrgan.jl` computes four stages by other methods than the engine, and `training/scripts/h004_tonewheel.jl` writes the results to `crates/tonewheel-organ/tests/golden.safetensors`. They show that the engine computes its model, not that the model is right.

| Stage | How Julia does it | Largest difference at 48 kHz |
| --- | --- | --- |
| preamplifier, five channels | nodal analysis of the list of parts | 0.3 % at 2 kHz, 1.3 % at 4 kHz, 8 % at 8 kHz (bilinear transform) |
| vibrato line and scanner, V1–C3 | the same, read by the turning scanner | 0.1 % at 1 kHz, 2.2 % at 3 kHz |
| both rotors with their echoes | solves for the moment each sound was sent out | 1.8 % at 200 Hz, 4.6 % at 1 kHz: the engine takes the rotor's present place |
| both valve stages, harmonics 1–8 | 64 times the sample rate | 0.02 % |

**Fault found by it:** the echo of the side wall also reached microphones that stand beyond that wall. This was so with the default microphones: their mirrored source was too close, its delay was cut off at zero, and it added about 3 dB. Where a microphone met the mirrored source (distance 0.50 m, spread 1) the sound rose to 528 times its usual peak. Now a side wall reflects only to a microphone in front of it, fading out over the last 5 cm, and no source counts as nearer than 10 cm; the loudest place is 1.7 times the usual one (`no_place_of_the_microphones_makes_a_spike`). The speaker's level went up by 3 dB, so that the loudness stays. **The default sound of the rotary speaker therefore changed a little;** the maintainer decided to keep it (2026-12-24).

**Still estimates**, because no source found gives them:

- *Console:* the busbars' load; the pedal choke; percussion level and how far the drawbars go down; the contacts' release and the pedals' contacts.
- *Generator:* second harmonic, the pedal wheels' profile, how much leakage grows with age, the wobble at the main shaft's rate (measured, not modelled).
- *Amplifiers and Leslie:* valve bias and sag, the expression pedal between its ends, how hum and hiss share the noise, drum directivity, voicing of horn and woofer, cabinet walls.

They need a real organ or recordings that pass [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]. Fitted values then go into a model file ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]); until then there is none. Not compared with Julia: generator, contacts, percussion envelope, expression pedal.

**Done when:** Each constant names its source, and the Rust engine passes Julia golden vectors per stage.
