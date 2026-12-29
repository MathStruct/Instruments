---
title: "O-009 — Chinese texts for the organ"
---
# O-009 — Chinese texts for the organ

**Status:** built, reviewed by two other model families 2026-12-29, [[t-133-assemble-the-instruments|T-133]] · **Scope:** gui, docs · **Depends on:** O-006

**What:** translate the `organ` texts and parameters in `crates/gui/assets/i18n/zh-Hans.toml`, then rebuild the font subset with `scripts/subset-cjk-font.sh` (it needs the original font and fontTools, which the first session did not have). Remove the exception for the organ in `editor_catalogues_have_unique_keys_and_valid_text`.

**Done when:** that test passes without the exception.

## Built (2026-12-24)

All texts of the organ are translated and the exception in the test is gone. The font was rebuilt from LXGW WenKai Screen 1.530 (its GitHub release) with the script. The old subset already held every character needed: the script always takes all of GB 2312, so the first reason for the exception did not apply.

**Left:** a reader of Chinese who knows organs should check the terms, above all the stops (主音管 Principal, 闭管 Gedackt, 弦音管 Salicional, 天音管 Voix céleste, 低音闭管 Subbass) and the keyboards (主键盘 Great, 强弱键盘 Swell, 脚键盘 Pedal). They were chosen without a published source.
