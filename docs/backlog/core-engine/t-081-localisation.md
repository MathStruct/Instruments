---
title: "T-081 — Localisation: the editor and the standalone app in English, German and Chinese"
---
# T-081 — Localisation: the editor and the standalone app in English, German and Chinese

**Status:** open (D1–D5 decided by the maintainer 2026-12-12) · **Area:** rust, gui, plugin, standalone · **Depends on:** [[t-080-short-labels-and-hover-descriptions|T-080]]

**Read for that:** [[t-080-short-labels-and-hover-descriptions|T-080]] (D3: text keys), [[adr-0006-gui-with-egui|ADR-0006]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]] (font licences ship like data licences), `crates/gui/src/wordmark.rs` (how fonts and their OFL texts are already bundled), [[t-026-standalone-app|T-026]] (settings file), [[releases|Releases]].

**Why:** the maintainer wants English, German and Chinese (2026-12-12). egui's default fonts have no CJK glyphs, so Chinese needs a font, and every text must come from a catalogue instead of the code.

## What

1. A text catalogue per language for every key of T-080 (labels, descriptions, menus, messages, the standalone app's console output stays English).
2. The language: from the system locale, overridable in the editor and remembered per user (D3).
3. A CJK font loaded as a fallback in egui (D4), its licence in the bundle's licence texts.
4. Layout checks: German labels are longer, Chinese glyphs need a slightly larger size to read at the same height.

## Decisions (decided by the maintainer 2026-12-12: D1 Simplified, D2–D5 the proposals)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Which Chinese | (a) **Simplified (zh-Hans)**; (b) Traditional (zh-Hant); (c) both | **(a) — decided:** Simplified only |
| **D2** | Catalogue format | (a) **Fluent (`.ftl`, the `fluent` crates) compiled into the binary**; (b) a TOML table per language, plain key → string, with `{name}` placeholders; (c) gettext `.po` | **(b)** first: our texts have almost no plurals or grammar that needs Fluent; a test checks every key exists in every language and every placeholder matches. Switch to (a) if plurals appear |
| **D3** | Where the choice is stored | (a) **per user (the user data directory that already holds presets and tunings), shared by plugin and standalone; default from the system locale**; (b) in each project's state | **(a)**: a language belongs to the player, not the song; a project opened on another machine shows that machine's language |
| **D4** | CJK font | (a) **Noto Sans SC (OFL), subset at build time to the glyphs the zh catalogue uses plus common hanzi (GB 2312 level 1, ~3 800), about 1–2 MB**; (b) the full font, ~10 MB per binary; (c) the system's CJK font at run time | **(a)**: works on every platform without depending on what is installed; user-typed Chinese preset names outside the subset show as boxes (documented). (c) as a later fallback for those |
| **D5** | Who translates | (a) **a helper model drafts, the maintainer checks German; Chinese reviewed by a second model and, where possible, a native speaker before release**; (b) machine translation only | **(a)**: the descriptions use piano terms (una corda, sostenuto, hammer contact) a literal translation gets wrong |

## Notes from T-080

- The catalogues to translate: `text_pairs()` in `instruments_gui::texts`, `instruments_piano::editor` and `instruments_plugin::texts` (see [[t-080-short-labels-and-hover-descriptions|T-080]] *Outcome*).
- `crates/gui/src/meter.rs` `Meter::show` picks its text by comparing the channel argument with `LEFT_METER.short` (`"L"`); pass the channel as an enum before the short labels are translated.
- T-080's test keeps all texts within Latin-1 for the default egui fonts; German stays within Latin-1, but Chinese needs the CJK font (D4) and a per-language rule in that test.

## Done when

- A test fails if any key is missing in a language or a placeholder differs.
- GUI smoke test screenshots in all three languages, with no clipped labels at the editor's smallest size.
- The font's OFL text is in the release archive (check in `cargo xtask package`).
