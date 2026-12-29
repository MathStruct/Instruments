---
title: "H-003 — Independent review and first listening"
---
# H-003 — Independent review and first listening

**Status:** open · **Scope:** review · **Depends on:** H-002

**What:** Two reviewing families other than the author's check `crates/tonewheel-organ` (numerical and real-time code, `AGENTS.md`); the maintainer listens to the three pieces of [[h-002-engine-stage-1|H-002]]. To listen for first: level of the click, percussion level and decay, depth of V1–V3, brightness of the horn, strength of the rotation. These are estimates.

**Done when:** Findings are recorded with their regression tests; the verdict of the listening is here.

## Listening

- 2026-12-23, maintainer, `stages.wav`, `jazz.wav`, `gospel.wav` of commit `970532f`: "sounds so far good"; the last part of `stages.wav` sounds distorted. That part is the overdrive stage (*Drive* 0.8, while `jazz` uses 0.35 and `gospel` 0.45). The maintainer keeps the range of *Drive* as it is: who wants less sets it lower. Not judged one by one yet: click, percussion, vibrato depth, horn.
- Independent review: done 2026-12-29 by two other model families, static; findings, fixes and open points in [[t-133-assemble-the-instruments|T-133]] (*Review*).
