---
title: "T-116 — Literature pianos: fix coupled pitch pulling, soundboard radiation tilt, aftersound and hammer stiffness"
---
# T-116 — Literature pianos: fix coupled pitch pulling, soundboard radiation tilt, aftersound and hammer stiffness

**Status:** done (2026-12-21) · **Area:** julia, data, piano, docs · **Depends on:** [[t-096-piano-from-published-physical-measurements|T-096]] (done); unblocks [[t-115-literature-pianos-listening-and-scores|T-115]]

**Read for that:** [[t-096-piano-from-published-physical-measurements|T-096]], [[t-115-literature-pianos-listening-and-scores|T-115]], [[t096-literature-pianos|Literature pianos — evaluation]], [[piano-notes|Piano notes]].

**What:** listening and objective inspection of the v1 `2026-12-19` T-096 models in [[t-115-literature-pianos-listening-and-scores|T-115]] uncovered five physical defects causing specific keys to sound out of tune or wolf-split and giving the four MIT pianos a thin, nasal, metallic timbre:

1. **Coupled board pitch pulling & wolf tones:** on the four MIT plates, the lowest mode `(1,1)` sits at 38–56 Hz (less than half of a real crowned, clamped soundboard's ~80–120 Hz) and `clear_fundamentals` only guards $\operatorname{Re} Y$ (decay), placing coupled poles right between semitones where $\operatorname{Im} Y$ pulls adjacent keys in opposite directions by ±37 to ±66 cents with 40–57% wolf sidebands. On `salamander-c5-literature`, SI `bridge_gamma` (`32–46`) paired with Salamander's fitted `bridge_mu` (`1.7–2.35`) over-couples by 25–200×, creating 22 wolf-split keys, 9–19 ms dead spots, and 1–6 semitone pitch errors.
   - **Fix:** model a clamped, crowned shallow-shell ribbed plate (`edge_restraint = 0.45`, crown cutoff $f_{\text{crown}} \approx 62\text{–}82\text{ Hz}$, giving $f_{1,1} \approx 84\text{–}119\text{ Hz}$ while keeping 1–5 kHz modal density in 0.035–0.06 modes/Hz), sub-critical bridge coupling (zero wolf splitting), and iterative coupled-eigenvalue tuning so every key's sounding fundamental matches the Railsback stretch curve to `< 1` cent. For `salamander-c5-literature`, rescale coupled `bridge_mu` into the sub-critical physical regime while inversely scaling coupled `out_gain` so Salamander's fitted `board_transfer` $H(f)$ is preserved identically.
2. **Upside-down soundboard radiation spectrum & stereo/key-to-key unevenness:** omitting series bridge inertia from the feed-forward Rayleigh gains left 60–250 Hz ~20 dB too weak and 1–8 kHz +10–14 dB too bright, with a −30 dB cliff above 10 kHz; evaluating a symmetric rectangle at a single bridge point `(0.37a, 0.29b)` with two widely spaced near-field mics caused 16–26 dB adjacent-key jumps and −20 to +30 dB L–R pan swings.
   - **Fix:** apply the series bridge-inertia transfer factor $1/(1 + i\omega m_b Y_{\text{free}})$ to feed-forward radiation, use a tapered soundboard aperture and distributed bridge line in the Rayleigh integral, model lid/case stereo cross-mixing to eliminate single-ear free-field nodal nulls, extend log-spaced feed-forward modes to 15 kHz with overlap-preserving thinning, and preserve per-octave integrated radiation power.
3. **Unnaturally long aftersound & wound→plain cliff:** missing baseline intrinsic loss $b_1$ (Bensa et al. 2003) left plain-string aftersound $T_{60}$ at 40–106 s, with a 5–7× step discontinuity at `last_wound`.
   - **Fix:** add the literature baseline loss $b_1$ (0.32–0.72 s⁻¹ across A0–C8) and scale winding friction continuously by copper mass fraction $(\mu - \mu_{\text{core}})/\mu$.
4. **Over-stiff hammers & bass multi-bounces:** `force_at_mm` (`237–4467 N`) was 6–10× stiffer than measured hammers (Chaigne & Askenfelt 1994 II; Stulov 1995), causing 2.6–3.4 kHz bass impact spikes and multi-pulse bounces on 19–20 keys (1.02 ms on Upright A0).
   - **Fix:** bring `force_at_mm` and `felt_p` into the measured Chaigne/Stulov range (`~40 N` at A0, `~160 N` at C4, `~1100 N` at C8), removing the inverted upright `bass_felt_scale`.

**Done when:**
- Failing spec tests in `training/test/literaturepiano_spec.jl` pin all five defects, then pass after fixing `training/src/piano/LiteraturePiano.jl`.
- All five models are re-exported as `2026-12-21` (removing `2026-12-19`), Rust golden parity and all repo gates pass, cross-family review is triaged, and [[t-115-literature-pianos-listening-and-scores|T-115]]'s listening clips and hybrid T-022/T-066 scores are updated in [[t096-literature-pianos|the evaluation]].

## Implementation (2026-12-21)

- `training/src/piano/LiteraturePiano.jl`:
  - Clamped, crowned shallow-shell ribbed plate (`edge_restraint = 0.45`, `crown_hz` 62–82 Hz → $f_{1,1} \approx 84.6\text{–}119.6\text{ Hz}$), unified `bridge_mass` setting $y_0$, modal mass $0.25(\rho_s a b + m_b)$, and series bridge-inertia radiation low-pass $1/(1 + i\omega m_b Y_{\text{free}})$.
  - `96×88` Rayleigh quadrature grid (`< 0.4 dB` vs `240×210` up to 16.6 kHz), tapered soundboard aperture, 6-point curved bridge line, near-coincident stereo mics with lid cross-mixing (`|side| <= 0.25 |mid|`), log-spaced thinning to 15 kHz with overlap broadening ($M \ge 1.5$) and per-octave integrated power preservation, small local bridge piston (`0.002 m²`).
  - Strictly sub-critical coupled participation $\mu_m$ derived per mode against low-register string admittance on both MIT plates and `salamander_hybrid_board`, inversely scaling coupled output gains so `board_transfer` $H(f)$ stays continuous across 200 Hz (MIT) and identical to Salamander's fitted $H(f)$ (hybrid).
  - Converged partial-1-only coupled-eigenvalue tuning (preserving exact $p \ge 2$ inharmonicity and `curve.cents_et`), baseline intrinsic loss $b_1$ (0.32–0.72 s⁻¹) + continuous copper-fraction winding friction, Chaigne/Stulov measured hammer stiffness, and hybrid C4 v80 peak level matching to `salamander-c5-physical`.
- `training/scripts/t096_literature_piano.jl`: bumped `VERSION = "2026-12-21"`, added `"T-116"` to `fit.tasks`, preserved hybrid's rescaled `bridge_mu`/`out_gain`, disclosed CC-BY-4.0 rescaling in hybrid `ATTRIBUTION.md`, and added `listen <name>|all` (consistent per-design gain) and `report all`.
- Re-exported all five `2026-12-21` models (removing `2026-12-19`), updated Rust model path references (`literature_models_spec.rs`, `readouts/tests.rs`, `editor/tests.rs`), refreshed listening clips in `data/t096/<name>/`, and ran T-022/T-066 objective scoring for `salamander-c5-literature/2026-12-21`.

## Review and triage (2026-12-21, Claude Opus 5.5 High via `agy`)

Independent read-only physics & code review (`claude-opus-5-5-high`, 14 findings: 2 High, 5 Medium, 7 Low). Every finding was probed and reproduced by RED tests before fixing:

1. **#1 (High) — 24×22 Rayleigh grid aliased +18 to +29 dB above 10 kHz:** confirmed by `240×210` probe (`+28.9 dB` at `(25, 20)` 13.8 kHz). Fixed with `96×88` grid (`< 0.4 dB`, ~0.12 s/piano) and pinned by a `180×160` quadrature accuracy regression test.
2. **#2 & #4 (High/Med) — Fixed $\mu$ caps (`0.18` / `0.055`) were not guaranteed sub-critical for low bass overtones (`p = 2..7`) or Salamander's narrow 50.5 Hz mode ($\sigma = 1.13$):** confirmed (`salamander k30 p=1` sideband ratio `0.222`). Fixed by deriving per-mode sub-critical $\mu$ caps from low-register $g_{\text{eff}}$ and $|\sigma_b - \sigma_s|$ on both MIT and hybrid, pinned by explicit sub-criticality and all-partial (`p = 1..10`) wolf-free tests.
3. **#3 (Med) — MIT coupled modes radiated ~7 dB too weakly below 200 Hz (`scale_drive = 1` vs `drive_mag`):** confirmed (`80–195 Hz` only +0.86 to +2.35 dB above `205–400 Hz`). Fixed with `scale_drive = drive_mag / μ[i]` (bringing MIT radiation right onto Salamander's measured curve) and pinned in the radiation tilt test.
4. **#5 (Med) — Tuning test reused generator's matrix, evaluated string 1 (`-0.6 c`), and ignored `< 8 c` wolf splits:** confirmed. Fixed to evaluate unison mean, forbid any secondary weight `>= 0.15`, and add an independent steady-state rendered-audio DTFT pitch check (`render_physical`, 1.0–2.5 s) across all 5 designs.
5. **#6 (Med) — Compensating `f0_hz` shifted higher partials by up to +3.7 c and diverged from `curve.cents_et`:** confirmed (`+3.68 c` on German E2). Fixed to adjust only partial 1 (`freq[:, q, 1]`), pinned by `p = 2..6` exactness test (`<= 1e-3 c`).
6. **#7 (Med) — Bridge mass counted inconsistently across $y_0$, `mode_mass`, and `t_bridge`:** confirmed. Unified onto one physical `bridge_mass = d.bridge_mass_scale * 0.45 * ab / 2.2` with `mode_mass = 0.25 * (surface_mass * ab + bridge_mass)`.
7. **#8 (Low) — Direct piston area 4× too large (`0.008`):** confirmed. Restored `0.002 m²` and pinned `<= -20 dB` below modal radiation at 100 Hz.
8. **#9 (Low) — Thinning edge cases (`n_rem == 1` `0/0` NaN, `n_low >= max_modes` overflow):** confirmed. Guarded `n_rem == 0`, `n_rem == 1`, and monotonic distinct clamping, pinned by edge-case tests.
9. **#10 (Low) — Forced modal phase alignment departs from free-field Rayleigh antiresonances:** documented by-design trade-off (open-lid/asymmetric soundboard); no code change.
10. **#11 (Low) — Looser spec bounds & Float64-only hybrid $H(f)$ check:** tightened modal density (`0.035..0.060` full & kept), $f_{1,1}$ (`80..125 Hz`), `12800` octave check, median+max pan (`<= 2 dB` / `<= 15 dB`), C2–C8 single-pulse contact check, `p = 1..3` wound→plain check, and exported Float32 hybrid $H(f)$ test.
11. **#12 (Low) — `render_listening` inconsistent per-clip scaling & Julia missing hybrid attack/noises:** fixed to apply one consistent C4-anchored gain across all three clips per design and document Rust full-engine auditioning for the hybrid.
12. **#13 (Low) — Hybrid `ATTRIBUTION.md` did not disclose CC-BY-4.0 rescaling:** fixed and pinned by test.
13. **#14 (Low) — Fixed 4-iteration tuning loop without convergence check:** replaced with converged loop (`< 0.005 c` target, error if `> 0.5 c`).
