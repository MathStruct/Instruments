---
title: "E-008 — Model files for bars with pickups and for the Clavinet"
---
# E-008 — Model files for bars with pickups and for the Clavinet

**Status:** open (proposed) · **Scope:** julia, rust, architecture, epiano · **Depends on:** [[e-004-electric-piano-spec|E-004]], [[e-006-spike-pickup-map|E-006]], [[e-007-spike-clavinet-string|E-007]], T-122 (step 4)

**Read for that:** [[model-pipeline|Model pipeline]], [[piano-model-file|Piano model file]], [[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[electric-piano-13-real-time-implementation|Electric piano 13]].

**What:** Define one format page and version for the new model kinds: a **bar–pickup** kind (Rhodes, Wurlitzer) and a **string–pickup** kind, the first of the instrument *Electric Clavichord* (D2 of [[e-004-electric-piano-spec|E-004]]).

- Bars: modes, decays, tip weights, damped rates; hammer pulses per velocity; pickup map family and parameters; key range.
- Clavinet: the string, tip, anvil and yarn values that [[e-010-clavinet-reference-model|E-010]] needs, plus pickup positions; modes and matrices can be computed from them at load time or stored, to be decided here.
- Both: the output chain as a list of stages with parameters, optional noises, sources and licence, golden vectors.

Julia writer and validator, Rust reader with the same checks, on the generic part that T-122 splits out.

**Done when:** The page exists; a synthetic model of each kind goes through write, validate and read; malformed files are refused on both sides with a clear error.
