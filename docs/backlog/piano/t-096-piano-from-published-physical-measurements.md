---
title: "T-096 — First-principles physical piano built from published literature measurements (MIT-licensed model)"
---
# T-096 — First-principles physical piano built from published literature measurements (MIT-licensed model)

**Status:** done (2026-12-19; listening acceptance and the hybrid's T-022/T-066 scores → [[t-115-literature-pianos-listening-and-scores|T-115]], culling → [[t-114-golden-parity-without-culling|T-114]] done 2026-12-21, D3 synthetic knock & mechanical noises → [[t-117-literature-pianos-synthetic-knock-and-noises|T-117]] done 2026-12-21) · **Area:** julia, data, piano, docs · **Depends on:** [[t-058-physical-strings|T-058]] (done), [[t-060-phantom-partials|T-060]] (done), [[t-067-rust-physical-engine|T-067]] (done); interacts with [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-095-physical-units-in-editor-and-model|T-095]], [[t-086-keys-outside-the-instruments-range|T-086]]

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

## Decisions (accepted by the maintainer, 2026-12-19)

| | Question | Decision |
| --- | --- | --- |
| **D1** | Licence and ADR-0007 | Models built from published physics with no recording in them are **MIT**: a row in [[adr-0007-licences-of-data-and-fitted-parameters\|ADR-0007]], the papers in `[[sources]]` and `ATTRIBUTION.md`, no third-party code or table copied verbatim. |
| **D2** | Geometry | Smooth parametric scale curves over the 88 keys, anchored to cited measurements; never one maker's blueprint. |
| **D3** | Soundboard and noises | Modal orthotropic ribbed plate computed in Julia from published spruce and rib constants. The MIT models ship **without** `attack` and `noises` in v1 (both are optional in the format); synthetic knock is a later step. |
| **D4** | Role | Extra selectable models next to `salamander-c5`; the default changes only after listening. |
| **D5** | Geometry in the file | Optional curves `curve.length_m`, `curve.tension_n`, `curve.core_diameter_mm`, `curve.linear_density_kg_m` (no format bump). |
| **D6** | Several pianos, generic names | One generator, several **designs**, each a named piano with a generic name that points at a style, never at a maker: e.g. *German Classical Piano I*, *Japanese Jazz Piano I*. Directory and manifest `name` in kebab case (`german-classical-piano-1`). |
| **D7** | A Salamander hybrid | Also one model with literature strings and hammers but Salamander's fitted soundboard, radiation, knock and noises (`salamander-c5-literature`), licensed as ADR-0007 says for Salamander-derived models (CC BY 4.0, attributing Salamander under CC BY 3.0). |
| **D8** | Evaluation | The MIT pianos are **not** fitted or scored against Salamander: pianos of different makers sound different. They are checked against physical ranges from the literature (tension, stress, $B$, decay times, contact times, stretch) and by listening. T-022/T-066 scores against Salamander are reported only for the hybrid (D7), as information. |

## Design

**One design = a small set of numbers** (`PianoDesign` in Julia): case size, scale curve, tension target, plain/wound break and string-count breaks, wire and winding materials, hammer mass and felt law, strike ratio, damper range, soundboard plate (size, thickness, spruce constants, rib stiffening, loss factor), unison detuning, microphone positions. Every constant carries its citation in the code. Everything the model file needs is **derived** from these:

| Model file | Derived from |
| --- | --- |
| $f_0$, `curve.cents_et` | equal temperament at A4 = 440 Hz, stretched by octave matching on the computed $B$ (Railsback curve emerges, it is not copied) |
| length $L$, tension $T$, core diameter $d$, $\mu$ | scale curve $L_k$; target $T_k$; $\mu = T/(2Lf_0)^2$; plain wire $d = \sqrt{4\mu/\pi\rho}$ while within the plain gauge range, else wound (core $d_c$ from its own curve, copper winding supplying the rest of $\mu$) |
| `curve.log10_B` and partial frequencies | $B = \pi^3 E d_c^4 / (64\,T L^2)$, $f_n = n f_0\sqrt{1+Bn^2}$, unison and polarisation detuning |
| `key.modal_mass_kg` | $\mu L/2$ (the engine's modes are mass-normalised: hammer gain $\sin(n\pi x_0/L)/\sqrt{m}$) |
| `partial.sigma_int` | Valette's loss model: air viscosity (Stokes drag on the wire's outer diameter), viscoelastic loss of the bending part, extra winding friction for wound strings |
| `partial.bridge_gamma` | the termination loss of a string on a bridge of conductance $G$: $\sigma = 2f_0 Z_0 G = (T/L)\,G$ (Weinreich 1977; Gough 1981); $\gamma$ chosen so that on a resistive bridge $y_0$ the engine gives exactly that rate |
| `partial.sigma_damped`, `key.has_damper` | a damper-felt rate on top of $\sigma_\text{int}$; no dampers above the design's last damped key |
| `bridge.y0`, `soundboard.*` | modes of a homogenised near-isotropic ribbed plate with partial rim restraint, shifted away from string fundamentals for the coupled modes, loss factor $\eta$ ($\sigma = \pi f \eta$); bridge drive $\mu_m = \phi_m(x_b,y_b)/\sqrt{M_m}$ for modes below 200 Hz; $y_0$ = the characteristic (infinite-plate) mobility $1/(8\sqrt{D\rho h})$ with the bridge's mass; `out_gain` from the Rayleigh integral of the baffled plate's mode shapes at two microphone points, at each mode's frequency |
| `key.hammer_*`, `key.felt_*`, `key.strike_pos`, velocity law | hammer mass curve, felt $K$ and $p$ per key from published hammer measurements, hysteresis $\alpha$, strike ratio curve, hammer speed range pp–ff |
| `phantom.*` | longitudinal modes $f_m = \frac{m}{2L}\sqrt{EA_c/\mu}$ below 5 kHz, at most 4, driven by tension modulation as in [[t-060-phantom-partials\|T-060]] |

**Designs in v1** (names are generic; the character comes from the numbers):

| name | piano | character |
| --- | --- | --- |
| `german-classical-piano-1` — German Classical Piano I | concert grand, ~2.74 m | softer felt, long scale, warm and round |
| `japanese-jazz-piano-1` — Japanese Jazz Piano I | concert grand, ~2.75 m | harder felt, slightly shorter strike ratio, lower board loss: bright, clear, long treble |
| `parlour-grand-piano-1` — Parlour Grand Piano I | ~1.85 m grand | short bass strings, higher $B$, shorter sustain |
| `studio-upright-piano-1` — Studio Upright Piano I | ~1.3 m upright | short scale, small board, high bass inharmonicity, dampers higher up |
| `salamander-c5-literature` (D7) | ~2.0 m grand | literature strings and hammers on Salamander's fitted board, radiation and noises; CC BY 4.0 |

**Generator:** `training/src/piano/LiteraturePiano.jl` (designs, derivations, model build) and `training/scripts/t096_literature_piano.jl export <name>|all`, which writes `models/piano/<name>/<date>/` with `LICENSE`, `ATTRIBUTION.md` (the bibliography), golden vectors (same 27 events as T-058) and validation. Tests in `training/test/` from the requirements: every derived quantity in its literature range, monotone where physics says so, passivity, the bridge-loss identity in a short simulation, the licence fields (MIT models carry no Salamander source).

## Done when

- The generator and its tests as above; every constant cited; no recording read for the MIT designs.
- The five models exported, validated, with golden vectors that the Rust engine reproduces (a parity test per model).
- `docs/evaluation/t096-literature-pianos.md`: the plausibility table per design. Listening clips, acceptance and the hybrid's T-022/T-066 scores moved to [[t-115-literature-pianos-listening-and-scores|T-115]] (2026-12-19).

## Implementation (2026-12-19)

The Julia generator exports the five format-v8 models and prints the octave checks documented in [[t096-literature-pianos|Literature pianos — scale, decay and contact checks]]. The hybrid uses the committed soundboard, bridge, attack and mechanical-noise data. Its pedal-breath tensor follows the new string-mode layout by copying shared slots, filling newly modelled modes with the source silence floor and zeroing padding. Display names are in the models' attribution files.

Round two revised the five scales, derived stretch from register-specific partial matches, and introduced C4 velocity-80 peak normalisation. Golden parity: the hybrid passes at `1e-4`; the four MIT models carry `5e-3` in their manifests, because Rust's Ultra culling drops a released note's quiet partials and with them their share of the bridge load (`engine.rs`, `set_active_len`), which Julia keeps (up to ~3e-3 of peak on these many-mode plates; at Reference quality the difference is 5e-6). Whether culling should keep that load is open for the maintainer. Listening acceptance (local clip paths in the scratch report) and the hybrid's T-022/T-066 scores are open; the round-three independent review led to the ribbed plate and modal sustain corrections, octave power preservation, independent MIT level choice and exact generator-to-file checks.

Round four restores the bridge-mass-corrected plate mobility and applies a literature-based 2% loss factor to coupled poles. The reduced plate samples modal shapes at the design’s equivalent bridge-line input. The Julia check requires a full-admittance fundamental T60 of at least 2 s through C5 on each MIT board. See [[t096-literature-pianos|the evaluation]] for the estimated decay times and shortfalls.

Round five limits bridge feedback on the generated plates to modes below 200 Hz. Higher modes radiate feed-forward, with their average bridge conductance represented by the characteristic mobility. Julia also checks the German Classical C4 prompt fundamental against the 2.5–8 s range. See [[t096-literature-pianos|the evaluation]] for the round-five shortfalls.

## Review and triage (2026-12-19, Claude Opus headless)

| # | Finding | Right? | Done |
| --- | --- | --- | --- |
| 1 | Plate too soft (0.11 modes/Hz), a mode on A0's fundamental (0.12 s drain) | yes (red test) | homogenised ribbed plate; root cause also double counting: y0 already averages all modes, so only modes < 200 Hz are bridge-coupled; modes moved off fundamentals; test ≥ 0.5 s per key + C4 prompt range (dead spots near low modes allowed, listed in the evaluation) |
| 2 | Thinned high modes without gain compensation (−5 dB) | yes (red test) | per-octave power compensation, test within 1 dB |
| 3 | Parity budget docs false; block 64 untested | yes | docs fixed; blocks 1/64/513 from the manifest |
| 4 | Salamander's level (0.283) in MIT models | yes | plain constant `MIT_OUTPUT_PEAK = 0.28` |
| 5 | `fit.commit` without the generator | yes | re-exported after committing the generator |
| 6 | No test tying files to generator | yes | exact rebuild comparison; MIT boards ≠ Salamander's |
| 7 | `curve.cents_et` meant f1, T-058 means f0 | yes | f0, as T-058 |
| 8 | Strike ratio below cited ranges | yes | ≈ 1/8 middle, 1/12–1/16 top |
| 9 | LICENSE holder rewritten | yes | root LICENSE verbatim, byte test |
| 10 | Unconfirmed URLs in the bibliography | yes | removed |

Culling (decided 2026-12-19; completed in [[t-114-golden-parity-without-culling|T-114]], 2026-12-21): the engine keeps dropping a culled partial with its bridge load; golden parity runs with `disable_culling = true` at 1× rate (all five models back at `1e-4`, measured `2.3e-6`–`3.4e-6`), and Ultra culling's cost is bounded by its own per-model test (`4.1e-5`–`1.01e-4` on the `2026-12-21` MIT designs).
