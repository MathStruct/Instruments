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
- **Level compensation.** With volume *normal*, the drawbar tone is lowered by a few dB so that the percussion stands out; with *soft*, percussion is quieter and the drawbars stay at full level. *Fast* decay with *normal* volume is again slightly louder (the keyer's charge is the same, released faster).

Decay times quoted for the real circuit are of the order of **0.2–0.3 s** (fast) and **1 s** (slow) to near silence; the exact time constants, levels and the drawbar attenuation are measurements for the spec's instrument ([[hammond-organ-12-fitting-to-recordings|page 12]]).

## As a model

```text
upper-manual key state ──▶ "all keys up" detector ──▶ envelope state: armed / decaying
                                                          │ g(t) = A·exp(−(t−t_0)/τ)   (τ fast or slow)
key-down contacts of the 4′ or 2⅔′ footage ──▶ percussion busbar ──▶ × g(t) ──▶ added to the manual output
1′ drawbar gain ─────────────────────────────▶ 0 while percussion is on
drawbar sum ─────────────────────────────────▶ × compensation (normal volume)
```

- The percussion busbar is mixed like a drawbar busbar (page 04), with its own key contacts, so percussion keeps its own click.
- The envelope is one state per manual; its trigger is a block-accurate key event at sample offset, its decay one multiply per sample.
- The capacitor does not recharge instantly. If the player releases and re-strikes very quickly, the percussion comes back weaker; a recharge time constant (tens of milliseconds) models it.

## What we have now

A complete keyed tone: drawbars, click, and percussion with its single trigger, shared envelope and the missing 1′. Next: the stage that every manual signal passes through before the amplifier.
