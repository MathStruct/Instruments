---
title: "T-075 — Diagnose and correct the upper register"
---
# T-075 — Diagnose and correct the upper register

**Status:** done · **Scope:** piano, julia, rust · **Depends on:** T-074

**Read for that:** [[treble-review|Treble review]], [[t061-validation|T-061 validation]].

**What:** Reproduce the isolated-note table. Record the model hash, preset, tuning source, sample rate and quality from an affected session. Build a B6–C8 chromatic listening set with matched and original levels. Include soft, medium and hard notes, both mics, a lower-register control, held notes, releases and repeated notes. Audit the pitch target, attack balance and interpolation in that order. Test each candidate fix independently. Exercise downward tuning across quality cutoffs with the single-mode fixture in the review.

**Done when:** Publish per-key and per-layer pitch, matched/missing partials, attack-to-ring energy, decay, stereo differences and listening results. Include independent recordings for the previously unseen top keys or mark them unvalidated. Adopt a correction only when blinded listeners prefer it on the affected notes, the targeted metric improves on held-out takes and lower-register, golden, sample-rate and CPU checks pass. Record an inconclusive outcome if the complaint persists.

**Outcome (2026-12-11):** [[t075-treble|Upper-register diagnosis and blind listening trials]]. The cutoff fix and the objective slice are implemented. The maintainer listened to all the trials and reports that the upper register now sounds far better and that he cannot tell the clips from the original. The complaint no longer persists, so the affected session's settings were not needed. No trial was preferred, so none of the three experimental model edits (C8 pitch, C8 attack, A7–C8 interpolation) is adopted, and the published model stays unchanged. The nine top keys without their own Salamander strike stay unvalidated (see below).
