---
title: "Electric piano 02 — The Rhodes tine and tonebar: a lopsided tuning fork"
---
# Electric piano 02 — The Rhodes tine and tonebar: a lopsided tuning fork

> [!tip] Builds on
> [[electric-piano-01-the-clamped-bar|01 The clamped bar]], [[piano-07-unisons-and-coupled-strings|Piano 07]] (coupled oscillators). Next: [[electric-piano-03-the-hammer-and-the-strike|03 The hammer and the strike]].

Harold Rhodes's sound generator is a **tuning fork with unequal prongs**. One prong is the **tine**, a thin, round steel rod that the hammer strikes and the pickup listens to. The other is the **tonebar**, a heavier bent steel bar. The tine is pressed into a block screwed to the tonebar, and the assembly sits on rubber grommets on a rail (the *harp*). The tonebar is tuned close to the tine's fundamental, so the two vibrate together.

## Two coupled oscillators

On its own the tine would lose its energy into the mounting fairly quickly. Coupled to a tonebar tuned near its own frequency, it behaves like the two strings of a piano unison ([[piano-07-unisons-and-coupled-strings|Piano 07]]):

- The pair has **two modes** near the fundamental, in which tine and tonebar move in phase and in antiphase, at slightly different frequencies $f_+$ and $f_-$.
- The hammer excites the tine, and energy **flows into the tonebar and back**. The heavy, lightly damped tonebar acts as a **reservoir**, so the tine keeps sounding long after an uncoupled tine would have stopped. That is the Rhodes' **sustain**.
- The pickup sees only the tine. Its tip motion is the sum of the two modes, each with its own decay and its own weight at the tine tip. The result is a **two-stage decay** (a faster initial drop, then a long tail), and possibly a slow **beat** if the two modes are far apart. The piano's unisons show the same two features.

How well the tonebar is tuned to the tine matters audibly. A mistuned tonebar gives a shorter sustain, a dull or "dead" note, or an audible beat. Technicians adjust it as part of a setup.

**As a model:** two modal resonators for the fundamental instead of one, each with frequency, decay and tip weight fitted per key ([[electric-piano-12-fitting-to-recordings|page 12]]). The coupled two-mass system is useful for understanding and for an *age* or *setup* control (detuning the tonebar), but the engine needs only the two resulting modes, as the piano engine keeps its coupled strings in modal form.

## The tuning spring

Each tine carries a small **tuning spring**, a coil of wire wound tightly on the tine. Sliding it towards the tip adds mass where the tine moves most and lowers the pitch; sliding it towards the clamp raises it. It is the tip mass of [[electric-piano-01-the-clamped-bar|page 01]], with an adjustable position. Coarse tuning is the tine's length, set at the factory. Since the spring lowers $f_1$ more than the upper modes, it also stretches the ratio of the ping to the fundamental a little, differently for every key.

## The upper modes: the ping

The tine's second bending mode, at about 6–7 times the fundamental depending on the spring, gives the short metallic **ping** at the start of each note. It decays much faster than the fundamental, within some tens to hundreds of milliseconds (*about*). The tonebar has upper modes too, but they are far from the pickup and couple to the tine weakly; whether they are audible in the pickup signal is for measurement to decide.

## Across the keyboard

| Region | Tine | Sound |
| --- | --- | --- |
| Bass | long, thick tines, large tonebars | longest sustain, ~10 s or more (*about*), strong bark at forte |
| Middle | medium | the classic "bell" with sustain of several seconds |
| Treble | short, stiff tines | short sustain, ~1–2 s at the top (*about*), more ping, less bark |

The decay times, the coupling and the tip weights vary smoothly across the keyboard with jumps where the factory changed tine or tonebar design. Like the piano's parameters, they are fitted per key and smoothed ([[piano-12-fitting-to-recordings|Piano 12]], step 2).

## Where the hammer strikes

The hammer strikes the tine close to its clamped end ([[electric-piano-03-the-hammer-and-the-strike|page 03]]). As on a string ([[piano-05-the-hammer|Piano 05]]), each mode is excited in proportion to its **mode shape at the strike point**. Near the clamp all mode shapes are small, growing roughly like $(\beta_n z)^2$, so a strike there favours the upper modes relative to a strike near the tip. That is one reason the Rhodes attack has a ping at all.

## What we have now

The Rhodes vibrator per key: two modes for the tine–tonebar fundamental, one or two fast upper modes for the ping, all fitted per key, giving the tine tip's displacement $x_k(t)$. It is still almost a sine, and the Rhodes' character comes from the pickup ([[electric-piano-04-the-rhodes-pickup|page 04]]), after the hammer that starts it all.
