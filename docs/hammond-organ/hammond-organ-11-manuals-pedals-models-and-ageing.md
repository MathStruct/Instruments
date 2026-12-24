---
title: "Hammond organ 11 — Manuals, pedals, models and ageing: from one generator to an instrument"
---
# Hammond organ 11 — Manuals, pedals, models and ageing: from one generator to an instrument

> [!tip] Builds on
> pages [[hammond-organ-01-the-tonewheel-generator|01]]–[[hammond-organ-10-the-leslie-cabinet-and-microphones|10]]. Next: [[hammond-organ-12-fitting-to-recordings|12 Fitting to recordings]].

The pages so far followed one signal path. A console Hammond has **three keyboards** on one generator, controls that a player uses constantly, and a history: many models, and instruments that have aged for sixty years. This page collects what the spec has to decide about the instrument as a whole.

## The console: two manuals and pedals

On a B-3 / C-3:

- **Upper (swell) and lower (great) manual**, 61 keys each, C2–C7 at 8′, each with its own contacts and busbars ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]); both draw on the **same 91 wheels**. A note held on both manuals uses the same wheels twice, coherently — no chorus between manuals.
- **Drawbar sets.** Each manual has **two sets of nine drawbars**, selected by the preset keys.
- **Preset keys.** The lowest octave left of each manual is twelve reverse-coloured keys that latch: **C** cancels (silence), **C♯ to A** select nine **fixed presets** wired on a panel at the back (changeable with a screwdriver, not from the console), **A♯** and **B** select the two drawbar sets. Percussion works only on the upper manual's **B** ([[hammond-organ-06-percussion|page 06]]). Pressing two preset keys at once, or between two, gives a mix or silence on the real instrument; the model needs only the latched choice. The engine has the nine fixed tones as the factory set them (service manual, table IV) and one drawbar set per manual ([[h-007-the-rest-of-the-console|H-007]]).
- **Pedalboard**, 25 notes from C1 (16′ = wheel 1), with **two drawbars, 16′ and 8′**. Each pedal drawbar is a **fixed mixture of several wheels** (a fundamental with some upper harmonics) rather than one wheel, to give the pedal bass presence. The pedals share the lower manual's matching transformer and get the vibrato when that manual does (service manual, figure 24 and the B-3 schematic). Their wheels and resistors are documented there too; the choke in the 16′ is not.
- **Controls**: vibrato on/off per manual and the V/C selector ([[hammond-organ-07-vibrato-and-chorus-scanner|page 07]]), the four percussion tablets, the expression pedal, *Start* and *Run*, the Leslie's speed switch.

For a plugin, this maps to **three key ranges** (MIDI channels or keyboard splits), about **30 drawbars** as continuous parameters with a stepped law, switches, the expression as a controller, and the Leslie speed on a switch or sustain-pedal controller. The real instrument ignores **velocity**; the spec decides whether velocity does nothing or stands in for key speed (contact spread, [[hammond-organ-05-key-contacts-and-key-click|page 05]]).

## Model variants

| | B-3 / C-3 / A-100 | Spinets (M-3, M-100, L-100 …) |
| --- | --- | --- |
| Generator | 91 wheels | fewer; complex wheels and foldback in the bass differ |
| Manuals | 2 × 61 keys | 2 × 44 keys, offset |
| Drawbars | 2 sets × 9 per manual | 9 on the upper, fewer on the lower |
| Pedals | 25, two drawbars | 12–13 |
| Percussion, vibrato | yes, scanner | varies by model |
| Amplification | external Leslie (A-100: built-in amplifier and speakers, reverb) | built-in amplifier and speaker |

One engine with a different **generator table** (wheel list, foldback, key → wheel map), keyboard ranges and amplification stage covers them; the spec decides which ones to ship. A Leslie type (122 / 147, other horn and drum speeds) is a separate choice.

## Ageing and variation

No two Hammonds sound alike, and most recordings that define the sound were made on instruments that were already old. What changes with age:

| What | Effect | Where |
| --- | --- | --- |
| Filter and coupling capacitors drift and leak | wheel levels change, filters detune, more leakage | [[hammond-organ-02-the-tonewheel-and-its-pickup\|02]], [[hammond-organ-03-leakage-crosstalk-and-noise\|03]] |
| Contacts oxidise and bend | louder, more irregular click; crackle; drop-outs; late footages | [[hammond-organ-05-key-contacts-and-key-click\|05]] |
| Generator lubrication, bearings | mechanical noise, wheel flutter | [[hammond-organ-01-the-tonewheel-generator\|01]] |
| Valves wear | less gain, earlier and different distortion, more hiss | [[hammond-organ-08-preamp-expression-and-overdrive\|08]] |
| Leslie belts and motors | slower, uneven rotor speeds, longer speed changes | [[hammond-organ-10-the-leslie-cabinet-and-microphones\|10]] |
| Scanner wear | noisier vibrato | [[hammond-organ-07-vibrato-and-chorus-scanner\|07]] |

The model can expose this as an **age** (or *condition*) control that interpolates the fitted parameters between a clean and a worn state and draws per-instance defects (which contacts are dirty) from a seed, so a preset sounds the same each time it is loaded. Whether that is one control or several (*leakage*, *click*, *noise*) is a spec question ([[hammond-organ-00-overview|page 00]], question 5).

## What we have now

The whole instrument as a player meets it — keyboards, presets, controls, variants, condition. The remaining pages are about getting its parameters and computing it in real time.
