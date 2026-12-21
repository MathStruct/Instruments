---
title: "T-117 — Literature pianos (T-096 D3): synthetic physical knock and mechanical noises"
---
# T-117 — Literature pianos (T-096 D3): synthetic physical knock and mechanical noises

**Status:** done (2026-12-21; D1–D4 accepted) · **Area:** julia, data, piano, docs · **Depends on:** [[t-096-piano-from-published-physical-measurements|T-096]] (done), [[t-116-literature-pianos-acoustics-and-coupling-fixes|T-116]] (done), [[t-114-golden-parity-without-culling|T-114]] (done); interacts with [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-115-literature-pianos-listening-and-scores|T-115]]

**Read for that:** [[t-096-piano-from-published-physical-measurements|T-096]], [[piano-10-mechanical-noises|Piano 10]], [[piano-model-file|Piano model file]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-063-parametric-attack|T-063]], [[t-057-mechanical-noises|T-057]], [[t096-literature-pianos|Literature pianos — evaluation]], [[piano-notes|Piano notes]].

**What:** in [[t-096-piano-from-published-physical-measurements|T-096]] D3, the four MIT-licensed literature pianos (`german-classical-piano-1`, `japanese-jazz-piano-1`, `parlour-grand-piano-1`, `studio-upright-piano-1`) shipped without `[attack]` (hammer knock and key-bottom thump) or `[noises]` (key-release action return and pedal thumps), deferring synthetic knock and mechanical noises to a follow-up step. Without them, treble attacks lacked broadband mechanical impact, key releases had no action-return thud, and the plugin's *Key release noise* (id 18) and *Pedal noise* (id 19) controls had no effect on the MIT designs.

## Decisions (accepted by the maintainer, 2026-12-21)

| | Question | Decision |
| --- | --- | --- |
| **D1** | Scope on the four MIT designs | Include both `[attack]` (hammer knock + key-bottom thump) **and** `[noises]` (key-release action return + sustain pedal down/up thumps, with `noise.pedal_breath_excite_db` silent `−200 dB` on valid modes and `0.0` beyond `n_partials`), so *Key release noise* (id 18) and *Pedal noise* (id 19) work on all four MIT models with zero Rust DSP changes. |
| **D2** | Model representation and format | Existing **format v8** `[attack]` (`kind = "noise_bands"`, 28 third-octave bands 31.25 Hz–16 kHz, 5 ms step, 0–0.20 s) and `[noises]` (`kind = "noise_bands"`, matching 28 bands, 10 ms step, 0–0.25 s release / 0–0.35 s pedal), generated analytically in Julia and played by the existing `AttackBank`. |
| **D3** | Physical synthesis and ADR-0007 purity | Generate envelopes strictly from each `PianoDesign`'s parameters and published acoustics (Conklin 1996 I–II; Askenfelt & Jansson 1991; Chaigne & Askenfelt 1994 I–II; Giordano 1998; Ege, Boutillon & Rébillat 2013; Chabassier et al. 2013), reading **no** audio recordings and **no** Salamander tensors. Clearly separate physical laws from engineering estimates. |
| **D4** | Model version directory & `salamander-c5-literature` | Export the four MIT models into `2026-12-21-r2` (removing superseded `2026-12-21` for those four per [[piano-model-file\|Piano model file]]); leave `salamander-c5-literature/2026-12-21` untouched (it already carries Salamander's fitted attack/noises and matches its committed T-022/T-066 scores). |

## Implementation (2026-12-21)

- **`training/src/piano/LiteraturePiano.jl`:** added `model_version(d)`, `hammer_force_pulse`, `key_pan_power`, `normalized_envelope`, `impact_envelope`, `synthetic_attack_and_noises`, and `listening_noises`.
  - **Published physics & design derivations:** simulates each `(key, velocity)` Hunt–Crossley hammer force pulse $F_H(t)$ on resistive bridge `y0` (guarding `pulse[end] == 0.0` at the 15 ms cap), integrates the exact continuous DTFT over 9 geometric sub-bands per third-octave band (`2 ∫ |H_c(f) F_H(f)|^2 df`) through the design's scaled stereo `board_transfer` decaying at $\max(\pi f \eta_b, 24\text{ s}^{-1})$; key-bottom energy scales as $(m_H v_H)^2$ peaking at 7.5–7.9 ms via asymmetric impact envelope $(1 - e^{-t/\tau_r})^2 e^{-2\sigma t}$; key-release weight drops above `last_damped`; pedal-down and pedal-up total (L+R) spectra are coloured by each design's low-frequency board response $|H(f)|^2$ (clamped ±6 dB around the low-band mean) and case length `case_m`; `below_first_db_per_velocity` (`0.265–0.266` dB/step) is derived directly from MIDI 1 vs MIDI 16.
  - **Engineering estimates (not fitted to recordings; anchored to `MIT_OUTPUT_PEAK = 0.28`):** frame-coupling share $\epsilon_{\text{frame}} = 0.045$ above 120 Hz, direct hammer–capo acoustic click transfer $c_{\text{click}} = 4.2\times 10^{-4}\cdot 0.28$ with $(L_{C4}/L_k)^{0.35}$ register proximity, keybed/release/pedal centre frequencies and decay rates, relative energy scales, undamped release weight (`0.62`), escapement click share (`0.04`), and `release_vel_track = 0.75`.
  - All envelopes smoothly cosine-taper to exact `−200.0f0` dB at the final knot; `noise.pedal_breath_excite_db` is `−200.0f0` on valid modes and exact `0.0f0` on padding (`pedal_breath_rise_s = 0.0`).
- **`training/scripts/t096_literature_piano.jl`:** added `export mit` (leaving the D4-frozen hybrid untouched), wired `synthetic_attack_and_noises` for MIT designs with `"T-117"` in `fit.tasks`, and added `noises.mid` / `noises.wav` (dry pedal down/up + isolated A1/C4/C7 strikes and releases) to `listen`.
- **Models & tests:** exported `2026-12-21-r2` for all four MIT designs (2.4 MB each, removing superseded `2026-12-21`), updated Rust path references (`literature_models_spec.rs`, `readouts/tests.rs`, `editor/tests.rs`), and refreshed `data/t115/` listening packs. Re-exported MIT manifests after the generator commit so `fit.commit` points to the exact reproducing revision (tensors bit-identical).

## Reviews and triage (2026-12-21)

Two independent read-only cross-family reviews (numerical/DSP change authored by Gemini):

### Review 1 — Codex (`gpt-6.2-sol`, OpenAI family)
1. **#1 (Med) — Key-bottom level law ($m_H^{0.8} v_H^{2.4}$ vs $(m_H v_H)^2$) and envelope peak (31–36.5 ms vs 5–10 ms):** confirmed. Switched to exact `(m_ratio * v_h / v_ref)^2` and asymmetric `impact_envelope` peaking at 7.5–7.9 ms (pinned by test).
2. **#2 (Med) — Per-band `board_lr` normalization cancelled board frequency response from L+R pedal spectra:** confirmed. Added `shape_by_board` using `band_h2_mean` (±6 dB around weighted mean) so board response shapes total pedal spectra; pinned by a board-tilt regression test.
3. **#3 (Med) — Physical attack starts at first-knot gain (`L = 0`):** by design per [[piano-model-file|Piano model file]] (`physical` plays `[attack]` with `L = 0`; key-bottom now starts at 0, while 0.5–2 ms hammer impact begins at sample 0 at `≤ 1.18e-4` FS = −78.5 dBFS).
4. **#4 (Med) — `fit.commit` pointed to pre-T-117 HEAD & `export all` rewrites D4-frozen hybrid:** confirmed. Added `export mit` and followed T-096's two-commit provenance step (`b59b322` pattern).
5. **#5 (Low) — D2 step wording (10 ms vs 5 ms attack) and stale evaluation page:** confirmed and updated.
6. **#6 (Low) — Test coverage gaps (only German grand in Rust control test, weak `!=` no-copy check, missing MIDI-16 continuity test):** confirmed and fixed across all four MIT designs.

### Review 2 — Claude Opus 5.5 (Claude CLI, Anthropic family)
1. **#1 (Med) — `fit.commit` provenance:** confirmed (same as Codex #4; fixed via two-commit re-export).
2. **#2 (Med) — Key-bottom (30–36.5 ms) and release/pedal (51–72 ms) envelope peaks too late:** confirmed (same root cause as Codex #1; fixed with `impact_envelope` peaking at 7.5–7.9 ms keybed and 10–20 ms release/pedal, pinned by tests).
3. **#3 (Low) — Distinguish uncited engineering estimates from physical laws & align `(m_H v_H)^2`:** confirmed; fixed exponent and explicitly documented laws vs estimates in code and vault.
4. **#4 (Low) — Weak `!=` no-copy check & missing `source === nothing` check:** confirmed; added `LP.build_model(d).source === nothing` and `> 5 dB` RMS distance check on same-shape `release_power_db`.
5. **#5 (Low) — Rust control test covered only German grand, loose `1e-4` bound, didn't verify unchanged string sustain:** confirmed; expanded to all 4 MIT models with `1e-3..0.05` bounds and `< 1e-6` post-noise string-sustain invariance checks for both release and pedal controls.
6. **#6 (Low) — Vault pages pending update:** completed in final step.
7. **#7 (Minor) — `listen` docstring, `below_first` bound `0.55`, strict `diff(es) > 0`, `<= 3 dB` stereo bound, `pulse[end] == 0` 15 ms guard, `npts >= 2` guard:** all fixed.

## Gates

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: pass
- `cargo nextest run`: pass (all workspace binaries green)
- `cargo test -p instruments-piano`: 480 passed, 0 failed, 5 ignored (all 5 literature golden tests `2.33e-6`–`3.38e-6` across block sizes 1/64/513; all 4 MIT release/pedal noise control tests green & allocation-free)
- `julia --project=training -e 'using Pkg; Pkg.test()'`: 175,735 / 175,735 passed
