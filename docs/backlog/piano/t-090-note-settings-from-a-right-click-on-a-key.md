---
title: "T-090 — Note settings from a right click on a key of the editor's keyboard"
---
# T-090 — Note settings from a right click on a key of the editor's keyboard

**Status:** open (D1–D3 proposed, waiting for the maintainer) · **Area:** rust, gui, piano · **Depends on:** [[t-082-midi-mapping-per-control|T-082]] (the right-click menu pattern and its texts)

**Read for that:** [[t-046-keys-from-the-editor|T-046]] (the editor's keyboard: play in Play, select in Edit), [[t-047-editor-inspector|T-047]] (the per-note and per-string fields), `crates/piano/src/editor/keyboard.rs` (`show`, the pointer handling ~line 480–505), `crates/piano/src/editor/inspector.rs`, [[t-082-midi-mapping-per-control|T-082]] I7 (context menus).

**Why:** the maintainer wants a key's per-note settings reachable by right-clicking the key (2026-12-13). Today they are only reached by switching to Edit, selecting the key and using the inspector.

**What:** a right click on a key, in Play and in Edit, opens that note's settings without striking it.

## Decisions (proposed)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | What the right click opens | (a) a menu: *Edit C4 in the inspector* (switches to Edit, selects the key), *Reset C4's edits*; (b) **a popup at the key with the note's fields in place** (*Tune*, *Level*, *Brightness*, *Sustain*, *Release*, *Hammer contact*, the same widgets as the inspector), plus *Reset* and *Open in the inspector* (for the per-string fields) | **(b)**: you stay in Play and can play the key while you change it |
| **D2** | Does the right click play the key | (a) **no: only the left button plays**; (b) yes, and the popup opens too | **(a)** |
| **D3** | Keyboard access (no mouse) | (a) **the context-menu key or Shift+F10 on the focused key / note picker opens the same popup**; (b) none | **(a)**, like T-080's hover-and-focus rule |

**Done when:** a right click on a key in Play and in Edit opens its settings and does not strike it; a change there is the same edit as in the inspector (state, dirty mark, undo of the reset); all new texts in German and Chinese; a GUI test opens the popup on a key and changes a field.
