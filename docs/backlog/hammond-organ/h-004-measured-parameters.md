---
title: "H-004 — Replace the estimates by documented or measured values"
---
# H-004 — Replace the estimates by documented or measured values

**Status:** open · **Scope:** julia, data · **Depends on:** H-002

**What:** Everything marked *estimate* in `crates/hammond/src/model.rs`, first the ones that are heard most: vibrato line (section values, tap positions), percussion times and levels, busbar load, wheel levels and harmonics, pedal mixture, horn directivity and voicing. Sources: the service manual; Werner, Dunkel and Germain, DAFx-16, for the vibrato (dafx.de was not reachable from the cloud session); recordings that pass [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]; a real organ. With the first fitted values, a model file and Julia golden vectors ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]); until then there are none.

**Done when:** Each constant names its source, and the Rust engine passes Julia golden vectors per stage.
