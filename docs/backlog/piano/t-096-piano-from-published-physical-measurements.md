---
title: "T-096 — First-principles physical piano built from published literature measurements (MIT-licensed model)"
---
# T-096 — First-principles physical piano built from published literature measurements (MIT-licensed model)

**Status:** open (D1–D5 proposed, waiting for the maintainer) · **Area:** julia, data, piano, docs · **Depends on:** [[t-058-physical-strings|T-058]] (done), [[t-060-phantom-partials|T-060]] (done), [[t-067-rust-physical-engine|T-067]] (done); interacts with [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-095-physical-units-in-editor-and-model|T-095]], [[t-086-keys-outside-the-instruments-range|T-086]]

**Read for that:** [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[piano-01-the-ideal-string|Piano 01]]–[[piano-11-radiation-and-room|Piano 11]], [[piano-model-file|Piano model file]], [[t-058-physical-strings|T-058]], [[t-060-phantom-partials|T-060]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[piano-notes|Piano notes]].

**Why:** every piano model so far is fitted to recordings (Salamander under CC BY 3.0, or MAPS/MAESTRO under CC BY-NC-SA 4.0 in T-085). The maintainer asks (2026-12-16) whether we can build a complete 88-key physical piano purely from published physical measurements in the acoustics literature (string scaling, steel/copper material properties, hammer mass & felt laws, bridge/soundboard mechanics, damper geometry), and whether that yields an **MIT-licensed** piano.

**Licensing analysis (per [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]):** yes — physical laws, material constants, and published acoustic measurements are uncopyrightable facts, and no audio recordings enter the model. Generating the full 88-key parameter tables in Julia from published equations and representative measurements (without copying any third-party simulator's codebase or proprietary lookup table verbatim) produces a model whose generator and exported `model.safetensors` can ship under **MIT**, with full academic citations in `manifest.toml` and `ATTRIBUTION.md`.

## What

1. **Literature parameter synthesis (Julia):** assemble a documented, fully cited first-principles concert-grand specification in Julia from peer-reviewed piano acoustics literature:
   - **Strings (all 88 keys):** speaking length $L_k$, core steel wire diameter $d_k$, copper over-winding geometry / linear mass density $\mu_k$ (bass), tension $T_k$, Young's modulus $E$ and density $\rho$ of music wire, number of strings $n_s \in \{1, 2, 3\}$, unison detuning distribution, strike ratio $x_0/L$, inharmonicity $B_k = \frac{\pi^3 E d_k^4}{64 T_k L_k^2}$ (Chaigne & Askenfelt 1994; Conklin 1996; Fletcher & Rossing; Chabassier et al. 2013/2014).
   - **String losses & dampers:** frequency-dependent intrinsic loss model (air viscosity + thermoelastic / internal friction $b_1, b_3$; Bensa et al. 2003; Chaigne & Askenfelt 1994) and physical damper felt damping curves (no dampers above ~F#6).
   - **Hammers:** per-key hammer mass $m_H$, felt stiffness $K_H$, nonlinearity exponent $p_H$, hysteresis $\alpha_H$, hammer width $w/L$, polarisation strike angle $\theta$, and una corda softening scale (Askenfelt & Jansson 1990–1993; Stulov 1995/2005; Chaigne & Askenfelt 1994; Chabassier et al. 2014).
   - **Bridge, soundboard & radiation:** bridge mechanical admittance $Y_0$ and modal bridge-soundboard coupling from orthotropic Sitka spruce plate + ribs + bridge parameters and published mobility measurements (Giordano 1997/1998; Conklin 1996; Ege et al. 2009; Chabassier et al. 2013), plus stereo acoustic radiation gains (or physically computed board IR) with zero recording data.
   - **Bass longitudinal phantom partials & mechanical noises:** derive longitudinal mode frequencies $f_{\text{long}} = \frac{m}{2L}\sqrt{E_{\text{eff}}/\rho_{\text{eff}}}$ and coupling from the string scaling ([[t-060-phantom-partials|T-060]]), and generate synthetic physical knock / key-release / pedal thump envelopes without fitting to recordings (D3).
2. **Export & MIT provenance:** export `models/piano/literature-grand-physical/<date>/` in our existing `model = "physical"` format with `license = "MIT"`, full `[[sources]]` paper citations, `LICENSE` (MIT), `ATTRIBUTION.md`, and golden vectors verified by the Rust engine. Optionally include string-geometry metadata (`L, T, d, mu`) for [[t-095-physical-units-in-editor-and-model|T-095]] and natural 128-key extrapolation for [[t-086-keys-outside-the-instruments-range|T-086]].
3. **Honest evaluation:** score against real recordings using [[t-022-evaluation-protocol|T-022]] and [[t-066-performance-error-measure|T-066]] (read-only validation per ADR-0007 §5; zero recording data enters the model) and render listening clips comparing the literature-only MIT piano against `salamander-c5-physical`.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Licence & ADR-0007 update | (a) **Add a row to [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]] for zero-recording literature-physics models (`license = "MIT"`, paper citations in `[[sources]]` and `ATTRIBUTION.md`), ensuring no verbatim copying of third-party datasets/code**; (b) Keep CC BY 4.0 on all models | **(a)**: directly answers the MIT-licensed piano goal while preserving ADR-0007's provenance discipline |
| **D2** | Reference instrument geometry | (a) **Smooth parametric concert-grand scaling curves (~2.74 m grand) anchored to cited literature measurements across the 88 keys**; (b) Attempt to replicate one specific copyrighted CAD blueprint | **(a)**: legally clean, physically smooth across all 88 (or 128) keys, and easy to inspect/vary |
| **D3** | Soundboard & mechanical noises | (a) **Modal orthotropic ribbed-plate soundboard (computed in Julia from published spruce/rib constants) + simple physically synthesised hammer-knock/release/pedal envelopes (or noises optional/off in v1)**; (b) Borrow Salamander's fitted soundboard or T-057 noises | **(a)**: borrowing Salamander tables would re-introduce CC BY 3.0 and defeat the MIT goal |
| **D4** | Role relative to Salamander models | (a) **Ship as an additional / selectable model alongside `salamander-c5` (and potentially as an MIT-clean teacher for [[t-097-spectral-modelling-piano|T-097]] / default candidate only if listening approves)**; (b) Replace the shipped default immediately | **(a)**: first-principles soundboards need listening evaluation before replacing a recording-fitted default |
| **D5** | Geometry metadata in model file | (a) **Store optional `curve.*` curves for `length_m`, `tension_n`, `diameter_mm`, `linear_density_kg_m` (allowed by v8–v11 validation with zero format bump!)**; (b) Omit geometry from the exported file | **(a)**: format v8+ already permits arbitrary `curve.<name>.*` pairs, giving T-095 exact physical geometry for free |

## Done when

- Documented Julia generator (`training/scripts/t096_literature_piano.jl` + module + tests) with explicit literature citations for every constant and scaling law, zero recording inputs.
- Exported `models/piano/literature-grand-physical/<date>/` passes format validation, passivity checks, and Rust golden-vector parity, with `license = "MIT"` and full bibliography.
- Evaluation note in `docs/evaluation/t096-literature-grand.md` with T-022/T-066 scores vs `salamander-c5-physical` and listening clips for the maintainer.
