---
title: "E-028 — Ship: default models, demos, documentation, release"
---
# E-028 — Ship: default models, demos, documentation, release

**Status:** open (proposed) · **Scope:** rust, data, docs, epiano · **Depends on:** [[e-013-choose-the-instrument|E-013]], [[e-014-parameters-editor-and-presets|E-014]], [[e-024-voicing-setup-and-age|E-024]], [[e-026-quality-levels-and-cost|E-026]], [[e-027-evaluation-and-listening|E-027]]

**Read for that:** [[releases|Releases]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-040-demo-renders|T-040]], [[t-113-distribution-packages|T-113]].

**What:** Choose the default model per instrument from the listening verdicts. Put licences and attribution in the model directories, `NOTICE` and the about box; NC-derived models stay separate downloads. Demo renders per instrument, README and [[index|index]], package descriptions; check that the product uses only the names of Spec 006 (*Names*), look those up in the trademark registers, and add the note that the project is not affiliated with the owners of the original names. Bring pages 00–14 and the Clavinet pages in line with what was built, and close T-031.

**Done when:** All gates and both validators pass on the release build; a fresh install plays all three instruments on the desktop and the Pi 3; T-031 is moved to [[done|Done]].
