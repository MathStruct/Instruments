---
title: "E-008 — Model files for bars with pickups and for the Clavinet"
---
# E-008 — Model files for bars with pickups and for the Clavinet

**Status:** done (2026-12-24) · **Scope:** julia, rust, architecture, epiano · **Depends on:** [[e-004-electric-piano-spec|E-004]], [[e-006-spike-pickup-map|E-006]], [[e-007-spike-clavinet-string|E-007]], T-122 (step 4)

**Read for that:** [[model-pipeline|Model pipeline]], [[piano-model-file|Piano model file]], [[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[electric-piano-13-real-time-implementation|Electric piano 13]].

**What:** Define one format page and version for the new model kinds: a **bar–pickup** kind (Rhodes, Wurlitzer) and a **string–pickup** kind, the first of the instrument *Electric Clavichord* (D2 of [[e-004-electric-piano-spec|E-004]]).

- Bars: modes, decays, tip weights, damped rates; hammer pulses per velocity; pickup map family and parameters; key range.
- Clavinet: the string, tip, anvil and yarn values that [[e-010-clavinet-reference-model|E-010]] needs, plus pickup positions; modes and matrices can be computed from them at load time or stored, to be decided here.
- Both: the output chain as a list of stages with parameters, optional noises, sources and licence, golden vectors.

Julia writer and validator, Rust reader with the same checks, on the generic part that T-122 splits out.

**Done when:** The page exists; a synthetic model of each kind goes through write, validate and read; malformed files are refused on both sides with a clear error.

## Outcome (2026-12-24)

The format is on [[electric-piano-model-file|Electric piano model file]]: `electric-piano` / `bar-pickup` and `electric-clavichord` / `string-tangent`, both version 1.

- **Physical values, not coefficients or matrices.** The question left open above is decided for computing at load: a file then serves every sample rate and stays small (a clavichord key is 19 numbers).
- **Julia** (`training/src/epiano/EPianoModelFile.jl`) writes, checks and reads both; **Rust** (`crates/electric-piano`, new) checks and reads both. The crate is to hold the engines of E-011 and E-012 as well.
- **Models:** the Tine Piano and the Reed Piano of [[e-009-bar-pickup-reference-model|E-009]] with golden vectors of 3 s, in `models/electric-piano/`. The clavichord has only a made-up test file until [[e-010-clavinet-reference-model|E-010]].
- **Tests:** `training/test/epiano_model_file.jl`, `crates/electric-piano/tests/model_files.rs`: files written by Julia are read in Rust with the same values; the same faults are refused on both sides, and the Rust tests check that the error names the fault.
- **Left out of version 1:** noises, amplifiers, tone networks. The golden tolerance (10⁻³ of the peak) is provisional until E-011.
- **Review:** one other model family (Codex), nine findings, none in the physics, all fixed with tests: golden events that did not say what the output holds (a note struck again, a release after the end), rules that differed between the two readers, a test that passed for the wrong reason, and figures on [[electric-piano-21-what-the-sources-contain|Electric piano 21]]. A second family is still to review it before `main`.
