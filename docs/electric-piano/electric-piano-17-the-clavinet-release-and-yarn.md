---
title: "Electric piano 17 — The Clavinet: at release the string grows, drops three semitones and dies in the yarn"
---
# Electric piano 17 — The Clavinet: at release the string grows, drops three semitones and dies in the yarn

> [!tip] Builds on
> [[electric-piano-16-the-clavinet-string-tangent-and-anvil|16 String, tangent and anvil]], [[electric-piano-07-dampers-pedal-and-noises|07 Dampers, pedal and noises]]. Next: [[electric-piano-18-the-clavinet-pickups-and-preamp|18 Pickups and preamp]].

On the other instruments a damper comes down at release. On the Clavinet nothing comes down: the tangent **lifts**, and a damper that was there all along takes effect.

## What happens at key-up

1. The tangent leaves the anvil. The speaking part joins the rest of the string, and its length grows at once.
2. The longer string is **three semitones lower**, over the whole keyboard [G13]. From the ratio $2^{3/12}$ the non-speaking part is 19 % of the speaking part's length, or 16 % of the whole string (*derived*, for equal tension and mass along the string).
3. Woollen **yarn** is woven through the strings at the tuning-pin end. It now damps the whole string, and the note stops quickly. How quickly was not published; it depends on the yarn's state, and a worn yarn lets notes ring on.

The dying, lower tone is a signature of the instrument, most audible in fast staccato playing. A model that only fades the held note out misses it.

## The switch in a modal model

Held and released strings have different modes. Right after the change the string has the **same shape and velocity** as right before. The released modes therefore start from the held ones by projection (*derived*):

$$
r_m = \frac{2}{L'}\int_0^{L'} y(z)\,\sin\frac{m\pi z}{L'}\,dz ,\qquad L' \approx 1.19\,L ,
$$

with $y$ the string's whole displacement, the static bend at the anvil included, and the same for the velocity. Truncating the sum to a finite number of modes cannot add kinetic energy, nor tension energy as long as the whole shape is fixed at both ends. The bending energy has no such guarantee: at the old anvil the shape has a kink. The projection also assumes that the tangent lets go at once and does no work.

The way back is **not** the mirror image. When a key is struck again while the string still moves, the tangent forces a new fixed point onto it and does work on it, so that step needs a contact rule of its own.

[G13] solves it with a delay line that gets a second piece at release, and more loss. Which way is better is the question of [[e-007-spike-clavinet-string|E-007]].

## The mute slider

A slider on the right of the keyboard presses a damper onto the strings. The owner's manual calls the sound dull and dry, and advises using only the end positions, all strings muted or none. No measurement was found. In the model: a second set of decays, short and shorter for high partials, blended by one parameter.

## What is not there

- **No sustain pedal.** A pedal message has nothing to act on; [[spec-006-electric-pianos|Spec 006]] ignores it by default and offers an option *Hold*.
- **No sympathetic resonance to speak of.** Strings that are not held rest in the yarn.
- **No fast repetition from the pedal or an escapement.** Each strike needs the key up far enough to free the string.

## Wear

The rubber tips age: they harden, get grooves from the strings, or turn sticky. A sticky tip holds the string for a moment at release and then plucks it, which gives a second, false attack; it is described as a common fault of real D6s in Apple's manual for its Clavinet model. As a setting it belongs to [[e-024-voicing-setup-and-age|E-024]].
