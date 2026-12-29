---
title: "Electric piano 07 — Dampers, pedal and noises: stopping a bar, and the sounds of the mechanism"
---
# Electric piano 07 — Dampers, pedal and noises: stopping a bar, and the sounds of the mechanism

> [!tip] Builds on
> [[piano-09-dampers-pedals-sympathetic|Piano 09]] (dampers and pedals), [[piano-10-mechanical-noises|Piano 10]] (noises). Next: [[electric-piano-08-preamp-amplifier-and-speaker|08 Preamp, amplifier and speaker]].

## Dampers and note-off

Both instruments damp their bars with **felt pads** that rest on the bar while the key is up and lift away when it goes down. On key release the felt returns and adds a large loss to every mode. In the modal model this is what the piano engine already does: a per-key damper position from 0 to 1, ramped over a few milliseconds, raising each mode's decay rate ([[piano-09-dampers-pedals-sympathetic|Piano 09]]). The per-mode damping is fitted from release recordings ([[t-039-release-fit|T-039]] did this for the piano).

Two details differ from the piano:

- **The Rhodes tonebar may keep ringing.** The damper touches the tine, not the tonebar, so energy stored in the tonebar can flow back into the damped tine for a moment. The release would then have a short tail, which shows up in the two-mode model as different damping for the in-phase and antiphase modes ([[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]]).
- **A damper landing on a moving bar is heard through the pickup.** The felt pushes the tip, which shifts its position on the pickup curve for a moment, and the result is a soft thump or a short pitch and timbre change in the release. Part of this comes free from the model: damping a mode near a nonlinear pickup changes the harmonics. The rest is a small release excitation, fitted like the piano's release noise.

## The sustain pedal

The pedal lifts all dampers through a rod. As on the piano, the engine combines key and pedal into each key's damper position, half-pedalling included.

**Sympathetic resonance** hardly exists here. The bars are mounted on rubber grommets (Rhodes) or a heavy reed bar (Wurlitzer), not on a shared soundboard, so an undamped bar is barely excited by its neighbours. It could be measured by holding the pedal, striking one key, and recording an undamped neighbour through its own pickup. If the result is at the noise floor, as expected, the electric piano needs none of the machinery of [[t-056-sympathetic-resonance|T-056]].

## Mechanical noises

The mechanism makes noises of its own: the key hitting its bottom and top stops, the hammer's flight and return, the damper's lift and fall, the pedal's rod. On a piano these reach the listener through the soundboard and the air ([[piano-10-mechanical-noises|Piano 10]]). Here there are two paths:

- **Acoustically**, into the room. A Rhodes or Wurlitzer heard unamplified is mostly these noises plus the faint tines. They matter for the player's own experience and for recordings that mic the instrument, not for a DI ([[electric-piano-10-di-microphones-and-the-acoustic-sound|page 10]]).
- **Through the pickup.** Impacts on the harp or reed bar shake the bars slightly, and the pickups see that as small, broadband transients. On a DI recording, key and pedal thumps are faintly audible this way.

The piano's approach carries over: short fitted excitations per event, on the pickup path and, optionally, on an acoustic path mixed in at low level ([[t-057-mechanical-noises|T-057]] for the piano's version).

## What we have now

Notes that stop like the real ones: dampers ramp in per mode, perhaps a Rhodes tonebar tail, a damper thump through the pickup, a pedal that lifts them all, and mechanical noises on two paths. Next, the electronics.
