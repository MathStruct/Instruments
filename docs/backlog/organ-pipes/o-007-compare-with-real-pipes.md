---
title: "O-007 — Compare the pipes with recordings of real ones"
---
# O-007 — Compare the pipes with recordings of real ones

**Status:** open · **Scope:** julia, evaluation · **Depends on:** O-002, O-003

**Read for that:** [[spec-004-pipe-organ|Spec 004]] (*Known weaknesses*), [[pipe-organ-12-fitting-to-recordings|Pipe organ 12]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]].

**What:** the organ has only been checked against its own reference model and published laws. Find recordings of single pipes whose licence allows it, and compare steady spectrum, speech time, pitch against pressure and breath noise per stop family. Start with the bass, whose slow speech is the likeliest fault. Collect the maintainer's listening notes here as well.

**Done when:** a page in `docs/evaluation/` reports the differences per family with the data's source and licence, and each voicing value is confirmed, changed with a reason, or marked as unknown.
