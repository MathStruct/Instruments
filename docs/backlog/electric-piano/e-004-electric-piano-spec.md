---
title: "E-004 — Spec 006: the electric pianos (Tine Piano, Reed Piano, Electric Clavichord)"
---
# E-004 — Spec 006: the electric pianos (Tine Piano, Reed Piano, Electric Clavichord)

**Status:** in progress: drafted (2026-12-24), waiting for the maintainer · **Scope:** spec, epiano · **Depends on:** [[e-001-check-the-series-figures|E-001]], [[e-002-clavinet-explanatory-pages|E-002]], [[e-003-data-survey-and-licences|E-003]]

**Read for that:** [[electric-piano-00-overview|Electric piano 00]] (*Questions for the electric piano spec*), the Clavinet pages of [[e-002-clavinet-explanatory-pages|E-002]], [[spec-001-physical-piano|Spec 001]] (as a model), [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], [[adr-0010-interchangeable-model-kinds|ADR-0010]].

**What:** Write `specifications/spec-006-electric-pianos.md`: goal, requirements, controls, budget, acceptance, out of scope. It is orientation for a first running version, not a complete design. The maintainer decides these; D2 is **accepted** (2026-12-23), the other recommendations are proposals:

| | Question | Recommendation |
| --- | --- | --- |
| D1 | Reference instruments | Rhodes Mark I Stage 73, Wurlitzer 200A, Clavinet D6 |
| D2 | One instrument or several | **Accepted (2026-12-23):** *Electric piano* with the Rhodes and the Wurlitzer as models, *Clavinet* as an instrument of its own: it has other controls and no sustain pedal, and ADR-0010 gives an instrument's kinds one parameter list. Both share the pickup and circuit code |
| D3 | CP-70/80 | **Decided (2026-12-24):** not here; a variant of the piano, tasks from [[t-134-electric-grand-sources-and-decisions\|T-134]] |
| D4 | Amplifiers | DI always; built-in chains that can be bypassed; external valve amplifier decided in [[e-021-external-valve-amplifier\|E-021]] |
| D5 | Circuit depth | behavioural first, circuit-level only where a comparison shows a difference |
| D6 | Voicing, setup and age as controls | yes, after the first fits ([[e-024-voicing-setup-and-age\|E-024]]) |
| D7 | First models | from published values ([[e-009-bar-pickup-reference-model\|E-009]], [[e-010-clavinet-reference-model\|E-010]]), so that something plays before the data is there; fitted ones replace them |
| D8 | Raspberry Pi 3 | all three playable on it; level set after the spikes |

**Done when:** The maintainer has accepted the spec and D1–D8; the pages of the tasks below are corrected to match.

**Names (2026-12-24):** the maintainer wants names without trademarks. In the product the Rhodes is the **Tine Piano**, the Wurlitzer the **Reed Piano**, the Clavinet the **Electric Clavichord**; see *Names* in the spec. The table above keeps the real names, for the instruments meant.

**Draft:** [[spec-006-electric-pianos|Spec 006]] (2026-12-24), status *proposed*. Its open questions are at the top: D1 and D3–D8 from above, and D9–D13, which came up in E-002, E-003 and E-007.
