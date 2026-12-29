---
title: "Hammond organ 04 — Drawbars, busbars and the mix: tempered harmonics, foldback, and why chords don't simply add"
---
# Hammond organ 04 — Drawbars, busbars and the mix: tempered harmonics, foldback, and why chords don't simply add

> [!tip] Builds on
> [[hammond-organ-01-the-tonewheel-generator|01]] (wheel frequencies), [[hammond-organ-03-leakage-crosstalk-and-noise|03]] (wheel outputs). Next: [[hammond-organ-05-key-contacts-and-key-click|05 Key contacts and key click]].

The heart of the Hammond is **additive synthesis in hardware**: each key contributes nine pitches, and nine **drawbars** set how much of each pitch reaches the output. This page connects page 03's wheel outputs to a manual's output, and shows why the result is not quite the textbook additive sum.

## Nine footages

Each manual drawbar set has nine drawbars, named by footage like organ stops ([[pipe-organ-07-ranks-stops-and-scaling|Pipe organ 07]]):

| Drawbar | 16′ | 5⅓′ | 8′ | 4′ | 2⅔′ | 2′ | 1⅗′ | 1⅓′ | 1′ |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Harmonic of the 8′ | ½ (sub-octave) | 1½ (fifth) | 1 | 2 | 3 | 4 | 5 | 6 | 8 |
| Wheel offset from the 8′ (semitones) | −12 | +7 | 0 | +12 | +19 | +24 | +28 | +31 | +36 |
| Drawbar colour on a B-3 | brown | brown | white | white | black | white | black | black | white |

The 8′ of a key with wheel number $n$ uses wheel $n$; the other drawbars use wheels $n + \text{offset}$. A manual of 61 keys (C2–C7 at 8′) therefore starts at wheel 13. Its lowest octave would need wheels 1–12 for the 16′, but on the console those wheels serve only the pedals: the 16′ **folds back** there and repeats the 8′ (the lowest C takes wheel 13 on both, as published from the service manual's table).

## Tempered harmonics

The "harmonics" are **other wheels**, so they are tuned to the Hammond's near-equal temperament ([[hammond-organ-01-the-tonewheel-generator|page 01]]), not to integer multiples of the fundamental:

| Drawbar | Interval above the 8′ | Equal-tempered vs. pure harmonic (cents) |
| --- | --- | --- |
| 5⅓′, 2⅔′ (3rd harmonic and its octave down) | 19 semitones | −1.96 |
| 1⅗′ (5th harmonic) | 28 semitones | +13.69 |
| 1⅓′ (6th harmonic) | 31 semitones | −1.96 |
| 16′, 4′, 2′, 1′ (octaves) | 12, 24, 36 | 0 (exact) |

So a Hammond tone with the 1⅗′ drawbar out is **not periodic**: its fifth "harmonic" is 14 cents sharp, and the waveform changes shape at the mismatch rate — for middle C about 10 Hz with the 1⅗′, about 1 Hz with the 2⅔′ (2 cents of 785 Hz). Where a wheel's own weak harmonic meets another drawbar's wheel, the two beat at that rate. A model that generated each note's harmonics from one oscillator would lose this; a wheel bank keeps it for free.

## Foldback

The top keys' high drawbars would need wheels above 91. Instead, the generator wiring **folds them back** an octave: a contact that should take wheel $m > 91$ takes wheel $m - 12$ (repeatedly if needed). In the top octave and a half of a manual the 1′ (and, higher up, the 1⅓′, 1⅗′, 2′) therefore repeat a pitch already present instead of adding a new one, which is part of why the Hammond's top end is soft. Spinet generators with fewer wheels also fold back the 16′ in the bass ([[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]). Foldback is a fixed **key × footage → wheel** table, built once.

## Busbars, drawbars and the matching transformer

Physically, every key has nine contacts; when the key is down, each contact connects one wheel's wire (through a series **resistance wire**) to one of nine **busbars**, one busbar per footage. Each busbar runs to its drawbar; the drawbar's sliding contact selects one of nine **taps** (0–8) on the **matching transformer**, whose secondary is the manual's output. Roughly:

```text
wheel outputs ẽ_i ──[R_wire]──┐ contact (key down)
                               ├──▶ busbar b (one per footage) ──▶ drawbar d_b ──▶ tap of the matching transformer ──▶ Σ ──▶ manual output
other keys' contacts ──────────┘
```

**Drawbar law.** Each step is roughly **3 dB** in the literature (8 = full, 1 ≈ −21 dB, 0 = off); the real tap ratios are a measurement ([[hammond-organ-12-fitting-to-recordings|page 12]]). Moving a drawbar while playing is a common gesture; on the real instrument the tap changes in steps, with brief contact noise. In the model a drawbar is a gain from a table of nine values, crossfaded over a few milliseconds between steps.

## Why chords don't simply add

A textbook additive organ sums, for every held key, nine sines times nine drawbar gains. The real busbar is a **resistive network**: each closed contact connects a wheel source (with its wire resistance) in parallel with all other closed contacts on the same busbar, into the load of the drawbar and transformer. By Millman's theorem the busbar voltage is

$$
v_b = \frac{\sum_{c \in \text{closed}(b)} G_c\, \tilde e_{w(c)}}{G_\text{load} + \sum_{c \in \text{closed}(b)} G_c} ,
$$

with $G_c$ the conductance of contact $c$'s wire and $w(c)$ its wheel. Two effects follow:

- **Shared wheels do not double.** If two held keys put the same wheel on the same busbar, $\tilde e_w$ appears twice in the numerator but $G_c$ twice in the denominator too: the level rises only a little, not 6 dB. (Two keys that put the same wheel on *different* busbars — C3's 8′ and C2's 4′ — add through the transformer, coherently.)
- **Chords compress.** Every additional closed contact adds to the denominator, so each note gets slightly quieter as more keys are held. Whether this is audible depends on $G_\text{load}$ against $\sum G_c$ — a measurement for the spec's instrument; the model handles it with one division per busbar per sample (or per block, since it changes only at contact events).

The network is **linear** in the wheel signals; only its coefficients change, and only when a contact opens or closes. That keeps the mix cheap ([[hammond-organ-14-computational-cost|page 14]]): per busbar, a running sum over closed contacts and one normalising gain.

**Levels.** The wires are not alike: 10, 15, 24, 34, 50 or 100 Ω by key and drawbar (*tapering*). The low footages are weak at the bottom of the keyboard and strong at the top, the high ones the other way round, which keeps the drawbars in balance over five octaves. From wheel 44 up the generator's transformers and filters add about 6 Ω of their own. The open wheels of ten consoles rise by 5 dB from the middle to wheel 67 and stay there; wires and preamplifier turn that into a fall of about 11 dB at the top, as measured through the keys. The service manual's Table V is no measure of the high wheels: it was taken without the wires, where the busbar loads the filters. Sources and check: [[h-009-key-resistances|H-009]].

## What we have now

A manual: per key nine tempered pitches, the player's drawbar mix, foldback at the top, and a mixing network in which shared wheels and chords behave as on the real thing. The keys still switch instantly; the next page gives them their contacts.
