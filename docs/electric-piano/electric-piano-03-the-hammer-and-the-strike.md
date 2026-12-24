---
title: "Electric piano 03 — The hammer and the strike: rubber on steel, and what velocity really changes"
---
# Electric piano 03 — The hammer and the strike: rubber on steel, and what velocity really changes

> [!tip] Builds on
> [[piano-05-the-hammer|Piano 05]] (the hammer as a nonlinear spring), [[electric-piano-02-the-rhodes-tine-and-tonebar|02 The Rhodes tine and tonebar]]. Next: [[electric-piano-04-the-rhodes-pickup|04 The Rhodes pickup]].

Both instruments keep the piano's idea: a key throws a hammer, the hammer hits the vibrator once and flies off. The details differ, and so does what velocity does to the sound.

## The actions

- **Rhodes.** A simplified action with far fewer parts than a piano's: the key lifts a hammer that strikes the tine **from below**, a third of the way along it in the bass and nearer the clamp in the treble ([[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]]). Hammer tips have been **neoprene rubber** since early 1971 (felt before), in five zones of hardness from 30 durometer in the bass to 90 and then a wrapped, extra-hard tip in the treble ([[electric-piano-15-parameters-and-sources|page 15]]). The action's feel and its lack of a piano's repetition mechanism shape how fast notes can be repeated, but not the tone of a single strike.
- **Wurlitzer.** A **miniature piano action**, with escapement, and small **felt** hammers striking the reed.

In both, the player controls only the hammer's speed at impact, as on the piano ([[piano-05-the-hammer|Piano 05]], *What the pianist controls*).

## The contact

The tip is a nonlinear spring, as the piano's felt is: $F = K\,\delta^{p}$ for compression $\delta$, with hysteresis ([[piano-05-the-hammer|Piano 05]]). Rubber and felt have different $K$, $p$ and losses, so they are fitted, not borrowed.

The key quantity is the **contact time** compared with the bar's period. Contact probably lasts on the order of a millisecond, as on a piano; no measurement was found, so it is on the list for [[e-005-record-and-measure-instruments|E-005]]. In the bass, a 41 Hz tine has a 24 ms period, so the strike is short: the force pulse is broadband and excites the upper modes, which gives a strong ping. At the top, a 2.6 kHz tine has a period of 0.38 ms. If the contact is longer than that, the hammer rides on the tine for more than a cycle, and the strike becomes a low-pass filter that excites even the fundamental less efficiently. The factory's harder treble tips partly compensate for this.

The tine moves under the hammer and pushes back during contact, by how much depends on both effective masses at the strike point, which are unknown. The force pulse therefore depends on the tine and not only on the hammer. That is the case for a **coupled hammer** ([[t-042-hammer-contact-onset|T-042]] did this for the piano) rather than a fixed pulse.

## What velocity changes

On a piano, a faster hammer has a stiffer, shorter contact and so excites more upper partials ([[piano-05-the-hammer|Piano 05]], *Why velocity changes timbre*). That happens here too, as a stronger ping at forte. But it is the smaller effect. The larger one comes after the bar:

1. **Amplitude.** A faster hammer swings the tip further.
2. **The pickup.** A larger swing reaches further into the pickup's nonlinear field, so the output gains harmonics far faster than the amplitude grows: the Rhodes' **bark**, the Wurlitzer's **growl** ([[electric-piano-04-the-rhodes-pickup|page 04]], [[electric-piano-06-the-wurlitzer-pickup|page 06]]).

So an electric piano's tone depends on velocity mostly **through amplitude and the pickup**, which is why it is so expressive and why it is hard to sample. It also means the velocity mapping (MIDI velocity to hammer speed, [[t-018-velocity-and-tuning|T-018]] and [[t-050-shaped-velocity-response|T-050]]) shapes the timbre directly. A curve that compresses velocities compresses the bark.

## Two ways to compute it

As on the piano ([[piano-05-the-hammer|Piano 05]], *Two ways to compute it*):

- **Fitted force pulses**, one per key and velocity (interpolated), applied to the modal bar. This is cheap and exact for a single strike on a bar at rest, and it is stage 1.
- **The coupled hammer**: hammer mass, the contact law and the bar's modes, solved together during contact (1–3 Newton steps per sample while in contact). It is needed when a hammer strikes a **bar that is still moving**, in repeated notes and trills, where the result depends on the bar's phase. The engine keeps one state per key, as the piano does ([[piano-13-real-time-implementation|Piano 13]], *88 key states*), so this comes for free in the structure; only the contact solve is extra.

## Parameters to fit

Per key: hammer mass, $K$, $p$, hysteresis, strike position (mode weights), and the velocity map. A worn rubber tip that has hardened and grooved changes $K$ and adds a clack ([[electric-piano-11-models-relatives-and-ageing|page 11]]).

## What we have now

A strike per key that sets the bar moving with a force pulse that depends on velocity, tip and key, and a coupled form for repeated notes. Next: the transducer that turns the tine's motion into the Rhodes sound.
