---
title: "ADR-0011 — Further keyboards are key codes, every other control is a parameter"
---
# ADR-0011 — Further keyboards are key codes, every other control is a parameter

**Status:** proposed (2026-12-23; for the maintainer to accept, [[t-123-events-for-the-next-instruments|T-123]])

**Context:** `instruments_dsp::Event` is the piano's: a key, a velocity, three pedals. The organs and the electric piano ([[t-133-assemble-the-instruments|T-133]]) need several keyboards, an expression pedal and many controls of their own. The pipe organ's session has built and tested a way that leaves the event type as it is ([[o-005-keyboards-by-midi-channel|O-005]]). Its fit for the other engines was checked on paper only.

**Decision:**

1. **One event type for all instruments, and a key stays one byte.** The instrument turns MIDI channel and key into its own code (`Instrument::route_key`). Codes 0–127 are the first keyboard, 128–254 are free for others, 255 means *no key*. The front ends treat codes as opaque.
2. **Everything that is not a key or one of the piano's pedals is a parameter:** drawbars, stops, tabs, switches, expression, rotary speed, tremolo, drive. Automation, state, presets, MIDI learn and the editor then need no further code.
3. **An instrument names the parameter that controller 11 moves** (`Instrument::EXPRESSION`); a learned mapping replaces it. The same is added for controller 1 (modulation) when the first instrument needs it.
4. **The event type grows only for something that belongs to one note.** The first case is the release velocity ([[t-127-damper-motion-and-release-velocity|T-127]]). Pitch bend, pressure and MPE wait for an instrument that uses them.

| Instrument | Codes needed | Fits in 255 |
| --- | --- | --- |
| Piano, electric piano | 88 or fewer | yes |
| Pipe organ: 56 + 56 + 30 | 142 | yes |
| Tonewheel organ: 61 + 61 + 25 | 147 | yes |
| Combo organs: up to 61 and a bass section | below 128 | yes |

**Rejected alternatives:**

- `manual: u8` in every note event. Clearer to read, but every `match`, every test and the bookkeeping of held notes in three places would change, for no function that the codes lack. An organ with four manuals and pedals would need it: 4 × 61 + 32 = 276 codes.
- An associated event type per `Engine`. The plugin, the standalone app, the web remote and the model swap would each need code per instrument, which [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]] is meant to avoid.

**Consequences:** tables indexed by key have 256 rows. Transposition is each instrument's own matter in `route_key`. Many organ controls become parameters with permanent identifiers, so their list has to be right before a release. The organ engines' own event enums become internal.
