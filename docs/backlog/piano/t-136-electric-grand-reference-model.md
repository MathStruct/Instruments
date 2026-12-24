---
title: "T-136 — Electric grand: reference model in Julia"
---
# T-136 — Electric grand: reference model in Julia

**Status:** open (proposed) · **Scope:** julia, piano · **Depends on:** [[t-134-electric-grand-sources-and-decisions|T-134]]; T-096 (done)

**Read for that:** [[t-096-piano-from-published-physical-measurements|T-096]] (*Design*), [[t-058-physical-strings|T-058]], [[t-060-phantom-partials|T-060]], [[piano-04-stiffness-and-inharmonicity|Piano 04]], [[piano-06-bridge-and-soundboard|Piano 06]], [[piano-07-unisons-and-coupled-strings|Piano 07]].

**What:** A new design for the generator of the literature pianos (`training/src/piano/LiteraturePiano.jl`), with its own scale, string counts, hammers and dampers from the table of T-134. Two things are new:

- **The end of the strings.** No soundboard takes the energy. The bridge sits on a stiff frame, so its mobility is far smaller and the decays are set by the strings themselves. How much the frame still couples unisons and keys is unknown and has to be stated as an assumption, with its effect shown.
- **The output** is the force of the strings on the pickups instead of radiated sound: a weight per string and partial, then the pickup with its input circuit as a linear filter. Check whether bridge force from both polarisations and from the longitudinal motion counts; a pickup under the string may pass phantom partials that a soundboard hides.

**Done when:** Partial frequencies follow the stiff-string law for the chosen scale; halving the bridge mobility changes decays as derived; the pickup signal of one string agrees with the force computed directly; the energy never grows; the generator exports a model with golden vectors; listening clips for the maintainer.
