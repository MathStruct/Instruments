---
title: "Pipe organ 10 — Action, swell box and noises: the controls around the pipes"
---
# Pipe organ 10 — Action, swell box and noises: the controls around the pipes

> [!tip] Builds on
> [[pipe-organ-05-speech-attack-noise-voicing|05 Speech]], [[pipe-organ-08-the-wind-system|08 Wind]]. The piano's counterpart: [[piano-10-mechanical-noises|Piano 10]]. Next: [[pipe-organ-11-placement-radiation-and-room|11 Placement, radiation and room]].

## The action: what the key does to the pallet

The organist has no control over a pipe's loudness. What the key controls depends on the **action** that connects it to the pallet:

| Action | How | What the player controls |
| --- | --- | --- |
| **Mechanical (tracker)** | wooden trackers, rollers and squares pull the pallet open | the pallet's **opening and closing speed**, within limits: a slow key gives a softer attack with less chiff ([[pipe-organ-05-speech-attack-noise-voicing\|page 05]]), a slow release a softer end. The wind holding the pallet shut gives the key a felt "pluck point" |
| **Tubular pneumatic** | the key admits or vents air through a lead tube to a motor at the chest | nothing; adds a delay of tens of milliseconds that grows with tube length |
| **Electric / electro-pneumatic** | the key closes a contact; magnets (directly or via a pneumatic motor) open the pallet or a valve under each pipe | nothing: fixed, fast opening |

**In the model** the action is the shape of the **pallet opening over time**, the input to the wind network of [[pipe-organ-08-the-wind-system|page 08]]: a ramp whose duration comes from the MIDI note-on velocity (mechanical action) or a fixed fast ramp (electric action), and likewise from the note-off velocity on release. Which action the instrument emulates is the spec's choice ([[pipe-organ-00-overview|page 00]], question 1); with a mechanical action, velocity changes the **attack**, never the steady loudness.

The pallet also matters on release: as it closes, the foot pressure falls and the pipes ring down ([[pipe-organ-05-speech-attack-noise-voicing|page 05]], *Release*). Some keys in a slider chest share wind leaks with their neighbours: when the chest is old, playing one key lets faint sound through the neighbouring channels (*runnings*). That is a fault, but a characterful one, and a model can include it at a low level.

## Stops and couplers

Drawing a stop moves the slider under a rank, while pipes may already be sounding. A stop drawn **during a held note** brings the rank in with the slider's opening — a slow attack, sometimes with a short wavering — and pushing it in cuts the rank off. Organists use both deliberately in some music. In the model a stop is a per-rank gate with its own opening ramp on the wind path, not a mute on the output.

Couplers in a mechanical action mechanically press the coupled keyboard's keys (and make the action heavier); electrically they duplicate key events. For the model both are routing of key events to pallets.

## The swell box

The pipes of the **Swell** division stand in a wooden box whose front is a set of **shutters** (*jalousies*) opened and closed by an **expression pedal**. Closing the box lowers the level and, more strongly, the treble: the box walls absorb and the shutter gaps pass mainly low frequencies. Fully closed, the box makes a loud reed distant and soft; the difference is of the order of tens of decibels in the treble and much less in the bass.

**Model:** one time-varying filter per enclosed division (a level and a low-pass or shelving curve as functions of the shutter opening), driven by the expression controller (MIDI CC 11 or a dedicated parameter), smoothed. The box also has its own reflections; a short early-reflection stage per division is an option of the radiation model ([[pipe-organ-11-placement-radiation-and-room|page 11]]).

## Noises

| Noise | Where it comes from | When | Character |
| --- | --- | --- | --- |
| **Key and tracker noise** | keys, trackers, rollers, pallet hitting its stop | key down and up | wooden clicks and knocks |
| **Pallet puff** | the first rush of air into the channel | key down | short, soft "whoof", lowpassed |
| **Stop action** | drawknob and slider (mechanical), solenoids (electric) | drawing or retiring a stop | knock, clunk |
| **Blower and wind** | the fan, leaks in the chests | always, while the organ is on | low hum and hiss, very quiet |
| **Swell shutters** | shutter movement | while the pedal moves | faint creak or rumble |

As for the piano ([[piano-10-mechanical-noises|Piano 10]]), these are short excitations or noise beds with fitted spectra and levels, not part of the pipe physics. In recordings of real organs they are present; most listeners only notice them when they are missing.

## What we have now

The complete chain from the console: actions that shape the pallet's opening, stops that open ranks while they play, a swell box per enclosed division, and the noises around the pipes. Next: where the pipes stand and how their sound reaches the listener.
