---
title: "T-090 — Note settings from a right click on a key of the editor's keyboard"
---
# T-090 — Note settings from a right click on a key of the editor's keyboard

**Status:** open (D1–D3 decided by the maintainer 2026-12-13, as proposed) · **Area:** rust, gui, piano · **Depends on:** [[t-082-midi-mapping-per-control|T-082]] (the right-click menu pattern and its texts)

**Read for that:** [[t-046-keys-from-the-editor|T-046]] (the editor's keyboard: play in Play, select in Edit), [[t-047-editor-inspector|T-047]] (the per-note and per-string fields), `crates/piano/src/editor/keyboard.rs` (`show`, the pointer handling ~line 480–505), `crates/piano/src/editor/inspector.rs`, [[t-082-midi-mapping-per-control|T-082]] I7 (context menus).

**Why:** the maintainer wants a key's per-note settings reachable by right-clicking the key (2026-12-13). Today they are only reached by switching to Edit, selecting the key and using the inspector.

**What:** a right click on a key, in Play and in Edit, opens that note's settings without striking it.

## Decisions (decided by the maintainer 2026-12-13: the proposals)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | What the right click opens | (a) a menu: *Edit C4 in the inspector* (switches to Edit, selects the key), *Reset C4's edits*; (b) **a popup at the key with the note's fields in place** (*Tune*, *Level*, *Brightness*, *Sustain*, *Release*, *Hammer contact*, the same widgets as the inspector), plus *Reset* and *Open in the inspector* (for the per-string fields) | **(b)**: you stay in Play and can play the key while you change it |
| **D2** | Does the right click play the key | (a) **no: only the left button plays**; (b) yes, and the popup opens too | **(a)** |
| **D3** | Keyboard access (no mouse) | (a) **the context-menu key or Shift+F10 on the focused key / note picker opens the same popup**; (b) none | **(a)**, like T-080's hover-and-focus rule |

**Done when:** a right click on a key in Play and in Edit opens its settings and does not strike it; a change there is the same edit as in the inspector (state, dirty mark, undo of the reset); all new texts in German and Chinese; a GUI test opens the popup on a key and changes a field.

## Implementation design (2026-12-13)

**I1 — Opening** (D1, D2). In `Dock::show` (`keyboard.rs`), a `secondary_clicked()` on the keyboard with a key under the pointer opens the popup for that key, in Play and in Edit; it neither strikes nor selects the key. Play strikes only while the **primary** button is down (today `is_pointer_button_down_on()` is true for any button, so a right press would sound). The dock keeps `popup: Option<(u8, Rect)>` (the key and its rectangle on screen); a right click on another key moves the popup there.

**I2 — Keyboard access** (D3). With the keyboard widget or the note picker focused, `Key::Menu` (egui maps *ContextMenu*, *Menu*, *Apps*) or Shift+F10 opens the popup for the selected note, anchored at its key (scrolled into view first, as the picker does). If egui-baseview does not deliver the Menu key on a platform, Shift+F10 still works; say so in the Outcome.

**I3 — The popup.** An `egui::Area` (or `egui::Popup`, from the crate source) in the foreground, anchored above the key and kept inside the window; width at most the window's less margins, so it fits at 480 points. Contents: the note's name (*C4 · MIDI 60*, `NOTE_HEADER`), the six note fields (`NoteField::ALL`) with **the inspector's own row code** (field controls, the source line, drafts committed on Enter), ignoring the inspector's search and *Modified* filters, then *Reset* (the inspector's `RESET_NOTE`: clears this note's edits, no confirmation, enabled when the note has edits), *Open in the inspector* and a close button. It stays open while you play: clicks outside it are ignored (`PopupCloseBehavior::IgnoreClicks` semantics), so the left button keeps playing keys and MIDI keeps sounding; it closes on Escape, its close button, *Open in the inspector*, or a change of tab. The popup is drawn from `PianoEditor::dock` through a method of `Inspector`, so it shares the inspector's drafts and writes edits as `Inspector::note` does: `recompute.set_note_edits` and `host.mark_dirty()` on a change. There is no undo in the editor; the reset is the inspector's.

**I4 — Open in the inspector.** Selects the key (`Dock::choose`), sets the inspector's scope to *Note* if it was *Instrument* (*Note* and *String* stay), and asks for the Edit tab: a new default method `InstrumentEditor::take_tab_request(&mut self) -> Option<Tab> { None }` in `crates/gui`, which the plugin's editor (`crates/plugin/src/gui.rs`) takes after drawing the instrument's panels and applies as the header's tab pills do (closing Details and Presets).

**I5 — Texts.** New strings through `ui_texts!`/`ui_strings!` in the piano namespace with German and Chinese, Latin-1 in the catalogue: *Open in the inspector* (description: *Shows this note in Edit, with its per-string fields.*), the close button (*Close*, description *Closes the note's settings (Esc).*). The keyboard's descriptions `KEYBOARD_PLAY` / `KEYBOARD_EDIT` gain *Right click a key (or Shift+F10) for its settings.* in all three languages. Chinese characters must stay inside the subset font (status hints).

**I6 — Tests** (Done when). Piano editor GUI tests (`crates/piano/src/editor/tests.rs`): a right click on a key in Play opens its popup and sends no note to `EditorNotes`; the same in Edit, and the selection does not change; a field changed in the popup changes `note_edits` for that key and marks the host dirty; *Reset* clears that key's edits; a left click on another key with the popup open plays that key and the popup stays; Escape closes it; Shift+F10 with the keyboard focused opens it for the selected note; *Open in the inspector* selects the key, sets the scope and yields `take_tab_request() == Some(Tab::Edit)`; the popup lies inside the window at 480 and 2560 points. Plugin GUI test (`crates/plugin/src/gui/tests.rs`): a tab request switches to Edit and closes Presets and Details. The catalogue test passes in every language.
