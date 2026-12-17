---
title: "T-107 — Plan: model-kind selector and modelling comparison toolbox across plugin, standalone, and CLI"
---
# T-107 — Plan: model-kind selector and modelling comparison toolbox across plugin, standalone, and CLI

**Status:** done (2026-12-17; D1–D5 accepted; interactive DAW/standalone/web-remote check pending) · **Area:** rust, gui, plugin, standalone, docs · **Depends on:** [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted), [[t-070-model-variants-and-selector|T-070]] (done), [[t-030-settings-export-import|T-030]] (done), [[t-027-egui-web-remote|T-027]] (done)

**Read for that:** [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], [[t-070-model-variants-and-selector|T-070]], [[t-030-settings-export-import|T-030]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[spec-003-piano-editor|Spec 003]].

**Why:** the maintainer's vision (2026-12-16) is for **Instruments** to serve as **both a high-quality playable instrument and a modelling toolbox for trying things out** — spanning everything from gold-standard offline physical teachers ([[t-099-fdtd-fem-offline-teacher-piano|T-099]], [[t-093-physical-reference-tier-and-live-budget|T-093]]) through live physical (`physical`, `physical-uncoupled`, [[t-096-piano-from-published-physical-measurements|T-096]] MIT, [[t-098-digital-waveguide-piano|T-098]] DWG, [[t-100-functional-transformation-method-piano|T-100]] FTM, [[t-101-wdf-and-port-hamiltonian-piano|T-101]] WDF/PHS), signal/spectral (`measured-modal`, [[t-097-spectral-modelling-piano|T-097]] SMS, [[t-102-wavetable-and-source-filter-piano|T-102]] wavetable/source–filter), differentiable hybrids ([[t-103-ddsp-learnable-oscillator-piano|T-103]] DDSP), and state-space/neural models ([[t-104-ssm-piano|T-104]] SSM, [[t-105-neural-audio-piano|T-105]] TCN/GRU, [[t-106-neural-latent-codec-piano|T-106]] RAVE). Today, switching models requires CLI flags (`instruments-demos --model`, `instruments-standalone --model`) and the shipped CLAP plugin only embeds one model. Making the toolbox usable interactively needs a clean model-kind selector, runtime model-directory loading, and a unified comparative scorecard.

## What

1. **Interactive model selector in plugin, standalone, and web remote (D1, D2):**
   - Scan installed model directories (embedded default + platform user models directory, e.g. `Instruments/models/<instrument>/`) off the audio thread, reading each model's `manifest.toml` (name, kind, version, licence, sources, capabilities).
   - Let the user switch loaded model / engine variant cleanly from the editor's **Models** (or **Details / Presets**) view — fading out and swapping the engine core off the audio thread (reusing T-016's lock-free swap) while keeping tuning, presets, MIDI mappings, and room settings intact ([[adr-0010-interchangeable-model-kinds|ADR-0010]]).
   - Persist the chosen model identity in plugin state and `.inpiano` presets, falling back cleanly with a visible notice if a referenced external model is not installed.
2. **Capabilities & honest UI feedback (D3):**
   - Each model kind declares its supported capabilities (e.g. per-string edits, extended key range, real una corda, sympathetic resonance, algorithmic latency) so the editor automatically greys out unsupported controls with a clear hover reason (ADR-0010 §3) and shows live telemetry (model kind, latency in ms, voice/partial count, CPU load %).
3. **Toolbox comparison workflow & living scorecard (D4):**
   - Maintain a single living comparison table in `docs/evaluation/modelling-toolbox.md` generated from the same T-022 / T-066 / desktop + Pi 3 CPU / latency / RAM / licence scripts across every implemented model kind, plus quick A/B switching in the editor/standalone so users can audition two models back-to-back on the same MIDI input or built-in test phrases.
4. **Shipped default vs opt-in toolbox models (D5):**
   - Keep the shipped binary lean and clean (1–2 curated default models under MIT / CC BY), while experimental, ultra-fast, NC-licensed (T-085), or research toolbox models install cleanly as drop-in model directories (zero recompile, zero binary bloat) — updating T-070 D6's rule so toolbox kinds can stay as opt-in/selectable models without cluttering the default player experience.

## Decisions (accepted 2026-12-17)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Where external models are loaded from | (a) **Embedded default(s) + platform user model directory (`Instruments/models/<instrument>/`) + optional explicit path, scanned lazily off the audio thread**; (b) Compile every model into the plugin binary | **(a)**: keeps the CLAP binary small, honours ADR-0007's CC BY-NC-SA separation, and lets users drop in new models anytime |
| **D2** | Model switching & audio safety | (a) **Load & validate on a background worker, prepare at the current sample rate, then swap atomically with a short fade-out (reusing T-016/T-029's swap machinery); update host latency if changed**; (b) Require plugin reload | **(a)**: essential for interactive A/B comparison |
| **D3** | Keeping experimental toolbox kinds vs T-070 D6 | (a) **Distinguish *shipped player defaults* (strict T-070 D6 bar) from *toolbox model kinds* (kept behind `Engine` / optional Cargo feature or standard dispatch so long as golden tests & allocation-free gates stay green)**; (b) Delete any kind that doesn't beat the default | **(a)**: lets the project be both a polished instrument and a working modelling laboratory |
| **D4** | Instrument generality | (a) **Build the model-directory discovery, capability badges, and A/B switcher generically in `crates/instrument` / `crates/plugin` / `crates/gui` so piano, electric piano, Hammond, pipe organ, and synth all share it**; (b) Piano-only | **(a)**: per ADR-0009 and ADR-0010 |
| **D5** | Live telemetry in the toolbox UI | (a) **Show loaded model kind, licence, algorithmic latency, active voices, and block CPU % in Details (and optionally a compact A/B toggle when ≥ 2 models are installed)** | **(a)** |

## Done when

- Model discovery, validated off-thread loading, and fade-out atomic model switching working in `crates/plugin`, `instruments-standalone`, and the web remote, with state/preset persistence and missing-model fallback.
- Capability-driven control dimming + live telemetry (kind, licence, latency, CPU %) tested across at least two distinct model kinds (`measured-modal`, `physical`, and one additional kind).
- Unified comparative benchmark script and [[modelling-toolbox|modelling-toolbox.md]] scorecard live, with all Rust, `clap-validator`, `vst3-validator`, and GUI smoke gates green.

## Outcome (2026-12-17)

- **Generic discovery & swap (`crates/instrument/src/models.rs`, `crates/instrument/src/swap.rs`):** instrument-free `ModelCatalog`, `ModelCapabilities`, `ModelEntry`, `EngineTelemetry`, `ModelManager<I>`, and wait-free `rtrb` `AudioEngineSlot<I>` (15 ms fade-out / 5 ms fade-in splitting large blocks, pedal/gain/held & pedalled-staccato strike replay, instant silent/offline swap, `Condvar` idle sleep, stale sample-rate rebuild, bounded scan caps ≤ 512 dirs / ≤ 128 models / ≤ 256 KiB manifest, tensor read cap ≤ 256 MiB in `crates/model-format`).
- **Piano integration (`crates/piano/`):** `RwLock<LoadedPianoModel>` decoupled from `SharedParams` (never locked on audio thread), manifest-only inspection covering all 6 model variants (`measured-modal`, `measured-modal (student)`, `physical`, `physical (uncoupled)`, `physical (conv)`, `physical (pulse)`), and `param_disabled_reason` across every parameter and model capability.
- **Plugin, GUI, standalone & web remote (`crates/gui/src/models.rs`, `crates/plugin/`, `crates/standalone/`, `crates/remote-protocol/`, `crates/remote-ui/`):** shared Models overlay, compact header `A | B` toggle (when ≥ 2 models installed), Details live telemetry (kind, licence, latency ms/samples, active voices/partials, EMA CPU %, rate), capability-driven disabled hover reasons in `en` / `de` / `zh-Hans`, CLAP `PluginLatency` (`changed()` at activate, `request_restart()` live), project state preservation during missing-model fallback vs preset import drop, standalone `--models-dir` + RT thread-priority preservation across switches, opaque WebSocket model keys & path redaction for unpaired clients.
- **Comparative benchmark & living scorecard:** `cargo xtask toolbox-bench` (`crates/piano/examples/toolbox_bench.rs`) and [[modelling-toolbox|docs/evaluation/modelling-toolbox.md]].
- **Independent review (Claude Opus, read-only):** 0 Critical, 5 Major, 11 Minor findings — all 16 confirmed & fixed with regression tests (audio-thread zero-alloc/lock/drop, CLAP latency, and web pairing auth verified clean).
