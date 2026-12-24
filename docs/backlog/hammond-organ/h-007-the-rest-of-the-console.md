---
title: "H-007 — The rest of the console"
---
# H-007 — The rest of the console

**Status:** built, review pending · **Scope:** rust, dsp · **Depends on:** H-002, [[h-005-plugin-and-app|H-005]]

**What:** Not in stage 1: preset keys and the second drawbar set, motor start and stop (all wheels gliding), dirty contacts and dropouts with *age*, wheel flutter, console speaker, brake position of the rotors, a room microphone.

**Done when:** Each is built or rejected here with a reason.

## Built

- **Preset keys** (`Event::Preset`, parameters *Upper* and *Lower* preset). Each manual's drawbars, *Cancel*, or one of nine fixed tones. The tones are the factory's, from table IV of the service manual (documented; read from the scan's text). A preset uses the drawbars' law, because its bars lie on the same taps of the matching transformer. The percussion needs the upper manual's drawbars, as in the original; with a preset the 1′ contacts return to the drawbar.
- **Motor** (`Event::Motor`, parameter *Motor*, setting *Motor time*). Off, the shaft runs down, and all wheels and the scanner with it; the level falls with the speed, because a pickup's voltage is proportional to it. On, the shaft reaches synchronous speed after 8 s (documented: how long the service manual has the starting switch held). Estimated: the shape of both curves, the time constant of 1.5 s for running down and its friction. The slight excess of speed before the synchronous motor locks is left out. The rotors have motors of their own and are not affected.
- **Contact wear** (setting *Contact wear*, 0 at the start). Which contacts are bad is drawn once per instrument; a bad one misses some strokes, comes late and bounces longer. All figures are estimates. It is a setting of its own and not part of *Age*, so that the sound of *Age* stays what it was.

With the three at their defaults the output is bit for bit what it was before.

## Rejected

- **Second drawbar set**: 18 more parameters for what a stored preset and the host's automation do already.
- **Wheel flutter**: a fraction of a cent on a sound instrument, and no measurement of a worn one was found. The wheels' wobble at their own rotation is measured and built ([[h-004-measured-parameters|H-004]]).
- **Console speaker**: the modelled console has none; it feeds a tone cabinet. The model with speakers inside is another instrument, and no response of them was found.
- **Brake position**: the brake itself is built. The rotors stop where they happen to be, as the original's do; the manuals describe no stop at a chosen angle.
- **Room microphone**: a room belongs to all instruments, not to this engine ([[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]]). *Mic distance* moves the microphones within the reach of the cabinet.

## Tests

`crates/tonewheel-organ/tests/organ.rs`: `preset_keys_take_the_place_of_the_drawbars`, `the_motor_stops_and_starts_the_wheels`, `the_motor_does_not_click_and_ignores_the_block_size`, `contact_wear_spoils_some_contacts`.

**Open:** a listening check of motor and contact wear; the review.
