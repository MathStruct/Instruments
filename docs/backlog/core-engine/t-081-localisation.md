---
title: "T-081 — Localisation: the editor and the standalone app in English, German and Chinese"
---
# T-081 — Localisation: the editor and the standalone app in English, German and Chinese

**Status:** done (German and Chinese wording checks pending) · **Area:** rust, gui, plugin, standalone · **Depends on:** [[t-080-short-labels-and-hover-descriptions|T-080]]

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

## Implementation design (2026-12-12)

Scope: the plugin's editor. The standalone app draws no egui controls and its console output stays English, so it reads no language. CLAP parameter names (`ParamDesc::name`) stay English: they are the host's names (T-080).

- **Catalogues:** `crates/gui/assets/i18n/de.toml` and `zh-Hans.toml`, compiled in with `include_str!`. Flat quoted keys, exactly T-080's (`"param.a4.short" = "…"`). English is not a file: the code's text stays the source and the fallback. Parsed once into a static map on first use.
- **Module `instruments_gui::i18n`:** `Language { English, German, SimplifiedChinese }` with tags `en`, `de`, `zh-Hans` and native names (*English*, *Deutsch*, *简体中文*, never translated). The current language is **one process-wide value** (an atomic). That matches D3: the language belongs to the user, so every open editor in a host process shows the same one and a change in one editor reaches the others. A lookup takes the full key and the English text and returns the translation, or the English when the key is missing.
- **Call sites:** `UiText` knows its namespace (the macro fills it), and `short()` / `description()` return the current language's text; the fields stay the English source. Parameter and field text is looked up with an explicit namespace (`param`, `note`, `string`), since a `ParamDesc` does not carry one. `describe`, `describe_param` and the templates use the translation. Inspector search matches the translated label and the English host name.
- **Meter:** `Meter::show` takes a channel enum instead of comparing with `"L"` (*Notes from T-080*).
- **Language choice (D3):** order of precedence: the environment variable `INSTRUMENTS_LANGUAGE` (a tag; for the smoke test and for users), then `language` in `<data directory>/Instruments/settings.toml` (the directory of `instruments_instrument::presets::data_directory`, which holds presets and tunings), then the system locale (`zh*` → Simplified, `de*` → German, otherwise English). The Details panel has a *Language* chooser: *System* plus the three native names; choosing writes the file atomically on the GUI thread (choosing *System* removes the key). An unreadable file or unknown tag falls back to the system locale without an error dialog.
- **Font (D4):** Noto Sans CJK SC Regular (the same glyphs as Noto Sans SC, OFL 1.1) subset by `scripts/subset-cjk-font.sh` (fontTools' `pyftsubset`) to GB 2312 level 1 (3 755 hanzi), CJK punctuation, and every character of `zh-Hans.toml`. The subset is committed under `crates/gui/assets/fonts/` with `OFL-NotoSansSC.txt` beside it, so the build needs no network and `cargo xtask package` copies the licence with the other `.txt` files. A test fails when a character of the catalogue is missing from the subset, so the script must be rerun after a translation change. It is installed as the last fallback of both egui font families in every editor (the language names need it in any language), with a small scale tweak so hanzi read at the height of the Latin text.
- **Rules per language** (replacing T-080's Latin-1 rule): English and German stay within Latin-1. Chinese may also use characters from the subset font. Every label in every language fits 106 points at the default size, with the CJK font loaded. Every key of `text_pairs()` exists in each catalogue, no catalogue has a key that `text_pairs()` lacks, and every string has the same `{placeholder}` set as its English source.
- **Translations (D5):** drafted by the implementing model. A second model reviews the Chinese and the German. The maintainer checks the German before release, and Chinese gets a native speaker before release where possible.
- Hard-coded English the editor still shows outside the T-080 catalogues (parameter value labels, units, group headings, status messages) is listed in *Outcome* as a follow-up rather than translated here.

## Done when

- A test fails if any key is missing in a language or a placeholder differs.
- GUI smoke test screenshots in all three languages, with no clipped labels at the editor's smallest size.
- The font's OFL text is in the release archive (check in `cargo xtask package`).

## Outcome (2026-12-12)

- `instruments_gui::i18n`: `Language`, one process-wide current language, `lookup` with the English fallback, catalogues `crates/gui/assets/i18n/de.toml` and `zh-Hans.toml` (218 keys each). `UiText` carries its namespace; `short()` / `description()` translate; `texts::param_short` and `describe_param` take the namespace (`param`, `note`, `string`). `Meter::show` takes `meter::Channel`.
- Language choice: `crates/plugin/src/gui/language.rs` (`INSTRUMENTS_LANGUAGE` → `<data directory>/Instruments/settings.toml` → `sys-locale`), read once per host process; chooser at the top of **Details**, disabled while the environment variable is set; *System* removes only the `language` key. Save errors show in the panel (English).
- Font (since [[t-089-translate-the-remaining-editor-text|T-089]] replaced by an LXGW WenKai Screen subset, *Instruments Kai SC*): `crates/gui/assets/fonts/NotoSansSC-Subset.otf` (1.8 MB CFF, 4 148 code points: GB 2312 level 1, CJK punctuation and fullwidth forms, every catalogue character), regenerated by `scripts/subset-cjk-font.sh /usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc` (face *Noto Sans CJK SC*, found by name); installed with a 1.05 scale as the last fallback of both families. `OFL-NotoSansSC.txt` is in `CREDITS` and in the release archive (xtask test `package_stages_the_chinese_font_licence`). Scala's *None* / *Default* entries are now their own choice, not a string compared with a file name.
- Tests: catalogue keys, extra keys and placeholders per language (with a unit test of the checker); German Latin-1; every catalogue character in the subset font, both families; every label ≤ 106 points in each language with the CJK font; header fits at 480 × 360 and 720 × 400; the AccessKit sweep in German and Chinese (child processes, since the language is process-wide); settings precedence and round trip in a temporary directory; locale mapping.
- Smoke test: `GUI_SMOKE_LANGUAGE=en|de|zh-Hans` sets `INSTRUMENTS_LANGUAGE`. Captures of Play in all three languages at 480 × 360 and 720 × 400 drew without clipped labels.
- Translations drafted by Codex (implementation); GLM-5.3 reviewed code and translations (D5's second model): no code defect, eight wording points, seven applied (German *Streckung*, *Loslassgeräusch*, *Gain*, *Resonanztöne*, *Lastanpassung*; Chinese 拉伸量 / 拉伸调律, 停算阈值); *Alle Saiten zurück* exceeds 106 points, so *Alle Saiten rücks.* stays.
- Not translated (follow-up [[t-089-translate-the-remaining-editor-text|T-089]]): parameter value labels and units, group headings (*Tuning*, *Hammer*, *Output after Gain dBFS*, *Inspector*, *Model*, preset sections), pedal names and states, the keyboard legend, reset questions, Scala/MTS-ESP status and errors, preset status messages, model and font credits.

