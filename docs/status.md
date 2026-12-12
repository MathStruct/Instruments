---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-081-localisation|T-081]] is done. The editor is in English, German and Simplified Chinese. `instruments_gui::i18n` holds the language, one value per process. The TOML catalogues in `crates/gui/assets/i18n/` are checked against T-080's `text_pairs()` for keys, placeholders, characters and the 106-point label width. **Details → Language** stores the choice in `<data directory>/Instruments/settings.toml`. `INSTRUMENTS_LANGUAGE` overrides that choice, and without either the system locale decides. A Noto Sans SC subset of 1.8 MB is the fallback font, and its OFL text is in the release archive. Codex implemented and translated. GLM reviewed the code and found no defect. It reviewed the wording too, and 7 of its 8 points were applied. Value labels, group headings, pedal states and messages are still English: [[t-089-translate-the-remaining-editor-text|T-089]].

## Next task

[[t-082-midi-mapping-per-control|T-082]] MIDI mapping per control: right click to learn, forget, invert or limit, with a lock-free CC table. All decisions are made. T-089 (the remaining English) is the alternative. If the Pi 3 is reachable (`ssh pi true`), [[t-078-room-in-the-products|T-078]] part C's measurement can go first.

**Read for that:** [[t-082-midi-mapping-per-control|T-082]] and the pages under its *Read for that*.

## Hints for the next session

- The language is process-wide (`i18n::set_language`). Tests that need another language run in a child process (`check_localised_control_descriptions` in `crates/plugin/src/gui/tests.rs`).
- After any change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`. Rerun `scripts/subset-cjk-font.sh /usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc`.
- German labels are tight at 106 points (*Alle Saiten rücks.*); the width test names the offender.
- Worktrees `../Instruments-t081` and `../Instruments-t081-review` can be removed. `../Instruments-t080-review` holds review probes, and `../Instruments-codex` and `../Instruments-vibe` hold old uncommitted changes.
