---
title: "Hammond organ 05 — Key contacts and key click: switching a running sine, nine times, a little apart"
---
# Hammond organ 05 — Key contacts and key click: switching a running sine, nine times, a little apart

> [!tip] Builds on
> [[hammond-organ-04-drawbars-busbars-and-the-mix|04 Drawbars, busbars and the mix]]. Next: [[hammond-organ-06-percussion|06 Percussion]].

The Hammond has no envelope: a key connects running wheels, and that is the attack. The connection is mechanical, nine springy contacts wiping onto nine busbars, and the result is **key click** — a short, bright transient that the designers considered a defect and players came to rely on. This page models it.

## What happens when a key goes down

1. The key pushes a comb of **nine contact springs**, one per footage, towards the busbars. The springs and busbars are not perfectly aligned, so the contacts **close at different moments**, spread over a few milliseconds depending on how fast the key moves and how the busbars are adjusted.
2. Each contact **bounces** for a short time before it settles, and its contact resistance falls from open to closed over a short wipe; on a dirty contact it fluctuates.
3. Each closure connects a wheel whose signal is **at an arbitrary point of its cycle**. Switching a sine on at a non-zero value is a step; switching it on at any point is at least a kink. Steps and kinks are broadband: a click, filtered by the matching transformer, the vibrato line and the preamp that follow.
4. The **release** is the same in reverse: contacts open one by one, with bounce, cutting the sines off mid-cycle — a release click, usually softer.

So the click depends on the drawbars (more and higher drawbars, more click — the 1′ is notorious), on which wheel phases happen to meet the contacts (it differs on every keypress, as it should), and on the speed of the key.

## Measured

Moro, McPherson and Sandler, "Dynamic temporal behaviour of the keyboard action on the Hammond organ and its perceptual significance" (J. Acoust. Soc. Am. 142, 2017, CC BY 4.0) recorded the position of eight keys of a 1967 C-3 and the state of all nine contacts, about 800 presses each:

- **Order.** The contacts touch within about 1.3 mm of travel, in an order that stays the same for a key. On the upper manual the 1′ is always first and the 16′ always last; on the lower manual the 2′ is first and the 16′ last. So the spread is 1.3 mm over the key's speed: 9 ms at 0.15 m/s, 3 ms at 0.4, 1 ms at 1.3.
- **Bounce.** Each contact opens and closes a dozen times or more, tens of microseconds each, in two or three bursts. This lasts 1–2.5 ms for the slowest keys and about 3 ms from 0.4 m/s up.
- **Late bounce.** A fast white key rebounds from the keybed and shakes contacts loose again, some milliseconds later; first the outer ones (16′, 5⅓′, 1⅓′, 1′), above 1.2 m/s most of them. The black keys did not do it.
- **Touch.** A pressed and a struck key of equal speed differ, since the pressed one is faster at the bottom. MIDI has one number for both, so the engine cannot tell them apart.
- Listeners could tell the kinds of touch apart by the click alone.

The engine follows the first three. Estimates remain: the scale from MIDI velocity to 0.15–1.7 m/s, the chance of late bounces, the rest of the lower manual's order, the pedals, and the **release**, which they did not analyse.

## As a model

Per key and contact $c$ (nine per key), on a key-down event at time $t_0$:

- a **closure time** $t_c = t_0 + \delta_c$, with $\delta_c$ drawn from a fitted distribution: a per-instrument mean spread per busbar (the busbars' adjustment) plus a random part; the spec may let velocity shorten the spread, standing in for key speed;
- a **bounce** pattern: a few short open/closed intervals within the first millisecond or two after $t_c$, from a fitted distribution;
- a **wipe**: the contact's conductance $G_c$ ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]) ramps from 0 to its closed value over a few tens of microseconds, with optional noise for dirty contacts.

The contact's conductance $G_c(t)$ then enters the busbar mix of page 04 directly. Because the mix is $\sum G_c \tilde e_w / (G_\text{load} + \sum G_c)$, nothing else is needed: the click is the **switching of the running wheel** itself, not an added sample. The same goes for release.

A cheaper behavioural variant, used by several emulations, replaces the busbar network by a gain ramp per contact of a fraction of a millisecond plus a short **noise burst** shaped like the measured click. It loses the dependence of the click on the wheel phase and the drawbars, which is exactly what makes the real one vary.

## Aliasing

A step at an arbitrary instant has energy far above Nyquist; sampled naively, the click aliases into a different, grainier noise, and its timing is quantised to the sample grid. Two remedies, to be compared:

- **Band-limited steps** (BLEP): at each switching instant, add a precomputed band-limited correction residual scaled by the jump in the busbar signal (and a BLAMP for the kink). Exact sub-sample timing, cost only at events.
- **Oversampling the mix** (2–4×) around contact events only, since between events the busbar sum is smooth.

Either way the click is computed at sub-sample time, so a contact closing 0.3 samples into a block is not rounded to the next sample.

## Dirty contacts

On an old instrument some contacts are oxidised or bent: a footage of one key may drop out intermittently, crackle while the key moves, or come in late. These are per-contact defects; the model can draw them from an *age* setting ([[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]) and keep them fixed per instance, so that the same key behaves the same way all evening, as a real one does.

## What we have now

Keys that switch the running wheels as the real contacts do: nine closures spread over milliseconds, with bounce, a click that changes with drawbars and phase, and a release click. Next: the one feature of the Hammond that does have an envelope.
