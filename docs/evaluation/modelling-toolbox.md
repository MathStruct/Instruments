---
title: "Modelling toolbox — unified scorecard across model kinds"
---
# Modelling toolbox — unified scorecard across model kinds

Living comparison table across every piano model kind and variant installed in `models/piano/` ([[t-107-model-selector-and-comparison-toolbox|T-107]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]).

## Shipped player default vs opt-in toolbox models (T-107 D3, D5)

- **Shipped player default:** the CLAP/VST3 plugin binary embeds only the lean curated default model (`salamander-c5`, `measured-modal`, CC BY 4.0) so the binary stays small and respects [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]. Shipped player defaults still follow [[t-070-model-variants-and-selector|T-070]] D6's bar.
- **Opt-in toolbox models:** additional model kinds and variants (`physical`, `physical (uncoupled)`, `physical (conv)`, `physical (pulse)`, `measured-modal (student)`, and future MIT / DWG / SMS / DDSP / SSM / neural models) install as drop-in directories under the platform user models folder (`Instruments/models/piano/`, or `INSTRUMENTS_MODELS_DIR` / `--models-dir`) with zero recompile and zero binary bloat. They are kept selectable behind `Engine` / `ModelCatalog` so long as golden tests and allocation-free audio-thread gates stay green.

## Live performance, footprint & capabilities (desktop)

<!-- toolbox-bench:start -->
Measured with `cargo xtask toolbox-bench --threads 1 --seconds 3` (40-key dense pedalled passage, 48 kHz, 64-sample blocks, `1.333 ms` block budget, live `Ultra` tier, warm runs).

| Model | Kind | Licence | Tensor (MiB) | Load (ms) | Live / Ref latency | Peak partials | CPU avg (µs / RTF) | Worst block (ms) | Capabilities |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `salamander-c5 2026-12-17` (shipped) | `measured-modal` | CC-BY-4.0 | 4.13 | 82.8 | 0 / 0 smp | 4286 | 54.1 µs (0.041) | 0.28 | symp, noises |
| `salamander-c5-physical 2026-12-10` | `physical` | CC-BY-4.0 | 2.78 | 83.3 | 0 / 40 smp | 15930 | 379.3 µs (0.284) | 1.50 | per-string, una corda, symp, noises |
| `salamander-c5-physical-pulse 2026-12-14` | `physical (pulse)` | CC-BY-4.0 | 5.51 | 88.0 | 0 / 40 smp | 15930 | 366.3 µs (0.275) | 0.48 | per-string, una corda, symp, noises |
| `salamander-c5-physical-conv 2026-12-13` | `physical (conv)` | CC-BY-4.0 | 4.70 | 86.5 | 0 / 40 smp | 15930 | 381.5 µs (0.286) | 1.52 | per-string, una corda, symp, noises |
| `salamander-c5-physical-uncoupled 2026-12-13` | `physical (uncoupled)` | CC-BY-4.0 | 2.37 | 79.4 | 0 / 40 smp | 4170 | 120.1 µs (0.090) | 0.53 | symp, noises |
| `salamander-c5-student 2026-12-14` | `measured-modal (student)` | CC-BY-4.0 | 4.92 | 84.4 | 0 / 0 smp | 4304 | 56.4 µs (0.042) | 0.28 | symp, noises |
<!-- toolbox-bench:end -->

## Audio quality & Raspberry Pi 3 references (frozen T-022 / T-066 / Pi 3 runs)

Compiled from the frozen [[t-022-evaluation-protocol|T-022]] (116 held-out Salamander notes + 10 frozen MAESTRO performances) and [[t-066-performance-error-measure|T-066]] scorecards in [[t070-variants|T-070 variants]] and [[t094-student|T-094 student]]. Lower is better for MRSTFT and MAE; signed context costs are relative to the piece average.

| Model | Kind | Salamander raw / aligned (dB) | MAESTRO raw / aligned (dB) | MAESTRO band MAE (dB) | T-066 `onset` / `soft_pedal` (dB) | Notes / Source scorecard |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `salamander-c5` (shipped)* | `measured-modal` | 4.61 / 4.72* | 7.04 / 5.93 | 3.96 | +2.62 / −1.36 | [[t094-student\|T-094 student]] (`2026-12-09` baseline; includes 5 held-out keys in-sample) |
| `salamander-c5-student` (`2026-12-14`) | `measured-modal (student)` | 4.92 / 5.02 | 7.24 / 6.02 | 3.91 | +2.12 / −1.46 | [[t094-student\|T-094 student]] (leak-free 12-layer student from physical Reference) |
| `salamander-c5-physical` (`2026-12-10`) | `physical` | 6.00 / 6.20 | 7.41 / 6.60 | 5.13 | +4.05 / −0.61 | [[t070-variants\|T-070 variants]] (`fitted`, 3 coupled strings + 11 board modes, real una corda) |
| `salamander-c5-physical-conv` (`2026-12-13`) | `physical (conv)` | 6.51 / 6.68 | 7.12 / 6.84 | 4.79 | +2.62 / −0.16 | [[t070-variants\|T-070 variants]] (`board-conv`, convolution soundboard) |
| `salamander-c5-physical-uncoupled` (`2026-12-13`) | `physical (uncoupled)` | 5.72 / 5.95 | 7.66 / 6.59 | 4.66 | +2.02 / +0.96 | [[t070-variants\|T-070 variants]] (`uncoupled`, 1 string, ~3× faster than coupled) |
| `salamander-c5-physical-pulse` (`2026-12-14`) | `physical (pulse)` | 6.00 / 6.20 | 7.48 / 6.58 | 5.16 | +3.97 / +0.34 | [[t070-variants\|T-070 variants]] (`pulse`, precomputed hammer force, 2.6× lower peak block) |

## Reproducing & adding a new model kind

```sh
# 1. Refresh the live desktop performance, footprint & capability table above:
nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md

# 2. Run frozen T-022 objective evaluation on a model directory:
nix develop -c julia --project=training training/scripts/t022_eval.jl objective --model models/piano/<model>/<ver> --name <label>

# 3. Generate a blinded A/B listening pack across two or more models:
nix develop -c julia --project=training training/scripts/t022_eval.jl listening --models A=models/piano/<a> B=models/piano/<b> --out data/t022/<pack>

# 4. Run T-066 MAESTRO performance-context analysis:
nix develop -c julia --project=training training/scripts/t066_context.jl render --model models/piano/<model>/<ver>
nix develop -c julia --project=training -t 8 training/scripts/t066_context.jl measure

# 5. Interactive A/B auditioning in standalone + web remote (scanning all local models):
nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano
```
