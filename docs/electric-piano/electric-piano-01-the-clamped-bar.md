---
title: "Electric piano 01 — The clamped bar: why tines and reeds are not strings"
---
# Electric piano 01 — The clamped bar: why tines and reeds are not strings

> [!tip] Builds on
> [[piano-01-the-ideal-string|Piano 01]] (modes of a string) and [[piano-04-stiffness-and-inharmonicity|Piano 04]] (stiffness). Next: [[electric-piano-02-the-rhodes-tine-and-tonebar|02 The Rhodes tine and tonebar]].

The Rhodes tine and the Wurlitzer reed are the same kind of object: a steel **bar clamped at one end and free at the other**, a *cantilever*. A string is held by tension; stiffness only nudges its partials upward ([[piano-04-stiffness-and-inharmonicity|Piano 04]]). A bar has no tension at all: **bending stiffness is the whole restoring force**, and that changes the modes completely.

## The bending wave equation

For a uniform bar with cross-section area $A$, density $\rho$, Young's modulus $E$ and second moment of area $I$, the transverse displacement $w(z,t)$ obeys the Euler–Bernoulli equation

$$
\rho A\,\frac{\partial^2 w}{\partial t^2} + E I\,\frac{\partial^4 w}{\partial z^4} = 0 .
$$

Compared with the string's $\partial^2/\partial z^2$, the fourth derivative makes waves **dispersive**: short waves travel faster than long ones. There is no single wave speed and no harmonic series.

**Boundary conditions.** At the clamp ($z=0$) the bar neither moves nor turns: $w = \partial w/\partial z = 0$. At the free tip ($z=L$) there is no bending moment and no shear force: $\partial^2 w/\partial z^2 = \partial^3 w/\partial z^3 = 0$.

## The modes

Solving with these conditions gives modes with frequencies

$$
f_n = \frac{(\beta_n L)^2}{2\pi L^2}\sqrt{\frac{EI}{\rho A}},\qquad \beta_n L = 1.8751,\ 4.6941,\ 7.8548,\ 10.9955,\ \dots \approx (n-\tfrac12)\pi .
$$

| Mode $n$ | 1 | 2 | 3 | 4 |
| --- | --- | --- | --- | --- |
| $f_n/f_1$ | 1 | **6.27** | 17.55 | 34.39 |
| Interval above $f_1$ | — | 2 octaves + ~7.8 semitones | ~4 octaves + 1 semitone | ~5 octaves + 1 semitone |

The second mode is nowhere near a harmonic: it sits between the 6th and 7th harmonics of the fundamental. The frequencies grow roughly like $n^2$, not $n$, so above the fundamental there are only a few modes in the audible range. Struck, such a bar makes a **bell-like ping** (the upper modes) over a nearly **pure fundamental**. This is the sound of a tine or reed heard acoustically, without its pickup. The harmonic tone an electric piano plays comes mostly from the pickup ([[electric-piano-04-the-rhodes-pickup|page 04]]).

## Scale

For a round rod of radius $a$, $\sqrt{EI/\rho A} = \tfrac{a}{2}\,c$ with $c = \sqrt{E/\rho} \approx 5050$ m/s for steel; for a flat reed of thickness $h$ it is $\tfrac{h}{\sqrt{12}}\,c$. The frequency goes as **thickness over length squared**: halving the length raises the pitch two octaves, and an octave needs the length divided by $\sqrt 2$.

For illustration only (a bare 2 mm steel rod, no tuning mass; the real tines are about 1.5 mm thick with a wider base, carry a spring, and run from 157 mm to 18 mm, [[electric-piano-15-parameters-and-sources|page 15]]): E1 (41.2 Hz) needs about 185 mm, A2 (110 Hz) 113 mm, A4 (440 Hz) 57 mm, E7 (2637 Hz) 23 mm. The range of a Rhodes, from long thick bass tines to stubby treble ones, follows from this law.

## A mass at the tip

Both instruments tune their bars with a **mass near the tip**: the Rhodes with a small coiled spring slid along the tine ([[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]]), the Wurlitzer with a lump of solder ([[electric-piano-05-the-wurlitzer-reed|page 05]]). A tip mass $M$, as a fraction $\mu = M/(\rho A L)$ of the bar's own mass, changes the frequency equation to

$$
1 + \cos\beta L\cosh\beta L + \mu\,\beta L\,(\cos\beta L\sinh\beta L - \sin\beta L\cosh\beta L) = 0 ,
$$

with these results (computed for this page):

| $\mu$ | 0 | 0.1 | 0.3 | 1.0 |
| --- | --- | --- | --- | --- |
| $f_1$ relative to the bare bar | 1 | 0.84 | 0.67 | 0.44 |
| $f_2/f_1$ | 6.27 | 6.52 | 7.45 | 10.4 |
| $f_3/f_1$ | 17.5 | 18.7 | 22.3 | 32.7 |

A tip mass lowers the fundamental strongly and the upper modes less (at $\mu = 0.3$: $f_1$ by 33 %, $f_2$ by 20 %, $f_3$ by 15 %), because the upper modes have nodes close to the tip and barely move the mass. So tuning by mass **pushes the upper modes further from the fundamental**: $f_2/f_1$ rises from 6.27 to 7.45 at $\mu = 0.3$, about three semitones. Whether the ratio lands near a harmonic or between two depends on the mass.

## Losses

Steel has very little internal friction, so the bar itself loses energy slowly. The losses are mostly at the **clamp**, where energy leaks into the mounting (the Rhodes harp and tonebar, the Wurlitzer reed bar), and to air. Each mode has its own decay rate $\sigma_n$, generally faster for higher modes: the ping dies quickly (no figure was found), while the fundamental lasts seconds. This is the modal picture of [[piano-03-losses|Piano 03]], with one decay per mode.

## Polarisation and other modes

A **round tine** can bend in any direction perpendicular to its axis. The hammer strikes it in one plane, so one polarisation dominates. A slight asymmetry (the swaging, the spring) splits the two directions by a little and can make a slow beat, as in [[piano-07-unisons-and-coupled-strings|Piano 07]]. A **flat reed** is much stiffer within its own plane, so it bends in one direction only, but an off-centre strike also excites **torsional** modes. All these are small effects; measurements decide whether they are audible ([[electric-piano-12-fitting-to-recordings|page 12]]).

At large amplitude a bar's tip also moves slightly along the bar's axis (geometric nonlinearity). In the treble, where the tip moves less than a millimetre, this should be negligible next to the pickup's nonlinearity. In the lowest octaves it may not be: one source reports up to 50 mm of tip motion on the longest, 157 mm tine ([[electric-piano-15-parameters-and-sources|page 15]]). A recorded F1 indeed runs up to 28 cents sharp when loud (same page). The linear bar is an assumption to check there.

## As a model

The bar is a linear system of a few modes, so the **modal model** of the piano strings carries over unchanged: one damped complex resonator per mode in the delta form of [[piano-13-real-time-implementation|Piano 13]], driven by the hammer force through the mode shapes at the strike point, observed at the tip. A treble key needs one or two modes below 10 kHz and a bass key perhaps four to six, against up to 150 partials for a piano bass string. Per key, the electric piano's oscillator is **much cheaper than a piano string**.

## What we have now

A tip displacement $x_k(t)$ per key: a nearly sinusoidal fundamental with a short, inharmonic ping on top, from a handful of resonators. Next: the Rhodes' particular bar, which is two coupled bars.
