---
title: "Hammond organ 06 — Percussion: a single-triggered, decaying harmonic on the upper manual"
---
# Hammond organ 06 — Percussion: a single-triggered, decaying harmonic on the upper manual

> [!tip] Builds on
> [[hammond-organ-04-drawbars-busbars-and-the-mix|04]] (busbars), [[hammond-organ-05-key-contacts-and-key-click|05]] (contacts). Next: [[hammond-organ-07-vibrato-and-chorus-scanner|07 Vibrato and chorus scanner]].

Introduced with the B-3 and C-3 in the mid-1950s, **harmonic percussion** gives the upper manual a struck attack: a second or third harmonic that sounds at the start of a note and dies away while the drawbar tone sustains. It is the only envelope in the instrument, and its quirks are as much part of the sound as the envelope itself.

## The controls

Four tablets on the console, acting on the upper manual only and only when its **B preset key** (the second drawbar set, [[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]) is selected:

| Tablet | Positions | Effect |
| --- | --- | --- |
| Percussion | on / off | |
| Volume | normal / soft | percussion level; *normal* also lowers the drawbar tone |
| Decay | fast / slow | how quickly the percussion dies away |
| Harmonic selector | second / third | the 4′ or the 2⅔′ pitch of each key |

## How it behaves

- **Source.** The percussion tone of a key is the wheel of its **4′** (second) or **2⅔′** (third) footage, keyed through a separate path. Its pitch is therefore tempered like the drawbars ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]).
- **One envelope for the manual.** A capacitor is charged while no key is down and discharges through the percussion keyer when the first key goes down: all notes struck together share **one exponential decay**.
- **Single trigger.** The capacitor recharges only when **all keys of the upper manual are up**. Notes played legato — a new key pressed before the last is released — get **no percussion**; detached notes get it. Organists play with this: legato lines without attack, staccato chords with it.
- **The 1′ busbar.** The percussion keying uses the upper manual's **1′ busbar**, so with percussion on, the **1′ drawbar is silent**. Setting the 1′ drawbar and switching percussion on is a common mistake, and a model must reproduce it.
- **Level compensation.** With volume *normal*, the drawbar tone is lowered by a few dB so that the percussion stands out; with *soft*, percussion is quieter and the drawbars stay at full level. *Fast* decay starts about 50 % louder, to keep the same effective loudness.

**The circuit**, from the consoles' service manual (HO-495; restored scan on the Internet Archive, item HSM4952016), amplifier AO-28: C31 (0.33 µF) discharges through R58 (4.7 MΩ), with R57 (1.5 MΩ) beside it when *fast*. The time constants are **0.38 s** and **1.55 s**. The control tube's grid drifts from about 10 V above cut-off to cut-off, so the gain follows the capacitor nearly in proportion: the manual's own two figures, 50 % more output for the higher starting voltage of *fast*, give an exponent of 1.07. That is 20–25 dB down after 1 s and 4.5 s, which agrees with what owners report as "gone" (about 1 s; 4 to 5 s). An earlier version of this page gave 0.2–0.3 s and 1 s, without a source. Recharge goes through 104 kΩ: 34 ms.

The percussion joins **after the vibrato**, at the grid of the second preamplifier stage, through a coupling network with its peak near 400 Hz: vibrato and chorus never touch it. Open: its level against the drawbars (transformer ratios are not published) and how far the drawbars go down; the printed 3.9 MΩ of R1 would lower them by more than 20 dB, which contradicts the text ("musically balance").

## As a model

```text
upper-manual key state ──▶ "all keys up" detector ──▶ envelope state: armed / decaying
                                                          │ g(t) = A·exp(−(t−t_0)/τ)   (τ fast or slow)
key-down contacts of the 4′ or 2⅔′ footage ──▶ percussion busbar ──▶ × g(t) ──▶ added after the vibrato
1′ drawbar gain ─────────────────────────────▶ 0 while percussion is on
drawbar sum ─────────────────────────────────▶ × compensation (normal volume)
```

- The percussion busbar is mixed like a drawbar busbar (page 04), with its own key contacts, so percussion keeps its own click.
- The envelope is one state per manual; its trigger is a block-accurate key event at sample offset, its decay one multiply per sample.
- The capacitor does not recharge instantly. If the player releases and re-strikes very quickly, the percussion comes back weaker; a recharge time constant (tens of milliseconds) models it.

## What we have now

A complete keyed tone: drawbars, click, and percussion with its single trigger, shared envelope and the missing 1′. Next: the stage that every manual signal passes through before the amplifier.
