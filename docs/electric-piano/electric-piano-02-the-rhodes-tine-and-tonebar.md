---
title: "Electric piano 02 — The Rhodes tine and tonebar: a lopsided tuning fork"
---
# Electric piano 02 — The Rhodes tine and tonebar: a lopsided tuning fork

> [!tip] Builds on
> [[electric-piano-01-the-clamped-bar|01 The clamped bar]], [[piano-07-unisons-and-coupled-strings|Piano 07]] (coupled oscillators). Next: [[electric-piano-03-the-hammer-and-the-strike|03 The hammer and the strike]].

Harold Rhodes's sound generator is a **tuning fork with unequal prongs**. One prong is the **tine**, a thin, round steel rod that the hammer strikes and the pickup listens to. The other is the **tonebar**, a heavier bent steel bar. The tine is pressed into a block screwed to the tonebar, and the assembly sits on rubber grommets on a rail (the *harp*). Assembled, the two vibrate together at the same frequency; how closely the tonebar alone is tuned to the tine is where sources differ ([[electric-piano-15-parameters-and-sources|page 15]]).

## Two coupled oscillators

On its own the tine would lose its energy into the mounting fairly quickly. Coupled to a tonebar tuned near its own frequency, it should behave like the two strings of a piano unison ([[piano-07-unisons-and-coupled-strings|Piano 07]]):

- The pair has **two modes** near the fundamental, in which tine and tonebar move in phase and in antiphase, at slightly different frequencies $f_+$ and $f_-$.
- The hammer excites the tine, and energy **flows into the tonebar and back**. The heavy, lightly damped tonebar acts as a **reservoir**, so the tine keeps sounding long after an uncoupled tine would have stopped. That is the Rhodes' **sustain**.
- The pickup sees only the tine. Its tip motion is the sum of the two modes, each with its own decay and its own weight at the tine tip. The result is a **two-stage decay** (a faster initial drop, then a long tail), and possibly a slow **beat** if the two modes are far apart. The piano's unisons show the same two features.

How exactly the tonebar must be tuned is open. One would expect a mistuned tonebar to give a shorter sustain or an audible beat. The service manual says otherwise: the tine may be tuned up to two semitones away from the tonebar "without any appreciable loss of support" ([[electric-piano-15-parameters-and-sources|page 15]]). So the two-mode picture above is a hypothesis until a measurement shows the second mode.

**As a model:** where a recording shows the pair, two modal resonators for the fundamental instead of one, each with frequency, decay and tip weight fitted per key ([[electric-piano-12-fitting-to-recordings|page 12]]). The coupled two-mass system is useful for understanding and for an *age* or *setup* control (detuning the tonebar), but the engine needs only the two resulting modes, as the piano engine keeps its coupled strings in modal form.

## The tuning spring

Each tine carries a small **tuning spring**, a coil of wire wound tightly on the tine. Sliding it towards the tip adds mass where the tine moves most and lowers the pitch; sliding it towards the clamp raises it, by up to one and a half steps either way. It is the tip mass of [[electric-piano-01-the-clamped-bar|page 01]], with an adjustable position. Coarse tuning is the tine's length, set at the factory. Since the spring lowers $f_1$ more than the upper modes, it also stretches the ratio of the ping to the fundamental a little, differently for every key.

## The upper modes: the ping

The tine's second bending mode, at about 7 times the fundamental depending on the spring (7.11 at one key, F1, and the third at 20.25, both quoted at second hand), should contribute to the short metallic **ping** at the start of each note; those figures give frequencies, not strengths. Pfeifle and Münster instead ascribe the inharmonic partials to the tonebar ([[electric-piano-15-parameters-and-sources|page 15]]). Which of the two dominates in the pickup signal, and how fast each decays, is for measurement to decide; the model needs only their frequencies, decays and weights.

## Across the keyboard

| Region | Tine | Sound |
| --- | --- | --- |
| Bass | long, thick tines, large tonebars | longest sustain ($T_{60}$ ≈ 27 s at E♭2), strong bark at forte |
| Middle | medium | the classic "bell"; $T_{60}$ ≈ 10 s |
| Treble | short, stiff tines | shorter sustain ($T_{60}$ ≈ 3 s at E♭6), more ping, less bark |

The decay times are derived from one 1974 instrument's measured $Q$ values ([[electric-piano-15-parameters-and-sources|page 15]]). They, the coupling and the tip weights vary smoothly across the keyboard with jumps where the factory changed tine or tonebar design. Like the piano's parameters, they are fitted per key and smoothed ([[piano-12-fitting-to-recordings|Piano 12]], step 2).

## Where the hammer strikes

The hammer strikes the tine at about a third of its length from the clamp in the bass, and closer to the clamp, at about a sixth, in the treble (derived from the manual's strike line and the tine lengths, if the line is measured from the clamp, [[electric-piano-15-parameters-and-sources|page 15]]). As on a string ([[piano-05-the-hammer|Piano 05]]), each mode is excited in proportion to its **mode shape at the strike point**. Near the clamp all mode shapes are small, growing roughly like $(\beta_n z)^2$, so a strike there favours the upper modes relative to a strike near the tip. For a bare bar, relative to its value at the tip, the second mode's shape is about 3 times the first's at a third of the length and about 5 times at a sixth. (How strongly each mode then sounds also depends on the force pulse.) That is one reason the Rhodes attack has a ping at all.

## What we have now

The Rhodes vibrator per key: one mode for the fundamental, or two where the tine–tonebar pair shows, one or two fast upper modes for the ping, all fitted per key, giving the tine tip's displacement $x_k(t)$. It is still almost a sine, and the Rhodes' character comes from the pickup ([[electric-piano-04-the-rhodes-pickup|page 04]]), after the hammer that starts it all.
