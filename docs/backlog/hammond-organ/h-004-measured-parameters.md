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

**Contradiction resolved 2026-12-23:** a C-3's preamplifier was measured brighter than the circuit computed here. Other measurements show why: it depends on what feeds the preamplifier and on the tone control ([[hammond-organ-08-preamp-expression-and-overdrive|08]]). The circuit stays; the tone control is new.

**Wheel levels again, 2026-12-23:** from the generators of ten consoles and with each contact's wire, instead of Table V for wheels 13 and up; this also replaces the estimate for wheels 44–70 ([[h-009-key-resistances|H-009]]).

**Still estimates**, because no source found gives them:

- *Console:* the busbars' load; the pedal choke; percussion level, soft level and how far the drawbars go down; the contacts' release and the pedals' contacts.
- *Generator:* second harmonic, the pedal wheels' profile, how much leakage grows with age, the wobble at the main shaft's rate (measured, not modelled).
- *Amplifiers and Leslie:* valve bias and sag, the expression pedal between its ends, hum, drum directivity, voicing of horn and woofer, cabinet walls.

They need a real organ or recordings that pass [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]. Fitted values then go into a model file with Julia golden vectors ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]); until then there are none.

**Done when:** Each constant names its source, and the Rust engine passes Julia golden vectors per stage.
