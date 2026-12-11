---
title: "ADR-0009 — One plugin and one standalone app for all instruments, built from shared crates and Julia modules"
---
# ADR-0009 — One plugin and one standalone app for all instruments, built from shared crates and Julia modules

**Status:** accepted (the maintainer's decision, 2026-12-11; how to get there is [[t-071-one-plugin-for-all-instruments|T-071]])

**Context:** the project plans five instruments (piano, electric piano, Hammond organ, pipe organ; then the synthesizer variant of each, [[roadmap|Roadmap]]). So far the layout assumed one product per instrument: `crates/piano` is the CLAP plugin *Instruments Piano* with its model compiled in, `cargo xtask bundle <instrument>` builds one bundle per instrument, the flake was to get a package per plugin ([[releases|Releases]]), and the standalone app ([[adr-0008-standalone-instrument-with-web-remote|ADR-0008]]) was drawn around the piano. Much of what the instruments need is the same: parameters and state (`crates/params`), microtuning (`crates/tuning`), the model-file reader, the editor shell, threading, the modal resonator bank, and room effects such as a reverb (the piano's room, Piano 11; the pipe organ's room, Pipe organ 14) or a convolution (T-017). No release has been published yet (T-023 is open), so there are no user projects or presets to keep compatible.

**Decision:**

1. **One CLAP plugin and one standalone app for all instruments** (later VST3/AU through clap-wrapper the same way). The player chooses the instrument inside it; the choice is part of the state and of every preset.
2. **Bundle size does not count against this.** Whether the bundle is 15 MB or 500 MB does not change RAM or CPU while playing, as long as only the chosen instrument's engine and model are built in memory: the others' data stays unparsed (on disk, or in the binary's read-only data, which the OS pages in only when it is read).
3. **Settings and presets stay per instrument.** Each instrument has its own parameters, groups, quality levels and factory presets; the instruments do not have to share a parameter set or a preset layout.
4. **Rust: shared code lives in shared crates, and a crate is its own crate when it is useful on its own.** Framework-free building blocks (for example a reverb crate used by the piano and the organ, the convolution of T-017, the resonator bank, tuning, params, the model-file reader, GUI widgets) do not depend on any instrument; each instrument's engine is its own crate on top of them; the plugin and the standalone app are thin front ends that depend on all instruments. A crate is split out where something can use it without the rest, not for its own sake. [[adr-0002-dsp-core-independent-of-the-plugin-framework|ADR-0002]] still holds: no DSP crate knows CLAP.
5. **Julia: the same rule.** Analysis, fitting, evaluation and file I/O that do not depend on an instrument (today e.g. `Wav`, `Datasets`, `NoteAnalysis`, `NoteFit`, `EvalProtocol`, `PerformanceError`) are shared; instrument models (`ReferencePiano`, `PhysicalPiano`, …) are separate. Shared parts become a package of their own when a second instrument needs them ([[t-071-one-plugin-for-all-instruments|T-071]] D5). Rust and Julia still share only model files and golden vectors ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]).

**Rejected alternative:** one plugin and one app per instrument, as planned so far: N bundles, plugin ids, packages and release artefacts; the editor shell, standalone app and web remote built N times or kept in step by hand; and nothing pushing shared DSP (a reverb, a convolution) into crates every instrument can use. Its only advantage, smaller downloads, does not matter here (2).

**Consequences:**

- `crates/piano` splits into an instrument-free plugin crate and a piano engine/editor crate; `cargo xtask bundle` builds the one plugin; the bundle is named after the project, not the piano; the flake gets one package. [[t-071-one-plugin-for-all-instruments|T-071]] does this, before T-023 (releases) and T-026 (standalone) so neither is built twice.
- A changing parameter list is a CLAP issue: the host may only rescan the whole list (`CLAP_PARAM_RESCAN_ALL`) while the plugin is deactivated (clack-extensions 0.2, `ParamRescanFlags::ALL`). Switching instruments therefore either restarts the plugin instance or uses one fixed id space with each instrument's ids and the others hidden (T-071 D2).
- The plugin offers presets of all instruments (CLAP preset discovery filed per instrument); the editor and the web remote need an instrument switcher.
- Until a second instrument exists, the plugin has one instrument in it, the piano; nothing has to be built for the others yet.
