---
title: "T-064 — Ship T-051's six-layer model: Salamander v1 and v2 as excitation layers"
---
# T-064 — Ship T-051's six-layer model: Salamander v1 and v2 as excitation layers

**Status:** done · **Scope:** julia, rust, piano · **Depends on:** T-051

**Read for that:** [[t-051-soft-layers-refit-experiment|T-051]] (*Result*, *Decision*), [[piano-notes|Piano notes]] (*Plugin*: what a new model directory changes), [[piano-model-file|Piano model file]].

**What:** the maintainer decided (2026-12-07) to ship T-051's six layers. T-007's `build` takes T-051's fitted v1/v2 (`t051_partials.csv`, `t051_fast.csv`) as layers at MIDI 13.5 and 30.5 beside v4–v16, as T-051's experimental model did (the four layers' modal basis unchanged; the attack's v1/v2 rows what the shipped model gave at those velocities). Below v1 T-050's slope and T-035's tilt stay, now from v1 (they act only below MIDI 13.5). The format stays v5; model `salamander-c5/2026-12-07-r3` replaces `2026-12-07-r2`, with new golden output; the Rust paths and the real-model test follow; demos re-rendered (T-040).

**Done when:** the new model directory is built and validated, the Rust, Julia and plugin gates are green, the demos are refreshed, and the vault names the new model.

## Outcome (2026-12-07)

- T-007's `build` is now `build_tables6`: T-038's four layers as the modal basis, T-051's v1/v2 (`t051_partials.csv`, `t051_fast.csv`) as excitation layers below them (`with_soft_layers`, moved from T-051's driver, which now writes the four-layer tilt-law model beside its own for `compare`). Model `salamander-c5/2026-12-07-r3`: `model.safetensors` byte-identical to T-051's experimental model, 3.17 MB (+37 %); `2026-12-07-r2` deleted. Golden output re-rendered (25 events, peak 1.115).
- Rust: only the model path (engine, plugin, presets, examples) and the real-model test (V = 6, layers, contact and attack shapes); the engine is generic in the layer count.
- **Soft pedal (open point):** the depth lowers the *modes'* level (T-010 D4). Below velocity 40 the attack keeps T-050's 0.36 dB per step, while the fitted soft layers fall more slowly (3 dB over 13–16 velocity steps below 30, before ~8). So under the soft pedal the attack now falls by 4.8–5.8 dB where the modes fall by 3; at C6, velocity 30, the total drop measured 3.8 dB. `the_soft_pedal_lowers_the_strike_by_its_depth` now measures the modes alone (`modal_engine`). Making the attack's soft rows follow each key's mode level would keep the attack-to-modes ratio; not done, since the maintainer approved T-051's renders with the attack as it is.
- **T-048's velocity curve** (`presets/maestro/maestro-velocity.inpiano`, `training/results/maestro/t048_velocity.toml`) was fitted against `2026-12-07-r2`'s four layers; the preset now names r3 (the only model the plugin has) with r2's parameters. `t048_velocity.jl` builds the six-layer model now; rerunning it is open.
- Gates: fmt, clippy, `cargo nextest run` 270 passed, Julia 2873 passed, bundle + clap-validator 38 passed / 0 failed; demos re-rendered.
