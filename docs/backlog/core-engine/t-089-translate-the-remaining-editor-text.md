---
title: "T-089 — Translate the editor text T-081 left in English"
---
# T-089 — Translate the editor text T-081 left in English

**Status:** open · **Scope:** rust, gui · **Depends on:** [[t-081-localisation|T-081]]

**Read for that:** [[t-081-localisation|T-081]] (*Implementation design*, *Outcome*), [[t-080-short-labels-and-hover-descriptions|T-080]] (*Outcome*: keys and `ui_texts!`), [[spec-003-piano-editor|Spec 003]] (*Control text*).

**What:** T-081 translated the T-080 catalogues (labels and descriptions of controls). A German or Chinese editor still shows English in: parameter value labels (`ParamDesc::labels`: *Recorded*, *Equal*, *On*/*Off*, qualities) and units; group headings (`crates/piano/src/editor.rs` groups, *Output after Gain*, *dBFS*, *Inspector*, *Model*, the preset sections); pedal names and states (*Sustain*, *Sostenuto*, *Soft*, *Up*, *Down*, *Half n %*) and the keyboard legend; the inspector's readouts, empty states, reset questions and input errors; Scala and MTS-ESP status and file errors; preset status messages; *Could not save language*. Where they are (2026-12-12): `crates/piano/src/params.rs` (groups, value labels, units), `crates/piano/src/editor.rs`, `editor/keyboard.rs`, `editor/inspector.rs`, `editor/tunings.rs`, `crates/piano/src/tuning.rs`, `crates/piano/src/presets.rs`, `crates/instrument/src/presets.rs`, `crates/plugin/src/gui.rs`, `crates/plugin/src/gui/presets.rs`, `crates/plugin/src/gui/language.rs`. Decide per kind of text: keys under the same namespaces, value labels as `param.<key>.value.<n>` (the host's value text stays English like the parameter names), messages as whole templates with placeholders. Model credits and licence texts stay as published.

**Done when:** the T-081 catalogue test covers the new keys in both languages; a smoke capture of Play and Edit in German and Chinese shows no English except names (A4, MTS-ESP, Scala, model names) and units the languages share.

## Implementation design (2026-12-12)

**D1 — One-string entries.** `instruments_gui` gets a second macro next to `ui_texts!`: `ui_strings! { "<namespace>"; NAME, "key", "English template"; … }`. It declares `UiString { namespace, key, english }` constants, a `STRINGS` table, and adds `ui.<namespace>.<key>` to the crate's `text_pairs()`. `UiString::text()` looks the template up in the current language, falling back to English. `UiString::fill(&[("name", value)])` substitutes `{name}` placeholders. Inserted values go in verbatim, as `describe_template` does already. Headings, pedal states, the legend, readouts, empty states, questions and messages all use it, in the namespace of the crate that shows them (`ui.piano.…`, `ui.plugin.…`).

**D2 — Messages are whole templates.** A sentence is never put together from translated pieces. A message that has a count gets one key per English branch (`edits_one`, `edits_many`). A sentence such as the inspector's *effective … with … and …* gets one template per shape. Names inside a message use the translated short label (`param_short`), not the host name.

**D3 — Value labels and units.** Value labels are `param.<key>.value.<n>`, indexed like `ParamDesc::labels`. Note and string fields get the same under `note.` and `string.`. Units are `unit.<slug>`, with slugs `percent`, `hz`, `cents`, `db`, `db_per_oct` and `times` (for both `×` and `x`). `instruments_gui` maps the English unit to its slug. A test checks that every unit and label in the piano's three descriptor tables has a key. The editor formats and parses through `texts::format_value` and `texts::parse_value`. Both use the translated label or unit and otherwise defer to `ParamDesc::format`/`parse`, so the field accepts the English text as well. The host's value text (`ParamDesc::format` in the plugin's params extension) stays English, like the parameter names.

**D4 — Identity stays English.** Code that compares English text (`group == "Output"`, `name != "Sostenuto"`, `EDIT_GROUPS`) keeps comparing the English constant, or becomes an enum. Only the display is translated. A group heading is looked up by a key table `ui.piano.group.<slug>` declared beside `GROUPS`.

**D5 — What stays English.**
- Text for the host or the log: `PluginError::Message`, `eprintln!`, and the state-load warnings in `crates/piano/src/presets.rs`, which go to the host log.
- Text from the operating system or a parser, inserted into a translated frame: an `io::Error`, and Scala parse errors from `instruments-tuning`.
- Names: A4, MIDI, MTS-ESP, Scala, note names, model and preset names, *Piano*.
- Credits and licence texts.

Preset path errors that `instruments-instrument` returns as English strings become a small error enum with an English `Display`, which the GUI translates. `ApplyReport` is already structured, so the GUI formats its warnings itself. `presets::latin1` still cleans inserted values (names, paths) but is no longer applied to a translated template.

**D6 — Checks.** The T-081 catalogue test covers the new keys, with the same key set, placeholder set and German Latin-1 rule. The 106-point width rule stays for `.short`. Value labels must fit 150 points, the combo's text area. The smoke test captures Play and Edit in `de` and `zh-Hans` at 480×360 and 720×400.
