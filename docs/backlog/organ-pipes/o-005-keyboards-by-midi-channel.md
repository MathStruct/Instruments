---
title: "O-005 — Three keyboards on three MIDI channels"
---
# O-005 — Three keyboards on three MIDI channels

**Status:** in progress (built 2026-12-23; reviewed by two other model families 2026-12-29, [[t-133-assemble-the-instruments|T-133]]) · **Scope:** rust, plugin, standalone · **Depends on:** O-004

**Read for that:** [[t-123-events-for-the-next-instruments|T-123]] (this is the small part of it the organ needs).

**What:** the front ends dropped the MIDI channel before the engine. An organ needs it to choose the keyboard.

**How:**

- `Instrument::route_key(channel, key, transpose)` returns the sounding key code. By default it is the piano's old `sounding_key`. The organ returns 36–91 for the Great, 128–183 for the Swell and 192–221 for the Pedal.
- The tables indexed by key (`EditorNotes`, `NoteTable`, `FadeStrikes`, the standalone's held keys) have 256 rows. Rows above 127 are only visited once used.
- `Instrument::EXPRESSION` names the parameter that MIDI controller 11 moves when no learned mapping takes the message.
- The test `replays_in_the_order_the_pedals_need` used to require that codes above 127 are dropped. It now requires that they are replayed.

**Checked:** same key on several channels starts and ends separately (plugin and standalone); controller 11 with and without a mapping; the piano's own tests are unchanged.
