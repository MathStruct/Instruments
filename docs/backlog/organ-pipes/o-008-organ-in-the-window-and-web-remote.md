---
title: "O-008 — The organ in the standalone's window and the web remote"
---
# O-008 — The organ in the standalone's window and the web remote

**Status:** built, review pending · **Scope:** rust, standalone, remote · **Depends on:** O-006

**What:** `crates/remote-ui` always draws the piano's editor, so `--instrument pipe-organ` refuses `--gui on` and `--web on` and starts without both otherwise. Let the remote choose the editor from the `Hello` message's `instrument_id`, carry held keys of three keyboards and the pipe count, and accept key codes above 127 from a paired client.

**Done when:** the window and a paired phone show and play the organ, the piano's remote is unchanged, and `RemoteInstrument::HAS_REMOTE` is gone.

## Built (2026-12-24)

- **Generic, not a second special case:** the remote's shell knows no instrument any more. `crates/remote-ui/src/views.rs` lists one view per instrument, and `Hello`'s `instrument_id` selects it. The Hammond, the combo organs and the electric piano each need a view and one line there. The steps are on [[standalone-and-remote-control|Standalone and remote]].
- **Protocol 5:** held and sounding keys travel as sets of 256 key codes, `NoteOn` and `NoteOff` take every code the instrument has a key for, and `ModelsChanged` carries the title. A phone and its server always match, because the server serves the page.
- **On-screen keys stay MIDI:** `Instrument::midi_address` gives the channel and key of a code (the inverse of `route_key`), so the audio thread needed no change. The sounding pipes arrive as the voice count, so there is no organ field in the protocol.
- **Deviation:** until the server's greeting arrives the page shows the piano's locked editor, as before, for a moment also when the organ plays.

**Tested:** three keyboards by key code over a real WebSocket, with release on disconnect and refusal of codes without a key; the editor choice, its keys and an unknown instrument in `crates/remote-ui`; that every instrument of the standalone has a view. The WebAssembly build ran in headless Chromium against the app (1.8 MB gzipped): the organ and the piano showed, paired and played a key at 1100 × 700.

**Left:**

- A real phone, and listening through it.
- On a page 390 points wide the first slider and the right meter run past the edge. The piano's page does the same, and did before; the slider is shared code (`control_with_detail` in `crates/gui`).
