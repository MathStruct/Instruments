---
title: "T-125 — A regression check for sound and speed"
---
# T-125 — A regression check for sound and speed

**Status:** open (proposed) · **Scope:** ci, rust, julia · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Evaluation*), [[testing-and-evaluation|Testing and evaluation]], [[t-022-evaluation-protocol|T-022]].

**What:** CI checks golden vectors, which prove that Rust equals Julia, not that a change sounds no worse. The scores (T-022, T-066) are run by hand, and the benchmarks are reported weekly without a comparison.

- A small score run on fixed notes with committed reference *features* (not recordings), compared with committed values and a tolerance.
- Deterministic cost figures that do not depend on the runner: active partials, contact solver iterations and instruction counts for `pi_passage` and `chord_attack`, compared with committed values.
- Extend the scores where they see nothing today: the note after 2 s, the two channels against each other (the spectral distance sums their power, the partial scores use the louder one of each recording), chords and repeated notes on the *same* piano, the first 50 ms on its own.

**Done when:** A deliberately worse model and a deliberately slower kernel both fail the check, an unchanged tree passes ten times in a row; run time on CI below 5 minutes; licences per ADR-0007.
