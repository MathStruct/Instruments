---
title: "E-001 — Check the series' figures and references against primary sources"
---
# E-001 — Check the series' figures and references against primary sources

**Status:** done (2026-12-23) · **Scope:** docs, epiano · **Depends on:** —

**Read for that:** [[electric-piano-00-overview|Electric piano 00]] (last box), [[electric-piano-12-fitting-to-recordings|Electric piano 12]]; then each page as its figures are checked.

**What:** Pages 00–14 were written without checking every number. Go through all figures marked *about* and every literature entry of [[electric-piano-00-overview|Electric piano 00]], and check them against the service manuals, schematics and papers.

- Rhodes: tip hardness, strike points, tine and tonebar data, pickup geometry, coil and harp wiring, tone network, Suitcase preamp and vibrato.
- Wurlitzer 200A: reed data, plate voltage and bias network, preamp, tremolo rate and optocoupler, power amplifier, speakers.
- Each figure ends as *sourced* (with the source), *varies* (with the range) or *unknown* (then listed for [[e-005-record-and-measure-instruments|E-005]] to measure).
- Collect the values the reference models need in one table with units and sources. Copy no third-party table verbatim ([[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]).

**Done when:** No unsourced *about* is left without a verdict; the literature list is verified; the parameter table exists and names its gaps.

## Outcome (2026-12-23)

The parameter table with verdicts, sources and gaps is [[electric-piano-15-parameters-and-sources|Electric piano 15]]. The series was corrected where the sources disagree with it; no *about* is left in it. What matters for the next tasks:

- **Wrong before:** the bass tine's motion (one source, without method: up to 50 mm, not a millimetre or two); the strike point in the bass (a third of the tine, not close to the clamp); the 200's tremolo (a diode, not optical); the Wurlitzer input high-pass (an estimated 1–2 kHz, not the low end); "Bass Boost" (a bass cut).
- **Doubtful:** that the tonebar must be tuned closely, and so the two-mode decay.
- **Found:** tine dimensions, hammer tip zones, gaps, wiring, one harp's inductance, decay times of one instrument, overtone ratios of one key, the 200A's and the Suitcases' schematics, plate voltages, tremolo rates.
- **Still unknown:** pickup curves, hammer mass and stiffness, contact times, reed decays and tip masses, tremolo gain curves.

**Literature:** every electric-piano entry was checked against its publisher's or Crossref's record; one title was corrected, page numbers and two entries added (Gabrielli et al. 2020; Shear & Wright 2011). **Not read:** Gabrielli et al. 2020, Pfeifle & Münster 2017 (only its short DAGA version), the journal version of Falaize & Hélie (only its DAFx-15 version) and the DAFx-17 paper, whose server did not answer. The first two probably fill several gaps; have them before planning [[e-005-record-and-measure-instruments|E-005]] if possible.

**Review:** independently reviewed by GPT (`gpt-6.2-sol`, read-only) on 2026-12-23: 11 findings, 9 in the recheck and 6 on wording in a last look, all accepted; the last 6 corrections were not looked at again. They corrected overclaims (input corner, harp resonance, tip mass, tine motion, two-mode decay), named the open DAGA paper and the Suitcase schematics, and fixed dependencies in E-008, E-013, E-015 and E-017.
