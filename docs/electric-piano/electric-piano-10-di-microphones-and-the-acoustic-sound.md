---
title: "Electric piano 10 — DI, microphones and the acoustic sound: what a recording contains"
---
# Electric piano 10 — DI, microphones and the acoustic sound: what a recording contains

> [!tip] Builds on
> [[electric-piano-08-preamp-amplifier-and-speaker|08 Preamp, amplifier and speaker]], [[piano-11-radiation-and-room|Piano 11]] (microphones and room). Next: [[electric-piano-11-models-relatives-and-ageing|11 Models, relatives and ageing]].

A piano recording is the instrument heard in a room, through microphones ([[piano-11-radiation-and-room|Piano 11]]). An electric piano recording can be any of several signals, and it matters which one: they are what we fit against ([[electric-piano-12-fitting-to-recordings|page 12]]) and what users expect to hear.

## The signals

| Signal | What it contains | Typical use |
| --- | --- | --- |
| **DI** | pickups, the passive network and the DI box's load | most studio Rhodes; the cleanest view of bar and pickup |
| **Line out** (Wurlitzer, Suitcase preamp out) | DI plus preamp, and the tremolo or vibrato if on | Wurlitzer records via the console |
| **Amplifier, close mic** | the above plus power amplifier, speaker and microphone | the Suitcase sound; a Rhodes through a guitar amplifier |
| **Amplifier in a room** | the above plus the room | live sound; rarely in sample libraries |
| **Acoustic** | the instrument unamplified: faint bars and mechanical noise | almost never wanted, except to add a little realism |

For modelling, the **DI** is the most valuable: it carries the bar and the pickup with only a linear network on top. Recordings through amplifiers and speakers mix the pickup's nonlinearity with the amplifier's. Fitting the pickup from them is possible only if the amplifier is modelled too and the two can be told apart. The amplifier distorts the **sum** of all keys, whereas the pickup distorts **each key** separately, so chords separate them: two notes through one pickup each have no intermodulation, but through one amplifier they do.

## The acoustic sound

An unamplified Rhodes or Wurlitzer is quiet but not silent. The tines or reeds are faintly audible, and the action's thumps and clicks are not faint ([[electric-piano-07-dampers-pedal-and-noises|page 07]]). Recordings sometimes contain this through a microphone near the instrument or through the amp mic's spill, and players hear it under their hands. It can be an optional, quiet path mixed into the output, made from the mechanical noises and a radiated version of the bar motion. It is not needed for a first version.

## Stereo

A Rhodes Stage and a Wurlitzer are **mono** instruments: the pickups' sum is one signal. The Suitcase is stereo only through its vibrato and its two speaker channels ([[electric-piano-09-tremolo-and-stereo-vibrato|page 09]]). Stereo width in sample libraries usually comes from two microphones on the speaker cabinet, or from added effects. So:

- The **core** is mono, so the engine computes one pickup sum.
- **Stereo** comes from the Suitcase's pan into a stereo speaker model, from two microphone positions on a speaker model (two impulse responses), or from the user's own effects.

Which stereo forms the plugin offers is a spec question. The engine needs nothing special for it, since all forms come after the mono sum.

## The room

As for the piano, the room is the user's ([[piano-11-radiation-and-room|Piano 11]]). Electric pianos are usually recorded close and dry, and reverb is added in the mix. The plugin gives a dry output, with at most the speaker's own response.

## What we have now

A clear picture of what we listen to: the mono DI as the instrument's own voice, amplifier and speaker models after it, stereo only where the instrument or the microphones make it, and the acoustic sound as an optional extra.
