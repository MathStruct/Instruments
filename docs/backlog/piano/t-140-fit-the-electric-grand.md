---
title: "T-140 — Fit the electric grand to recordings"
---
# T-140 — Fit the electric grand to recordings

**Status:** open (proposed) · **Scope:** julia, data, piano · **Depends on:** [[t-135-electric-grand-data-and-measurements|T-135]] (usable data), [[t-136-electric-grand-reference-model|T-136]]

**Read for that:** [[piano-12-fitting-to-recordings|Piano 12]], [[t-061-fit-and-validate|T-061]], [[t-022-evaluation-protocol|T-022]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]].

**What:** Run the piano's analysis on the notes and fit inharmonicity, decays, unisons, hammers and the pickup's response. The data is the free CP80 set of T-135: normalised and without releases, so levels, the velocity law and the dampers stay on published values or estimates. Its chain is not documented; if it was recorded directly, as is likely, there is no room and no microphone, so some things are easier to see than on a grand: the decay of a string on a stiff end, and the strike position as a comb. What is hard to separate is the pickup's response from the hammer's spectrum; use several velocities and say what stays ambiguous. The tone controls were at neutral.

**Done when:** Partial frequencies within a few cents and decays compared with recordings on keys and velocities left out of the fit; parameters that the data does not determine are named; the fitted model is exported with its sources and licence.
