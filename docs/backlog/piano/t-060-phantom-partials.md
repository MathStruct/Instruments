---
title: "T-060 — Phantom partials in the bass: Bank–Sujbert longitudinal resonators, Salamander fit, format v8 and Rust engine"
---
# T-060 — Phantom partials in the bass: Bank–Sujbert longitudinal resonators, Salamander fit, format v8 and Rust engine

**Status:** done (D1–D6 accepted by the maintainer, 2026-12-09; listening check pending) · **Area:** julia, rust, piano · **Depends on:** [[t-067-rust-physical-engine|T-067]] (done)

**Read for that:** [[piano-08-nonlinear-string|Piano 08]], [[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], [[piano-model-file|Piano model file]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

**Why:** [[t-058-physical-strings|T-058]] and [[t-067-rust-physical-engine|T-067]] built the linear physical string + modal soundboard + coupled nonlinear hammer model in Julia and Rust (`model = "physical"`, format v7). Apart from the hammer felt, the strings are still strictly linear: at *ff* in the bass, real piano strings stretch enough that $(\partial_x y)^2$ excites longitudinal waves and produces **phantom partials** at $f_m + f_n$ and $|f_m - f_n|$ (Conklin 1999; [[piano-08-nonlinear-string|Piano 08]]). Without them, loud bass notes sound too smooth and lack the metallic bass growl.

A diagnostic probe of Salamander Grand Piano V3's bass recordings (0.05–1.05 s Hann window, clean non-transverse $2f_n$ even and $f_n + f_{n+1}$ odd frequencies separated $> 3.5$ Hz from every transverse partial) confirms how prominent they are on the Yamaha C5:

| Key | MIDI | Strings | `v16` median trans (dB) | `v16` even / odd above bg (dB) | Strongest even / odd phantom @ `v16` | `v16 − v4` growth ratio (even / odd vs trans) | `v16` pitch glide (cents) |
| --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| A0 | 21 | 1 | −42.7 | +20.3 / +19.1 | −60.7 dB @ 1860 Hz / **−39.0 dB @ 636 Hz** | 1.77× / 1.24× | +2.07 |
| C1 | 24 | 1 | −41.5 | +17.7 / +21.4 | −49.6 dB @ 991 Hz / −44.9 dB @ 1448 Hz | 1.82× / 1.65× | +1.88 |
| D#1 | 27 | 1 | −49.2 | +4.2 / +0.1 | −62.9 dB @ 1016 Hz / −51.2 dB @ 1461 Hz | 1.79× / 2.18× | +0.35 |
| F#1 | 30 | 2 | −49.1 | +17.8 / +15.7 | −56.2 dB @ 1207 Hz / −60.7 dB @ 1540 Hz | 1.38× / 1.89× | +0.29 |
| A1 | 33 | 2 | −49.8 | +11.5 / +17.7 | −58.4 dB @ 1435 Hz / −51.0 dB @ 2172 Hz | 1.52× / 1.98× | −1.36 |
| C2 | 36 | 2 | −56.0 | +8.3 / +14.9 | −50.5 dB @ 2107 Hz / −71.7 dB @ 1640 Hz | 2.25× / 1.55× | +0.35 |
| D#2 | 39 | 2 | −55.2 | +17.5 / +11.5 | −50.4 dB @ 1872 Hz / −58.0 dB @ 1636 Hz | 1.48× / 1.90× | −1.27 |
| F#2 | 42 | 3 | −53.5 | +25.2 / +25.6 | −63.3 dB @ 2227 Hz / −70.4 dB @ 3076 Hz | 1.55× / 1.71× | −0.32 |
| A2 | 45 | 3 | −60.2 | +10.7 / +8.9 | −85.1 dB @ 2205 Hz / −85.9 dB @ 1872 Hz | 0.98× / 1.13× | −0.08 |
| C3 | 48 | 3 | −63.0 | +23.0 / +19.1 | −80.4 dB @ 3963 Hz / −77.8 dB @ 1965 Hz | 1.62× / 1.15× | −0.23 |

Key observations from the recordings:
- **Both even ($2f_n$, $m+n$ even) and odd ($f_m + f_n$, $m+n$ odd) phantoms are strong across the wound bass (`A0–F#2`)**, peaking within 0–10 dB of the median transverse partial (`A0` odd phantom at 636 Hz actually exceeds the median transverse partial) and growing quadratically (~1.5×–2.25× dB/dB vs transverse).
- **Clear bass/tenor transition above `F#2`/`G#2`:** phantom energy drops ~20 dB by `A2` (plain steel strings jump to much higher $f_{L,1}$).
- **Pitch glide is tiny** (~2 cents on `A0–C1` only, < 1 cent above `D#1`), confirming [[piano-08-nonlinear-string|Piano 08]]'s assessment that longitudinal phantom partials are the dominant audible nonlinearity.

## What (under proposed D1–D6)

1. **Julia longitudinal phantom-partial model (`training/src/PhysicalPiano.jl`):**
   - Per bass key $k$ with $R_k > 0$ longitudinal modes, compute per-string, per-polarisation even- and odd-partial dimensionless transverse slope sums directly from the existing velocity-scaled modal coordinates $u_j$:
     $$w_j = \frac{n \cdot f_{1,k}}{f_j}, \qquad S_{+,s,q} = \sum_{\substack{n \text{ even} \\ f_j < f_{\text{nl}}}} w_j u_j, \qquad S_{-,s,q} = \sum_{\substack{n \text{ odd} \\ f_j < f_{\text{nl}}}} w_j u_j$$
     capped strictly at $f_{\text{nl}} = \min(f_{\text{cut}}, 0.24 f_s)$ so all quadratic sum frequencies $f_m + f_n < 0.48 f_s$ are **strictly alias-free with zero oversampling** at 44.1, 48, and 96 kHz.
   - Sum per-string quadratic drives across the unison (no cross-string terms; preserves real una corda and unison beating):
     $$e_k(t) = \sum_{s,q}\left(S_{+,s,q}^2 + S_{-,s,q}^2\right), \qquad o_k(t) = 2\sum_{s,q} S_{+,s,q} S_{-,s,q}$$
     with a 1-pole DC blocker at `dc_block_hz` (~15 Hz) on $e_k(t)$ so both channels are strictly zero-DC.
   - Drive $R_k \le R_{\max}$ damped longitudinal second-order resonators per bass key (same prewarped trapezoidal integrator `coeff!` in `f64`, parity-matched: even modes driven by DC-blocked $\tilde e_k$, odd modes by $o_k$; midpoint displacement output $u_{L,\text{mid}}$ gives flat low-frequency tension plateau + resonant peak at $f_{L,r}$ with zero sample-rate dependence).
   - Inject the summed longitudinal bridge force $F_L(t) = \sum_{k,r} g_{k,r} u_{k,r,\text{mid}}$ **feed-forward** into the soundboard radiation (`f_board = F_trans + F_long` into the 323 feed-forward board modes + `direct_gain`, never back into `vbridge`), preserving the transverse string + coupled board + hammer loop's exact discrete passivity and guaranteeing unconditional BIBO stability.
2. **Salamander bass fit & evaluation (`training/scripts/t060_phantom.jl`):**
   - Fit smooth per-key longitudinal mode frequencies $f_{L,r}(k)$, damping $\sigma_{L,r}(k)$, and coupling gains $g_{k,r}(k)$ on Salamander's bass keys (`A0–G#2`, up to `C3` if justified; CC BY 4.0 only, ADR-0007) against measured clean even and odd phantom partial spectra across `v4, v8, v12, v16` (checking quadratic scaling across velocities from one velocity-independent gain per mode).
   - Save results in `training/results/salamander/t060_*.{csv,toml,md,png}` and write A/B listening clips (recording vs linear physical vs physical + phantom on `A0`, `C1`, `F#1`, `C2`, `F#2` at `v4`/`v12`/`v16`, velocity sweeps, bass chord) to `data/t060/` (untracked).
3. **Format v8 (`training/src/PianoModelFile.jl`, `crates/model-format`):**
   - Bump `format_version = 8` (`PianoModelV8`), keeping `model = "measured-modal"` unchanged in tables/semantics (bumping `models/piano/salamander-c5/` to `2026-12-09/`, bit-identical audio; shipped CLAP plugin stays on it until T-061).
   - Add optional `[phantom]` section + `phantom.*` tensors on `model = "physical"` (forbidden on `measured-modal`), with strictly matching Julia and Rust validation.
   - Export `models/piano/salamander-c5-physical/2026-12-09/` (format v8, `model = "physical"`) with fitted `[phantom]`, refitted D5 residual knock (so nothing is double-counted), T-057 noises, and `golden.safetensors` covering bass *ff* phantom partials.
4. **Rust physical engine (`crates/dsp/src/piano/physical/`):**
   - Add zero-allocation phantom slope accumulation and scalar `f64` longitudinal resonator bank in `PhysicalCoeffSet` / `PhysicalEngine` (active only on sounding bass keys with `n_modes > 0`, muted cleanly when `f_L >= 0.49 f_s` or `phantom_amount == 0`).
   - Add `PianoEngine::set_phantom_amount(f32)` (0.0…2.0, default 1.0, preserved across `reset`/`AllNotesOff`/`prepare`, no-op on `measured-modal`) for A/B tests and future UI wiring; no new CLAP parameter or GUI change yet.
   - Verify golden parity (`< 1e-4` rel peak across block sizes 1, 64, 513), quadratic velocity scaling, alias-freedom, exact passivity of the transverse subsystem, live tuning / `StringEdits` tracking, `no_alloc`, and release CPU cost.

Out of scope: Kirchhoff–Carrier pitch glide (under D1 a), new CLAP parameters or editor UI changes (under D5 a), switching the shipped CLAP plugin from `measured-modal` to `physical` (T-061), full differentiable refinement & 50-piece MAESTRO validation (T-061), and refreshing shipped `demos/` (shipped plugin sound does not change).

## Decisions

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Nonlinear mechanism & coupling | (a) **Bank–Sujbert parity-split longitudinal resonators ($S_+^2 + S_-^2$ even + $2 S_+ S_-$ odd, DC-blocked even channel, alias-free cap $f_n < \min(f_{\text{cut}}, 0.24 f_s)$, feed-forward into soundboard radiation `ff + direct_gain`) — no pitch glide**; (b) (a) + Kirchhoff–Carrier tension-modulation pitch glide (time-varying $\theta_j(t)$ per bass sample); (c) Single-sum $s(L)^2$ without even/odd parity split | **(a)**: Salamander shows strong even *and* odd phantoms (15–25 dB above background, 1.5–2.25× quadratic growth) while pitch glide is ≤ 2 cents on A0–C1 only; parity-split costs the same $O(N)$ flops as a single sum, avoids unphysical DC on odd modes, requires zero oversampling, and feed-forward injection keeps the transverse bridge loop 100 % passive and unconditionally stable |
| **D2** | Bass range & per-key vs per-string resonators | (a) **Per-string squared slopes summed into one shared bank of $R \le 4$ longitudinal resonators per bass key** (fitted across the wound bass A0–G#2, up to C3 where measurable; `n_modes = 0` on higher keys); (b) Separate longitudinal resonator bank per unison string ($n_s \times R$); (c) Per-key slope summed *before* squaring | **(a)**: squaring per string eliminates unphysical cross-string $s_1 s_2$ terms and preserves real una corda and unison phantom beating, while sharing the $R$ resonators per key is acoustically equivalent (longitudinal damping $10\text{--}40$ Hz $\gg$ unison detune $< 1$ Hz) and keeps total cost to ~4–16 scalar resonators per active bass note (< 0.1 % desktop CPU) |
| **D3** | Model format & scope | (a) **Bump to `format_version = 8` (`PianoModelV8`) with optional `[phantom]` section on `physical` only**, and deliver Julia + Salamander fit + format v8 + Rust engine end-to-end in T-060 (updating `salamander-c5` and `salamander-c5-physical` to `2026-12-09/`, shipped CLAP plugin still on `salamander-c5` `measured-modal` with bit-identical audio); (b) Keep `format_version = 7` with optional `[phantom]`; (c) Julia-only fit in T-060, defer format v8 + Rust to a separate task | **(a)**: honours [[piano-model-file|Piano model file]]'s strict version-bump contract, matches the backlog row (`julia, rust, piano · Depends on: T-067`), and keeps the scope compact (~250 lines of core DSP across Julia + Rust) |
| **D4** | Fitting target on Salamander (CC BY 4.0) | (a) **Fit smooth per-key longitudinal modes ($f_{L,r}, \sigma_{L,r}, g_{L,r}$, $R = 3\text{ or }4$ alternating odd/even) to Salamander's clean non-transverse even and odd phantom spectra across `v4, v8, v12, v16`** (interpolated smoothly across unsampled bass keys; verified for quadratic scaling across velocities and zero degradation of transverse partials); (b) Hand-tuned Bank & Sujbert literature curves without fitting to Salamander | **(a)**: Salamander's bass recordings show clean, reproducible phantom peaks across `A0–F#2`; fitting one velocity-independent gain per mode across 4 velocity layers directly validates the quadratic physics |
| **D5** | Plugin parameters & editor UI | (a) **No new CLAP parameter or GUI change in T-060**; add `PianoEngine::set_phantom_amount(f32)` (`0.0..=2.0`, default `1.0`) for A/B testing, keep shipped CLAP plugin on `salamander-c5` (`measured-modal`) untouched; (b) Add CLAP parameter id 20 (*Phantom partials*) in *Resonance & noises* now | **(a)**: avoids exposing an inert parameter on the shipped `measured-modal` plugin before T-061 switches the default to `physical`, while keeping A/B evaluation and future UI wiring trivial |
| **D6** | Knock refit, golden & benchmarks | (a) **Refit D5 residual knock on physical + phantom when exporting `salamander-c5-physical/2026-12-09/`**, extend `golden.safetensors` with bass *ff* notes (`A0`/`C1`/`C2`), record release CPU cost delta and Salamander bass phantom metrics + A/B listening clips (`data/t060/`), deferring full 50-piece MAESTRO re-run to T-061; (b) Also re-run T-066's full 50-piece MAESTRO benchmark now | **(a)**: prevents double-counting phantom energy in the D5 knock, proves golden parity and CPU overhead cleanly, and leaves full MAESTRO re-benchmarking for T-061 |

## Done when

- The maintainer has approved D1–D6 before implementation starts.
- **Format v8 (`training/src/PianoModelFile.jl`, `crates/model-format`):**
  - `PianoModelV8` validates `measured-modal` (refusing `[phantom]` / `phantom.*`) and `physical` (with or without `[phantom]`) identically in Julia and Rust; v1–v7 are refused naming the version.
  - All `[phantom]` fields (`kind = "longitudinal_modes"`, `max_modes ∈ 1..=8`, `max_partial_hz > 0`, `dc_block_hz ∈ (0, 100]`) and tensors (`phantom.n_modes [K] u8`, `phantom.freq_hz/sigma/gain [K, R] f32`, `phantom.parity [K, R] u8`, zero-padded beyond `n_modes`, frequencies `< reference_rate_hz / 2`, `sigma > 0`, `gain >= 0`, `parity ∈ {0, 1}`) validated identically on both sides.
  - `models/piano/salamander-c5/2026-12-09/` (v8 `measured-modal`, bit-identical audio) and `models/piano/salamander-c5-physical/2026-12-09/` (v8 `physical` + fitted `[phantom]` + refitted D5 knock + T-057 noises + golden) load and validate cleanly; superseded `2026-12-08/` directories removed.
- **Tests (written first from specification, independent model family):**
  - **Julia (`training/test/physicalpiano.jl`):**
    - Exact phantom frequencies: two-mode transverse excitation produces sum ($f_m + f_n$) and difference ($|f_m - f_n|$) peaks matching parity (even modes get $m+n$ even only; odd modes get $m+n$ odd only).
    - Quadratic scaling: doubling transverse excitation amplitude quadruples (+12 dB) phantom partial amplitude.
    - Zero DC offset on both even and odd channels; zero aliasing when transverse modes exist above $0.24 f_s$ (at 44.1, 48, and 96 kHz).
    - Exact passivity of the transverse string + coupled board + hammer subsystem unchanged (`mechanical_energy` strictly non-increasing) and BIBO stability of longitudinal resonators.
    - Per-string independence: no cross-string $s_1 s_2$ terms; real una corda alters phantom level physically.
    - Bit-identical output to T-067 when `[phantom]` is absent or `gain == 0`.
  - **Rust (`crates/dsp`, `crates/model-format`):**
    - Format v8 round-trip and negative validation tests (v7 rejected, `[phantom]` on `measured-modal` rejected, every out-of-range/non-zero-padding/NaN field rejected).
    - Golden parity within `1e-4` rel peak at block sizes 1, 64, and 513 for both `salamander-c5` (`measured-modal`) and `salamander-c5-physical` (`physical` + `[phantom]`, including bass *ff* notes).
    - Quadratic scaling (+12 dB per +6 dB transverse), parity isolation, alias-freedom at 44.1 / 48 / 96 kHz, `set_phantom_amount(0.0)` bit-identical to no-phantom model, tracking of retuned pitch (`NoteEdits` / `StringEdits` *Detune* & *Inharmonicity*), 88-key `vel = 127` stress stability (no NaN/Inf), and `no_alloc` RT safety on physical model with active bass phantom partials.
- **Fit, evaluation & listening:**
  - Salamander bass phantom fit committed in `training/results/salamander/t060_*` (CC BY 4.0, ADR-0007) with side-by-side table (recording vs linear physical vs physical + phantom across bass keys and velocity layers) and release CPU timing delta in *Outcome*.
  - Listening clips written to `data/t060/` (untracked).
- **Independent cross-family review** of the implementation (format v8 validation, Julia & Rust phantom DSP, RT safety) triaged and every reproduced finding backed by a regression test.
- **All `AGENTS.md` gates green:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`, `cargo xtask bundle piano --release`, `clap-validator validate "target/bundled/Instruments Piano.clap"`, and `scripts/gui-smoke-test.sh` in `.#gui-test` (if plugin touched).
- **Vault updated:** [[piano-model-file|Piano model file]] (v8 spec), [[piano-08-nonlinear-string|Piano 08]] (implementation link), [[piano-notes|Piano notes]], this page moved to [[done|Done]], and [[status|Status]] overwritten.

## Outcome (2026-12-09)

### 1. Format v8 & committed models
- **Julia (`training/src/PianoModelFile.jl`, `training/src/ReferencePiano.jl`) & Rust (`crates/model-format/src/{lib,piano}.rs`):** bumped to `format_version = 8` (`PianoModelV8`), keeping `model = "measured-modal"` unchanged (refusing `[phantom]` / `phantom.*`) and adding optional `[phantom]` (`kind = "longitudinal_modes"`, `max_modes ∈ 1..=8`, `max_partial_hz ∈ (0, ref_rate/2)`, `dc_block_hz ∈ (0, 100]`) plus the five `phantom.*` tensors (`n_modes`, `freq_hz`, `sigma`, `gain`, `parity`) on `model = "physical"`. Versions 1–7 are refused naming 8, with 1-to-1 validation parity verified by matching 34-case refusal batteries in Julia and Rust.
- **`models/piano/salamander-c5/2026-12-09/`:** bumped to `format_version = 8` (`measured-modal`, bit-identical audio; shipped CLAP plugin stays on it until T-061, so shipped `demos/` need no refresh; superseded `2026-12-08/` deleted).
- **`models/piano/salamander-c5-physical/2026-12-09/`:** exported by `training/scripts/t058_physical.jl export` with 96 fitted bass longitudinal phantom modes (4 modes/key across `A0–G#2`), refitted D5 residual knock, T-057 noises, `curve.log10_B`/`curve.cents_et`, and 27-event 2.0 s `f32`-rounded golden vectors including bass *ff* notes (`A0` vel 124, `C2` vel 120).

### 2. Julia & Rust phantom physics
- **Julia (`training/src/PhysicalPiano.jl`):** added `PHANTOM_EVEN`, `PHANTOM_ODD`, `KeyPhantom`, `PhantomConfig`, `set_phantom_amount!`, and zero-allocation per-key `PhantomBank` stepping per-string parity-split transverse slope sums ($w_j = n f_{s,q,1} / f_j$ over modes $< \min(f_{\text{cut}}, 0.24 f_s)$, zero oversampling / zero aliasing), 1-pole DC blocker on the even channel, and prewarped `f64` trapezoidal longitudinal resonators injecting $F_L$ feed-forward into the soundboard (`ff` modes + `direct_gain` only, preserving exact discrete passivity of `mechanical_energy` on transverse strings + coupled board).
- **Rust (`crates/dsp/src/piano/physical/{model,coeffs,kernel,engine}.rs`, `crates/dsp/src/piano/engine.rs`):** added `PhantomParity`, `PhantomMode`, `PhantomModelData`, `PhantomCoeffs`, `PianoEngine::set_phantom_amount` / `phantom_amount` (`0..=2`, `NaN → 0`, preserved across `reset`/`AllNotesOff`/`prepare`), and contiguous SIMD-friendly `f32` FMA slope accumulation (`kernel::phantom_slope_regular` over regular `(p, q, s)` bass key spans, verified against the general scalar fallback in `kernel::tests::phantom_slope_regular_matches_scalar_reference_for_all_string_counts`) feeding exact `f64` longitudinal resonators inside `StepChunk`. Moved `bridge_any_moved` activation inside `StepChunk` so sympathetically excited bass keys start phantom stepping on the exact same sample at block sizes 1, 13, 64, and 513. Zero audio-thread allocations (`assert_no_alloc`), `#![deny(unsafe_code)]`.

### 3. Salamander bass fit & evaluation (`training/scripts/t060_phantom.jl`, CC BY 4.0)
Fitted 4 longitudinal modes/key (`odd, even, odd, even`, `max_partial_hz = 5000 Hz`, `dc_block_hz = 15 Hz`) across the 8 sampled wound-bass keys (`A0–F#2` × `v4, v8, v12, v16`), smoothed and interpolated across `A0–G#2` (MIDI 21–44, tapered at `G2–G#2`). Committed results: `training/results/salamander/t060_{phantom.toml,keys.csv,eval.csv,summary.md}`; 20 stereo A/B listening clips in untracked `data/t060/` (`A0`, `C1`, `F#1`, `C2`, `F#2` × `v4/v12/v16`, `A0`/`C2` velocity sweeps, loud bass chord).

| Key (MIDI) | Even phantom MAE (dB) lin → ph | Odd phantom MAE (dB) lin → ph | Trans MAE (dB) lin → ph | `v16` top phantom rec vs ph (dB) | `v16 − v4` growth ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| A0 (21) | 36.4 → **14.1** | 34.4 → **14.8** | 6.71 → 6.76 | −34.3 vs −38.6 | 2.23× |
| C1 (24) | 35.2 → **16.2** | 34.7 → **15.7** | 7.48 → 7.48 | −38.1 vs −36.0 | 2.02× |
| D#1 (27) | 36.2 → **15.6** | 37.3 → **14.3** | 12.70 → 12.74 | −27.9 vs −40.4 | 1.96× |
| F#1 (30) | 42.3 → **21.7** | 39.7 → **20.1** | 6.86 → 6.80 | −34.9 vs −33.8 | 3.02× |
| A1 (33) | 34.3 → **13.4** | 36.2 → **16.1** | 7.12 → 7.11 | −39.2 vs −48.1 | 2.88× |
| C2 (36) | 43.0 → **19.1** | 44.7 → **17.3** | 4.86 → 4.88 | −47.3 vs −47.5 | 3.28× |
| D#2 (39) | 42.5 → **16.3** | 43.5 → **15.3** | 8.57 → 8.54 | −37.4 vs −49.6 | 3.63× |
| F#2 (42) | 54.3 → **18.0** | 43.3 → **14.3** | 10.06 → 10.08 | −54.2 vs −61.1 | 2.52× |
| **Overall** | **39.15 → 16.79** | **37.98 → 16.17** | **8.05 → 8.05** | — | — |

### 4. Desktop release CPU benchmark
`target/release/instruments-demos render --no-ogg` (all 8 demo pieces = 594.5 s stereo 48 kHz, 64-sample blocks, idle desktop CPU):

| Build | Wall time (594.5 s audio) | % of 1 desktop core | Real-time factor | Notes |
| --- | ---: | ---: | ---: | --- |
| T-067 linear physical (`salamander-c5-physical/2026-12-08`) | 148.0 s | 24.9 % | 4.0× | Baseline without `[phantom]` |
| T-060 initial scalar indirect-gather slope loop | 258.0 s | 43.4 % | 2.3× | +110 s when sustain keeps all 24 bass keys live |
| T-060 contiguous SIMD `f32` FMA slope accumulator | **155.8 s** | **26.2 %** | **3.8×** | **+7.8 s (+1.3 % core / +5.3 % relative)**; `boogie.mid` 57.6 s in 8.82 s (6.5×) |

### 5. Spec tests, independent review triage & gates
- **Spec-driven tests (Mistral Large 4.0, written first from spec):** `training/test/phantom_spec.jl` (262 assertions), `crates/model-format/tests/piano_v8_phantom_spec.rs` (8 tests incl. 34-case refusal battery), `crates/dsp/tests/piano_phantom_spec.rs` (15 tests incl. golden 1/64/513, parity, quadratic scaling, zero DC, alias-freedom, live `StringEdits` swap, `assert_no_alloc`).
- **Implementation:** GLM-5.3 (Julia physics, format v8 Julia & Rust, Rust physical phantom engine); main session wrote `t060_phantom.jl`, fixed `bridge_any_moved` block-size sync caught by `piano_physical_spec`, and replaced the scalar gather slope loop with `kernel::phantom_slope_regular`.
- **Independent cross-family review — Mistral Large 4.0 (`vibe --agent review`, 9 live cargo/Julia probes + static parity check):** 0 high, 0 medium, 1 low (pre-existing `keys.len() < 88` synthetic `PhysicalModelData` note in `tuning.rs`, unreachable via v8), 3 minor by-design observations (`0.49 f_s` keep boundary matching `partial`/`soundboard`, tuned-frequency slope weights in Rust, `f32` `f_board` absorbed by golden tolerance). Codex hit its weekly quota (resets 2026-12-10 11:35); DeepSeek fallback ran out of turns before writing a summary.
- **All `AGENTS.md` gates green (2026-12-09):**
  - `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings)
  - `cargo nextest run`: **501 passed**, 0 failed, 2 skipped
  - `cargo test -p instruments-piano` (single-process CI gate): **128 passed**, 0 failed, 1 ignored
  - `julia --project=training -e 'using Pkg; Pkg.test()'`: **13,822/13,822 passed**
  - `cargo xtask bundle piano --release` (12 MB, unchanged) + `clap-validator validate "target/bundled/Instruments Piano.clap"`: **38 passed**, 0 failed, 0 warnings, 6 skipped.
