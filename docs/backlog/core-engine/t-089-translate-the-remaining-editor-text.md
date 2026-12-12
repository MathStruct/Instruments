---
title: "T-089 — Translate the editor text T-081 left in English"
---
# T-089 — Translate the editor text T-081 left in English

**Status:** open · **Scope:** rust, gui · **Depends on:** [[t-081-localisation|T-081]]

**Read for that:** [[t-081-localisation|T-081]] (*Implementation design*, *Outcome*), [[t-080-short-labels-and-hover-descriptions|T-080]] (*Outcome*: keys and `ui_texts!`), [[spec-003-piano-editor|Spec 003]] (*Control text*).

**What:** T-081 translated the T-080 catalogues (labels and descriptions of controls). A German or Chinese editor still shows English in: parameter value labels (`ParamDesc::labels`: *Recorded*, *Equal*, *On*/*Off*, qualities) and units; group headings (`crates/piano/src/editor.rs` groups, *Output after Gain*, *dBFS*, *Inspector*, *Model*, the preset sections); pedal names and states (*Sustain*, *Sostenuto*, *Soft*, *Up*, *Down*, *Half n %*) and the keyboard legend; the inspector's readouts, empty states, reset questions and input errors; Scala and MTS-ESP status and file errors; preset status messages; *Could not save language*. Where they are (2026-12-12): `crates/piano/src/params.rs` (groups, value labels, units), `crates/piano/src/editor.rs`, `editor/keyboard.rs`, `editor/inspector.rs`, `editor/tunings.rs`, `crates/piano/src/tuning.rs`, `crates/piano/src/presets.rs`, `crates/instrument/src/presets.rs`, `crates/plugin/src/gui.rs`, `crates/plugin/src/gui/presets.rs`, `crates/plugin/src/gui/language.rs`. Decide per kind of text: keys under the same namespaces, value labels as `param.<key>.value.<n>` (the host's value text stays English like the parameter names), messages as whole templates with placeholders. Model credits and licence texts stay as published.

**Done when:** the T-081 catalogue test covers the new keys in both languages; a smoke capture of Play and Edit in German and Chinese shows no English except names (A4, MTS-ESP, Scala, model names) and units the languages share.
