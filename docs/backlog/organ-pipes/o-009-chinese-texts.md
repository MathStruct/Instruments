---
title: "O-009 — Chinese texts for the organ"
---
# O-009 — Chinese texts for the organ

**Status:** open · **Scope:** gui, docs · **Depends on:** O-006

**What:** translate the `organ` texts and parameters in `crates/gui/assets/i18n/zh-Hans.toml`, then rebuild the font subset with `scripts/subset-cjk-font.sh` (it needs the original font and fontTools, which the first session did not have). Remove the exception for the organ in `editor_catalogues_have_unique_keys_and_valid_text`.

**Done when:** that test passes without the exception.
