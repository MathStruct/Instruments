---
title: "H-004 — Replace the estimates by documented or measured values"
---
# H-004 — Replace the estimates by documented or measured values

**Status:** in progress · **Scope:** julia, data · **Depends on:** H-002

**What:** Everything marked *estimate* in the crate gets a documented or measured value.

**Done 2026-12-23**, from the consoles' service manual (HO-495, restored scan, Internet Archive item HSM4952016) and two papers:

| Value | Source |
| --- | --- |
| vibrato line, taps, chorus ([[hammond-organ-07-vibrato-and-chorus-scanner\|07]]) | Werner, Dunkel, Germain, DAFx-16 |
| scanner speed, 412 rpm | service manual |
| percussion decay, recharge, +50 % when fast, coupling, after the vibrato ([[hammond-organ-06-percussion\|06]]) | service manual |
| preamplifier response, closed expression pedal ([[hammond-organ-08-preamp-expression-and-overdrive\|08]]) | service manual |
| wheel levels 1–43 and 71–91, scatter ([[hammond-organ-04-drawbars-busbars-and-the-mix\|04]]) | service manual, Table V |
| wheels of the manuals and pedals, pedal resistors, pedals with the lower manual's vibrato | service manual |
| horn directivity ([[hammond-organ-09-the-leslie-rotors\|09]]) | Smith, Serafin, Abel, Berners, DAFx-02, read from a figure |

**Still estimates**, because no source found gives them:

- *Console:* the busbars' load; the level of wheels 44–70 against 1–43; the pedal choke; percussion level, soft level and how far the drawbars go down; contact spread and bounce.
- *Generator:* harmonics of the wheels, eccentricity, leakage.
- *Amplifiers and Leslie:* valve bias and sag, the expression pedal between its ends, hum, drum directivity, voicing of horn and woofer, cabinet walls.

They need a real organ or recordings that pass [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]. Fitted values then go into a model file with Julia golden vectors ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]); until then there are none.

**Done when:** Each constant names its source, and the Rust engine passes Julia golden vectors per stage.
