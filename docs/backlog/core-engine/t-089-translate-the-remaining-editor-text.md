---
title: "T-089 — Translate the editor text T-081 left in English"
---
# T-089 — Translate the editor text T-081 left in English

**Status:** done (German and Chinese wording checks pending) · **Scope:** rust, gui · **Depends on:** [[t-081-localisation|T-081]]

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

## Outcome (2026-12-12)

- **Strings (D1):** `ui_strings!` and `UiString::text`/`fill` live in `instruments_gui::texts`. The piano declares 51 strings in `crates/piano/src/editor/texts.rs` and the heading table `group_text` in `crates/piano/src/editor.rs`, which covers every group of the three descriptor tables and of the displayed group lists; a test checks that. The plugin's preset, language and Details texts are in `crates/plugin/src/texts.rs`. Both catalogues have 364 keys.
- **Messages (D2):** the inspector's provenance sentences are one template per shape (`effective`, `effective_with_note`, `inherits_note`, …) and name the translated short labels. Counts use `edits_one`/`edits_many`.
- **Values (D3):** `ParamDesc::text_pairs` adds `<ns>.<key>.value.<n>`. `texts::format_value`/`parse_value` translate labels and units (`unit.percent|hz|cents|db|db_per_oct|times`) and still accept English. The host's value text stays English.
- **Identity (D4):** pedals are a `PedalKind` enum; groups keep their English constants as ids.
- **Exceptions (D5):** preset file errors in `instruments-instrument` are `PresetFileError` with an English `Display`; Scala reads return `tuning::ReadError`. The GUI translates both and inserts OS and parser details verbatim.
- **Layout:** German overflowed the Edit dock at 480 × 360. The bottom row is now anchored to the viewport width, and the German dock words are short (*Dämpfer*, *Unten*/*Oben*, *4 Okt*, *Zurück*, *{count} Änd.*). A headless test draws the Edit panels at 480 × 360 in a child process per language and checks the painted bounds of the pedal row, the bottom row, an inspector field row and the note-list row.
- **Chinese font (replaces T-081's D4 choice, at the maintainer's request for a more calligraphic face):** a subset of LXGW WenKai Screen 1.530 (霞鹜文楷 屏幕阅读版, OFL 1.1), regular-script strokes that stay legible at 12 px. 1.9 MB, 4 154 code points, `crates/gui/assets/fonts/InstrumentsKaiSC-Subset.ttf`. Its OFL reserves the names "LXGW" and 霞鹜 for modified versions other than web fonts, so `scripts/subset-cjk-font.sh` renames the subset *Instruments Kai SC* and refuses to write one whose font names still carry a reserved name; copyright, manufacturer and licence records keep the attribution. The OFL text ships as `OFL-LXGWWenKaiScreen.txt`. The source is the release file `LXGWWenKaiScreen.ttf` from github.com/lxgw/LxgwWenKai-Screen.
- **Review:** Codex implemented; GLM reviewed twice. Round 1 found one code defect (the String scope's four headings were English) and eight wording points, all applied. Codex's 12-point combo font for one long Chinese value label and its em-dash exception to the German Latin-1 rule were removed; the labels were reworded instead.
- **Verified:** fmt, clippy, nextest 765 passed / 3 skipped, bundle, clap-validator 38 passed / 6 skipped, the smoke test with captures of Play and Edit in German and Chinese at 480 × 360 and 720 × 400 and the Chinese presets view.
- **Left over:** the maintainer reads the German, a native speaker reads the Chinese (see *Left over* in [[backlog|Backlog]]).
