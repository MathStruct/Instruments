---
title: "T-082 — MIDI mapping per control: right click to learn, forget, invert or limit a control's MIDI"
---
# T-082 — MIDI mapping per control: right click to learn, forget, invert or limit a control's MIDI

**Status:** open (D3 decided; D1, D2, D4–D6 proposed, waiting for the maintainer) · **Area:** rust, gui, plugin, standalone · **Depends on:** — (texts through [[t-080-short-labels-and-hover-descriptions|T-080]] if it is done first)

**Read for that:** [[plugin-formats|Plugin formats]] (the audio thread never allocates or locks), `crates/plugin/src/audio.rs` (MIDI CC handling: 64, 66, 67, 120, 121, 123), [[t-009-piano-clap-plugin|T-009]] (D3: fixed CC map), [[t-025-crates-params|T-025]], [[t-026-standalone-app|T-026]] (MIDI input), [[t-019-state-and-presets|T-019]].

**Why:** the maintainer wants a right click on any slider or switch to open its MIDI settings: *Learn* (wait for the next MIDI controller that moves and assign it, with its channel), *Invert*, and similar (2026-12-12). In a DAW the host's own MIDI learn exists but differs per host; in the standalone app there is none.

## What

1. A context menu on every parameter control: **Learn MIDI** (the control shows it is waiting; the next CC, on its channel, is assigned; Esc or a second click cancels), **Forget**, **Invert**, **Range** (the part of the control the controller spans), **Channel** (the learnt one or any), for switches **Toggle / Momentary**, and **Pick-up** (the control follows only once the controller has passed its current value, so nothing jumps).
2. The audio thread maps incoming CCs through a fixed-size table (16 channels × 128 controllers → parameter, range, flags), swapped in as a whole from the main thread (no lock, no allocation), and turns them into parameter changes the host also sees (CLAP output parameter events), so automation records them.
3. During *Learn*, the audio thread reports the CCs it sees to the main thread through a lock-free queue.
4. The map is saved (D3) and shown: a small mark on mapped controls, their CC in the hover text.

## Decisions (D3 decided by the maintainer 2026-12-12; the rest proposed)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | What can be learnt | (a) **CC 0–119 (7-bit), pitch bend and channel aftertouch**; (b) also 14-bit CC pairs and NRPN; (c) also notes as switches | **(a)** first; (b) when a controller needs it |
| **D2** | The fixed CCs (sustain 64, sostenuto 66, soft 67, 120–123) | (a) **stay fixed and cannot be learnt to another control; a pedal can still also be learnt to a control (one CC, two uses) only with a confirmation**; (b) freely remappable | **(a)**: pedals are the piano's own controls (T-009 D3), losing them by a slip in *Learn* would be bad |
| **D3** | Where the map is stored | (a) **per user, one file in the user data directory shared by plugin and standalone (the controller belongs to the player's setup), plus a per-project override the player can switch on**; (b) only in the project state; (c) only per user | **(a) — decided**: most players set up their keyboard once; a project that needs its own map can have one |
| **D4** | Several controllers on one control, one controller on several controls | (a) **one controller → several controls allowed (a macro), one control ← one controller**; (b) both many-to-many | **(a)**: simple to show in the menu, covers macros |
| **D5** | Where it lives in the code | (a) **instrument-free: `crates/plugin` (audio-thread table, CLAP events), `crates/gui` (menu, learn state), `crates/instrument` (map file); the standalone app uses the same table** | (a), in line with [[adr-0010-interchangeable-model-kinds|ADR-0010]]: nothing instrument- or model-specific |
| **D6** | Parameter smoothing | (a) **CC changes go through the same smoothing as host automation** | (a): a 7-bit controller would otherwise step audibly on levels |

## Done when

- Tests: the table maps CC → value with invert, range and pick-up; toggle and momentary on switches; a learnt CC arrives as a parameter change and a host output event; *Learn* on the audio thread neither allocates nor locks (the existing allocation checker in the audio tests).
- In a DAW and in the standalone app with a real controller: learn, invert, forget; the map survives a restart.
