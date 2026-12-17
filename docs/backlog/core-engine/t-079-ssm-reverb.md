---
title: "T-079 — Plan: a state-space-model reverb as an opt-in alternative"
---
# T-079 — Plan: a state-space-model reverb as an opt-in alternative

**Status:** done (2026-12-17; D1(b) built: standalone `--room ssm`, plugin *Room engine*; timed on the Pi 3) · **Scope:** julia, rust, dsp · **Depends on:** [[t-076-room-response|T-076]], [[t-078-room-in-the-products|T-078]]

**Read for that:** [[t-076-room-response|T-076]] (*Design*, *Result*), [[t-078-room-in-the-products|T-078]].

**What:** A plan, not an implementation yet (maintainer, 2026-12-12): a reverb whose late part is a learned linear state-space model (diagonal or structured SSM, e.g. S4/S5-style, or a feedback-delay network as its special case) instead of convolution with a stored noise tail. Its appeal: cost independent of the decay time, no convolution latency, smooth parameter changes, and the same differentiable fitting in Julia. Offered as an **opt-in** room quality next to the convolution room, never the default until listening says so.

The plan should settle: the state dimension and structure (complex diagonal modes per band vs an FDN with absorption filters); how it is fitted (to T-076's convolution responses and band decays, with the same scores and placements); stability by construction (pole radius < 1 at every rate); stereo decorrelation; cost per sample against T-017's convolver on the reference machine and the Pi 3; and how it plugs into T-078's quality levels.

**Done when:** a written design on this page with a cost estimate and a small Julia feasibility fit against one T-076 response (band T60 and Schroeder-curve errors within T-076's limits), so the maintainer can decide whether to build it.

---

## Design (2026-12-16)

### 1. Structure and state dimension: passive FDN over complex diagonal SSM

Both candidate linear SSM families were tested in Julia (`training/scripts/t079_ssm_feasibility.jl`) and timed in standalone Rust on the reference Ryzen 7 7800X3D:

- **Complex diagonal SSM (ruled out for full-band reverb).** A bank of $M$ parallel 1st-order complex poles ($z[n] = \Lambda z[n-1] + B x[n]$) can fit octave $T_{60}$ and Schroeder energy curves even at $M = 64$, because Schroeder curves measure only broadband/octave energy envelopes. However, achieving non-metallic modal overlap ($M_\text{ov} = \frac{dN}{df} \cdot \frac{3\ln 10}{\pi T_{60}} \gtrsim 1\text{–}3$) across 20 Hz–12 kHz requires thousands of poles. At $M = 64$, modal overlap is only **0.031 at 1 kHz** and **0.011 at 4 kHz**, with a **26.3–31.2 dB** raw spectral ripple (5th–95th percentile span vs 16.5–18.4 dB for T-076 convolution). Scaling to $M = 256$ still leaves overlap at 0.126 / 0.044 (20–27 dB ripple) while already costing **317.6 ns/sample** (2.8× slower than T-017 full convolution). At $M = 2048$ (still sparse above 2 kHz), cost reaches **2,379.5 ns/sample** (21× slower than T-017).
- **Passive Feedback Delay Network (recommended: structured sparse linear SSM).** An $N$-line FDN is a strictly linear time-invariant SSM whose state consists of $N$ circular delay buffers ($D_\text{delay} = \sum_{i=1}^N m_i$ shift-register states at zero FLOPs per state) plus $N \cdot S$ 1st-order absorption filter states:

$$s(n) = U \, D_\text{abs}(z)\, d(n) + b\, \tilde{x}(n), \qquad d_i(n) = s_i(n - m_i), \qquad y_c(n) = c_c^\top d(n)$$

For **`F16-S6`** (recommended primary configuration; **`F8-S6`** retained as a lower-cost comparison point):

| Component | `F16-S6` specification | Rationale |
|---|---|---|
| **Pre-delay & gauge** | 12 ms mono pre-delay (+ 24 samples in T-076 offline gauge; 0 extra samples in T-078 zero-latency plugin shift) | Aligns first FDN arrival at $24 + 576 + 768 = 1368$ samples (28.5 ms at 48 kHz), matching T-076's 28.0 ms onset |
| **Input tonal EQ** $G_\text{tone}(z)$ | 7 mono sections outside the loop: 88 Hz 1st-order low-shelf, 5 RBJ peaking EQs (125, 250, 500, 2000, 4000 Hz, $Q = 1$, bypassed if $f \ge 0.45 f_s$), 5657 Hz 1st-order high-shelf (1 kHz fixed at 0 dB) + wet gain $\operatorname{softplus}(u_w)$ | Separates initial octave spectral balance ($L_b$) from loop decay rates ($T_b$) at negligible mono cost (~1/16th of putting EQ inside the loop) |
| **Input diffuser** | 3 serial Schroeder allpasses (1.31, 2.87, 5.23 ms, $g = 0.65$) | Smooths the impulse buildup; raises 50 ms RMS-based normalized echo density (NED) from **0.05–0.07** (`plain16`) to **0.73–0.79** (`F16`) and 100 ms NED to **0.95–1.00** |
| **Delay lines** | $N = 16$ pairwise coprime integer lengths from continuous targets spanning 16–56 ms with deterministic jitter ($\sum m_i = 27{,}675$ samples = 0.577 s at 48 kHz; 112.8 KiB `f32` state) | Uniform modal density **0.577 modes/Hz** across the entire spectrum (overlap **0.74** at 125 Hz, **1.54** at 1 kHz, **2.05** at 4 kHz); spectral ripple **16.3–21.4 dB** matches convolution. Extending total delay to ~0.9–1.0 s raises 125 Hz overlap above 1.1 at zero extra FLOPs (+70 KiB RAM) if bass listening asks for it |
| **Feedback matrix** $U$ | Normalized Fast Walsh–Hadamard Transform $H_{16} / \sqrt{16}$ | Exact orthogonality ($\|U\|_2 = 1$), $N \log_2 N = 64$ adds/subs, zero multiplies (scaling folded into per-line base gain) |
| **Absorption filters** $D_\text{abs}(z)$ | Base gain $g_{\text{base},i}$ + $S = 6$ cascaded 1st-order bilinear attenuation-only shelves per line: low-shelf at 100 Hz, high-shelves at 125, 300, 800, 2200, 5600 Hz | T-076's physical decay rate $\alpha(f) = 3\ln 10 / T_{60}(f)$ rises monotonically from 3.6 to 16.9 s⁻¹; 6 first-order shelves fit all 8 octave bands at half the FLOPs and state of 6 biquads (1 low-shelf retained for generality) |
| **Parameter count** | 15 continuous, sample-rate-independent raw parameters (1 base rate, 6 shelf rates, 7 tonal log gains, 1 wet gain) | ~120 bytes of parameters vs 113,251 stereo IR frames; activation computes ~120 filter coefficients in < 0.1 ms (vs 65–280 ms for building T-076's convolution kernel) |

### 2. Stability by construction at every sample rate

For every delay line $i$ with exact quantized delay $\tau_i = m_i / f_s$:

1. **Base broadband gain:** $g_{\text{base},i} = \exp\!\big(-(\alpha_\text{floor} + \operatorname{softplus}(\theta_0))\,\tau_i\big) < 1$, with $\alpha_\text{floor} = 3\ln(10)/20\text{ s}^{-1}$ ($T_{60} \le 20\text{ s}$).
2. **Strictly passive 1st-order shelves:** each shelf $k \in \{1,\dots,6\}$ uses per-pass gain $G_{i,k} = \exp(-\operatorname{softplus}(\theta_k)\,\tau_i) \in (0, 1]$ and $t_k = \tan(\pi f_k / f_s) > 0$ (bypassed to unity if $f_k \ge 0.45 f_s$):
   - High-shelf: $H_{\text{hs}}(z) = \dfrac{(t_k + G_{i,k}) + (t_k - G_{i,k}) z^{-1}}{(1 + t_k) + (t_k - 1) z^{-1}}$, with $|H_{\text{hs}}(e^{j\omega})|^2 = \dfrac{t_k^2 + G_{i,k}^2 \tan^2(\omega/2)}{t_k^2 + \tan^2(\omega/2)} \in [G_{i,k}^2, 1]$.
   - Low-shelf: $H_{\text{ls}}(z) = \dfrac{(G_{i,k} t_k + 1) + (G_{i,k} t_k - 1) z^{-1}}{(1 + t_k) + (t_k - 1) z^{-1}}$, with $|H_{\text{ls}}(e^{j\omega})|^2 = \dfrac{G_{i,k}^2 t_k^2 + \tan^2(\omega/2)}{t_k^2 + \tan^2(\omega/2)} \in [G_{i,k}^2, 1]$.
   - Every section has a single real pole $p_k = (1 - t_k)/(1 + t_k) \in (-1, 1)$, zero resonance, and zero overshoot.
3. **Closed-loop contraction:** since $\|U\|_2 = 1$ and $\sup_{\omega \in [0,\pi]} |H_i(e^{j\omega})| \le g_{\text{base},i} < 1$, the loop transfer matrix $L(z) = \operatorname{diag}(z^{-m_i} H_i(z)) U$ satisfies $\sup_{|z| \ge 1} \|L(z)\|_2 \le \max_i g_{\text{base},i} < 1$. By the small-gain theorem, **every pole of the FDN strictly satisfies $|p| < 1$ at every sample rate** for any finite parameter vector.
4. **External sections & smooth parameter changes:** the 3 serial allpasses have poles at $0.65^{1/\text{lag}} < 1$; the mono tonal EQ is strictly outside the loop with a $0.45 f_s$ Nyquist guard on every peaking/shelf section. Because delay lengths $m_i$ are fixed at activation, runtime decay or tonal parameter changes update only filter coefficients smoothly per block without clicks, pitch glides, or allocations.

### 3. Stereo decorrelation

Injection uses alternating signs $b_i = (-1)^{i-1}/\sqrt{N}$. Stereo outputs read $y_L = c_L^\top d$ and $y_R = c_R^\top d$ with sign vectors $c_L, c_R \in \{\pm 1\}^N$ chosen so that:

$$c_L^\top c_R = 0 \qquad \text{and} \qquad (c_L^\top b)(c_R^\top b) = 0.$$

The second condition is essential (caught in review, F4): reciprocal delay paths $i \to j$ and $j \to i$ share identical total delay and produce a second-pass inter-channel cross term proportional to $(c_L^\top b)(c_R^\top b)$. In the first prototype, masks with $c_L^\top b = c_R^\top b = -4$ drove `F8` to $|\rho_{LR}| = 0.148$ (and 0.51 in the 125 Hz octave). Enforcing both orthogonality conditions (`0x596a`/`0x3ca6` for $N = 16$; `0x000f`/`0x0033` for $N = 8$, or any three pairwise-orthogonal non-DC Walsh rows) holds broadband late correlation at **$|\rho_{LR}| = 0.026\text{–}0.032$** across both network sizes, well inside T-076's 0.10 limit (and $\le 0.063$ in every octave for $N = 16$).

### 4. Fitting protocol and Julia feasibility results

**Protocol.** `training/scripts/t079_ssm_feasibility.jl` reuses T-076's unmodified `measured_reference`, `selected_parameters`, `render_model`, `source_highpass`, `analyse`, `curve_windows`, `curve_residual`, `least_squares`, and `score` functions (20 Hz LR4 source conditioning, 8-band LR4 crossover tree, distance gauge $r_0 / r_\text{ref}$, 3rd-order regularised octave early reflections). Fitting runs on Placement A only (24 damped least-squares iterations); Placement B is evaluated as a transfer check with zero retuning using the distance ratio $r_{0,B} / r_{0,A}$.

- **Objective:** late-only fits minimize T-076's unnormalized Schroeder curve residual through −50 dB (sampled every 96 frames). Complete-response fits (`F16-full`, `F16-A`, `F8-full`, `F8-A`) add $2\times$ the normalized Schroeder curve residual plus hinge penalties on excess slope error above 7% (on target −5 to −35 dB intervals) and excess normalized RMS above 1.3 dB; final evaluation always runs T-076's unmodified `score` (which refinds both crossings).
- **AD verification:** Enzyme Forward differentiates `fdn!` through all 15 parameters (mono EQ, 3 allpasses, delay loop, 6 shelves/line, FWHT). Checked against central differences ($h = 10^{-5}$) on the late-only loss at `START79` / 48 kHz: relative L2 error **`1.60 × 10⁻⁸`** (`F16`, max component `9.96 × 10⁻⁸`) and **`1.68 × 10⁻⁸`** (`F8`, max component `9.71 × 10⁻⁸`), well under T-076's `1e-4` limit. (The feasibility fits themselves used threaded forward differences for simplicity; production training would use Enzyme throughout.)
- **Passivity & rate-invariance verification:** all 24 loop sweeps (3 fits × 2 sizes × 4 rates: 44.1, 48, 96, 192 kHz) passed (`peak <= bound < 1`, max absorption pole `0.9967 < 1`). For the accepted `F16-full` fit, tail $T_{60}$ drift relative to 48 kHz stayed within **±3.23%** at 44.1 kHz, **±2.61%** at 96 kHz, and **±3.66%** at 192 kHz (bilinear frequency warping at 8 kHz; `F16-late` max drift 5.47% at 192 kHz).

**Feasibility scores** (counts out of 16 channel×band checks; T-076 limits: $T_{60} \le 10\%$, curve RMS $\le 1.5\text{ dB}$, $C_{50} \le 1\text{ dB}$, $|\rho_{LR}| \le 0.10$; verified deterministic run of `julia -t 8 --project=training training/scripts/t079_ssm_feasibility.jl`, 145 s wall time):

| Case | Target | T60 passes | Curve passes | C50 passes | Worst T60 | Worst curve RMS | Worst C50 | Late $|\rho_{LR}|$ |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `conv-A` (T-076 baseline) | Allen–Berkley A | 16/16 | 14/16 | 11/16 | 8.366% | 2.052 dB | 1.933 dB | 0.0071 |
| `conv-B` (T-076 baseline) | Allen–Berkley B | 15/16 | 15/16 | 13/16 | 17.280% | 1.722 dB | 2.594 dB | 0.0071 |
| **`F16-full`** | **T-076 conv A (full)** | **16/16** | **16/16** | 6/16 | **9.708%** | **1.389 dB** | 4.005 dB | **0.0280** |
| `F16-late` | T-076 conv A (late only) | 16/16 | 4/16 | 1/16 | 9.649% | 4.809 dB | 6.956 dB | 0.0271 |
| `F16-A` | Allen–Berkley A | 12/16 | 13/16 | 9/16 | 13.290% | 1.738 dB | 3.685 dB | 0.0257 |
| `F16-B` (transfer) | Allen–Berkley B | 14/16 | 11/16 | 9/16 | 23.748% | 1.801 dB | 2.465 dB | 0.0257 |
| `F8-full` | T-076 conv A (full) | 15/16 | 16/16 | 4/16 | 10.342% | 1.439 dB | 4.585 dB | 0.0295 |
| `F8-A` | Allen–Berkley A | 12/16 | 15/16 | 8/16 | 12.466% | 1.783 dB | 3.720 dB | 0.0323 |
| `F8-B` (transfer) | Allen–Berkley B | 14/16 | 10/16 | 7/16 | 23.160% | 1.872 dB | 2.624 dB | 0.0324 |
| `D64-full` (late fit + early) | T-076 conv A (full) | 15/16 | 16/16 | 11/16 | 10.199% | 1.470 dB | 2.717 dB | 0.0004 |
| `D256-full` (late fit + early) | T-076 conv A (full) | 14/16 | 15/16 | 9/16 | 14.742% | 1.710 dB | 2.585 dB | 0.0001 |

*Note on equal fitting budgets:* `D64-full` uses its late-only fit added to A's early reflections (15/16/11), where `diff16` (late-only `F16` + early) scores 13/10/7. `F16`'s decisive advantage over `D64`/`D256` is acoustic density and coloration, shown next.

**Coloration and diffusion diagnostics (48 kHz late tails, RMS-about-zero NED):**

| Model | Modal density (modes/Hz) | Overlap (125 / 1k / 4k Hz) | 1 kHz ripple SD / 5–95% span (dB) | NED L/R @ 50 ms | NED L/R @ 100 ms |
|---|---:|---|---:|---:|---:|
| T-076 `conv` (reference) | 2.36* | 3.24 / 6.65 / 9.16* | 5.5–5.8 / 17.3–18.4 | 1.03 / 0.99 | 1.03 / 0.97 |
| **`F16` (with 3 allpasses)** | **0.577** | **0.74 / 1.54 / 2.05** | **5.9–6.4 / 19.1–20.6** | **0.79 / 0.73** | **0.95 / 1.00** |
| `plain16` (no allpasses) | 0.577 | 0.73 / 1.54 / 2.05 | 5.9–6.4 / 19.1–20.6 | 0.07 / 0.05 | 0.46 / 0.46 |
| `F8` (with 3 allpasses) | 0.288 | 0.36 / 0.77 / 1.03 | 5.3–5.6 / 17.8–18.0 | 0.54 / 0.52 | 0.81 / 0.86 |
| `D64` (diagonal SSM) | 0.091 / 0.011 / 0.003 | **0.11 / 0.031 / 0.011** | **7.9 / 26.7–27.4** | 0.98 / 0.98 | 1.04 / 1.00 |
| `D256` (diagonal SSM) | 0.362 / 0.045 / 0.011 | **0.43 / 0.126 / 0.044** | **7.3–7.4 / 22.8–23.8** | 1.02 / 1.05 | 1.00 / 1.01 |

*\*For finite-length convolution, 2.36 bins/Hz is a Fourier resolution proxy from the 2.36 s IR duration, not resonant poles.*

**What the feasibility fit shows — and what stays open:**
- **`F16-full` meets T-079's feasibility gate** on Placement A's full convolution response (16/16 $T_{60} \le 10\%$, 16/16 Schroeder curve RMS $\le 1.5\text{ dB}$, $|\rho_{LR}| = 0.028$), with realistic spectral ripple and 100 ms echo density matching convolution.
- **Honest gaps to weigh before building:**
  1. **Narrow margin at 48 kHz:** worst $T_{60}$ error is 9.71% (0.29 percentage points inside 10%), while rate drift adds up to 3.66% at 192 kHz, so 16/16 is demonstrated at 48 kHz only.
  2. **Early-to-late balance ($C_{50}$) and Allen–Berkley transfer:** `F16-full` passes only 6/16 $C_{50}$ checks (worst 4.01 dB at left 125 Hz) and `F16-late` alone passes only 4/16 curve checks because the FDN's discrete onset buildup over 28–60 ms differs from T-076's smooth $\sin^2$-faded noise envelope. On the Allen–Berkley reference, `F16` scores 34/48 on both A and B (vs T-076 convolution's 41/48 on A, 43/48 on B). Per-line or band-split injection shaping (or a 4th diffuser stage) would likely narrow this gap if pursued.
  3. **No listening test yet:** `F16`'s 125 Hz overlap (0.74) is below 1 and needs a bass listening check before any product integration.

### 5. Cost estimate against T-017's convolver (desktop and Pi 3)

**Desktop measurements** (Ryzen 7 7800X3D, `rustc 1.100.1 -O` generic matching Cargo release, 48 kHz, 128-frame callbacks, 2.667 ms budget, 1,024 warm-up + 3,000 timed callbacks, zero allocations verified via global allocator counter; native `-C target-cpu=native` in parentheses; T-017 rows from [[t-078-room-in-the-products|T-078]]):

| Kernel | Mean (ns/sample) | P99.9 / Peak callback (ms) | Mutable state (KiB) | Pi 3 estimate* (mean / 128-frame block) |
|---|---:|---:|---:|---|
| T-017 Convolver `Full` (T-078, measured) | 112.6 | — / 0.060 | ~2,700 | **4,225 ns/s · 2.65–2.67 ms peak** (measured) |
| T-017 Convolver `−40 dB` (T-078, measured) | 97.3 | — / 0.056 | ~950 | **3,444 ns/s · 2.59–2.65 ms peak** (measured) |
| **`F16-S6` `f32`** (late only, 6 shelves/line + EQ + 3 AP) | **100.1** (91.0) | **0.0170 / 0.0188** (0.0160) | **112.8** | ~1,500–2,500 ns/s · **~0.19–0.32 ms** |
| `F16-S6` `f64` (late only) | 100.9 (88.7) | 0.0160 / 0.0161 | 225.4 | ~2,500–4,000 ns/s · ~0.32–0.51 ms |
| `F16-S5` `f32` (no low shelf; cost only) | 88.9 (82.0) | 0.0146 / 0.0182 | 112.7 | ~1,300–2,200 ns/s · ~0.17–0.28 ms |
| **`F8-S6` `f32`** (late only) | **53.5** (44.5) | **0.0093 / 0.0103** (0.0098) | **58.5** | ~800–1,300 ns/s · **~0.10–0.17 ms** |
| `early24` `f32` (24 sparse 1-pole taps, shared delay) | 25.0 (22.0) | 0.0054 / 0.0056 | 16.1 | ~380–620 ns/s · ~0.05–0.08 ms |
| `D64` `f32` (diagonal, excl. 5.25 KiB onset) | 80.0 (64.2) | 0.0126 / 0.0131 | 0.5 (+5.3) | ~1,130 ns/s (64 × 17.7 ns) · ~0.15 ms |
| `D256` `f32` (diagonal, excl. onset) | 317.6 (254.2) | 0.0437 / 0.0438 | 2.0 (+5.3) | ~4,530 ns/s · ~0.58 ms |
| `D2048` `f32` (diagonal, excl. onset) | 2,379.5 (2,053.4) | 0.3339 / 0.5162 | 16.0 (+5.3) | ~36,200 ns/s · ~4.6 ms |

*\*Pi 3 rows for SSM/FDN/early24 are **estimates, not device measurements**: derived from a conservative 15–25× desktop-to-Cortex-A53 scaling (anchored to T-055's measured 17.7 ns/resonator-sample for `f32` NEON and T-078's 37.5× convolver ratio, noting that FDN's 58–113 KiB state stays inside Pi 3's 512 KiB L2 cache and has no FFT spikes). Must be verified on the Pi 3 with `scripts/pi-clock-log.sh` before relying on them.*

**Key cost findings:**
1. **Flat callback time (the main Pi 3 win):** T-017's mean on Pi 3 is 3.4–4.2 µs/sample, but its FFT partition schedule pushes **peak callbacks to 2.59–2.67 ms** (nearly 100% of a 128-frame budget) even at −40 dB. An FDN executes identical work on every sample: on desktop its peak is **3.2× lower** than T-017 (`0.019 ms` vs `0.060 ms`), and on Pi 3 its peak is estimated **8–15× lower** (`~0.19–0.32 ms` for `F16-S6`, `~0.10–0.17 ms` for `F8-S6`).
2. **Cost is independent of $T_{60}$:** doubling $T_{60}$ from 2 s to 4 s doubles T-017's kernel memory and adds partitions, whereas the FDN's FLOPs and RAM do not change at all.
3. **Critical early-part caveat:** `F16-full` scored 16/16 using T-076's **62-image octave-wall early FIR** (15,699 frames at 48 kHz). Running a 15,699-tap `Convolver<2>` alongside the FDN would keep FFT bursts on the Pi 3 and give away the peak-callback advantage. `early24` (24 broadband/1-pole sparse taps, **25.0 ns/sample**, no FFTs) is a cheaper approximation whose acoustic score has not been measured yet — so an SSM room on the Pi 3 requires choosing between: (a) a sparse time-domain early stage (`early24` or T-077 broadband 2nd-order images, total estimated desktop ~125 ns/s / `0.024 ms` peak for `F16-S6 + early24`, or ~79 ns/s / `0.016 ms` for `F8-S6 + early24`), or (b) keeping the early FIR only on desktop.
4. **Production hygiene:** benchmark inputs were continuous non-zero signals; production Rust must prevent denormal slowdowns in decaying tails (e.g. tiny alternating DC offset or flush-to-zero / silence gating when tail energy falls below −120 dBFS).

### 6. Plugging into T-078's quality levels, plugin, and standalone

- **Opt-in only:** convolution remains the default everywhere until blinded listening (T-022 style) says otherwise.
- **Zero latency:** the plugin's `Room` (`crates/piano/src/dsp/room.rs`) already runs with zero reported latency by shifting T-076's kernel 24 samples earlier. The SSM path gets the exact same dry/wet alignment naturally by omitting the 24-sample MicModel offset from its mono pre-delay (pre-delay = `round(0.012 * fs)` instead of `24 + round(0.012 * fs)`).
- **Engine dispatch (`crates/piano/src/dsp/room.rs`):** replace `convolver: Convolver<2>` with a small internal enum `RoomCore { Convolution(Convolver<2>), Ssm(FdnRoom) }`, keeping the existing 20 ms linear switch ramp, smoothed wet level, `reset()`, and zero audio-thread allocations unchanged.
- **Sleep / activity (`is_active()`):** an IIR FDN has an infinite mathematical tail, so `Room` tracks a finite conservative tail countdown $N_\text{tail} = \lceil (\tau_\text{pre} + \tau_{\max} + 1.5 \max_b T_{60,b}) f_s \rceil$ (≈ −90 dB) plus an energy-floor check before silencing and resetting the FDN state, so the plugin still goes idle cleanly like T-078 D7.
- **Quality levels & UI:**
  - **Plugin:** *Room* (id 31) stays default Off; *Room level* (id 32) unchanged. If built, add an opt-in *Room engine* parameter (`Convolution` [default] / `SSM`) in the *Room* group (or standalone-only first, matching T-078 C3). Offline bounce (`Ultra`) keeps full convolution unless the user explicitly selects `SSM`.
  - **Standalone:** extend `--room off|on|full|60db|40db` with `--room ssm` (and `[room] tail = "ssm"` or `mode = "ssm"` in `settings.rs`). Default stays `Full` convolution on desktop and `Off` on `aarch64` until real Pi 3 timing and listening pass.
  - **Demos:** `cargo xtask render-demos` keeps T-076 full convolution as the reference room; add an opt-in A/B render (`data/t079/`) of the ballad excerpt comparing `conv` vs `F16-S6` before promoting anything.

### 7. Decisions

> [!note] Outcome (2026-12-17)
> The maintainer listened to `data/t079/` ("did not hear anything that sounds off") and asked for the next item. Built as **D1(b)**, with the recommended options for the rest: **D2(a)** `F16-S6`, **D3(a)** `early24`, **D4(a)** 0.58 s total delay, **D5(a)** `f32` (except the mono EQ, §9), **D6(a)** standalone first. The table keeps the proposals as they were written.


| | Question | Options | Proposal |
|---|---|---|---|
| **D1** | Proceed to implementation now, or listen + Pi-3 bench first? | (a) **Done (2026-12-17):** rendered A/B listening pack (`data/t079/`) and measured `F16-S6`/`F16-S6-long`/`F8-S6` + `early24` on the Pi 3 (§8); (b) Implement Rust `FdnRoom` next; (c) Shelve SSM reverb and keep T-017 convolution only | **Waiting on maintainer listening (`data/t079/`):** Pi 3 peak is **6–16× lower** than T-017 (`0.16–0.42 ms` vs `2.65–2.67 ms`), but `early24` has a −3.7 dB 125 Hz dip and C50 remains 4–6/16 |
| **D2** | Late-tail SSM architecture | (a) **Passive `F16-S6` FDN** (16 coprime lines, 6 first-order shelves/line, FWHT, 3 serial allpasses, 7-section mono EQ); (b) `F8-S6` FDN (0.29 s, 59 KiB, 571 ns/s on Pi 3); (c) Complex diagonal SSM | **(a)** for quality (`F16-S6` `f32` is already only `1,025–1,036 ns/s` / `0.16–0.27 ms` peak on Pi 3); **(b)** cuts FDN cost nearly in half (`571 ns/s`) at 0.38 bass overlap — judge both in `data/t079/` |
| **D3** | Early reflections in SSM mode | (a) **Sparse time-domain early reflections** (`early24`, 24 stereo 1-pole-shelf taps, zero FFTs); (b) Keep T-076's 15,699-tap octave-wall early FIR in `Convolver<2>` | **Check `data/t079/` D3 pairs:** `early24` keeps Pi 3 peak flat (`0.34–0.42 ms` combined) but costs `1,239 ns/s` on Pi 3 (more than `F16` itself!), drops 125 Hz energy by −2.1/−2.9 dB (missing crossover phase), and linear interpolation rolls off −1.4/−1.6 dB at 8 kHz @ 48 kHz |
| **D4** | Bass modal density | (a) **Keep 0.58 s total delay** (114.3 KiB `f32`, 125 Hz overlap 0.78); (b) **Extend to 0.95 s total delay** (184.8 KiB `f32`, 125 Hz overlap 1.22, < 1% slower on Pi 3) | **Check `data/t079/` D4 bass pairs:** 0.95 s is virtually free on Pi 3 (`+8 ns/s`), raises 125 Hz overlap to 1.22, but slows 100 ms NED (`0.60/0.73` vs `0.97/0.99`) and drops complete-response T60/curve passes (`12/11` vs `15/16`) |
| **D5** | Sample precision in Rust | (a) **Pure `f32` delay lines and `f32` filters** (114.3 KiB, 4-wide NEON on Pi 3); (b) `f32` delay lines with `f64` filter state; (c) full `f64` (228.2 KiB) | **Settled → (a) pure `f32`:** **1.69× faster** than `f32/f64` on Pi 3 (`1,031` vs `1,738 ns/s`), with worst octave ΔT60 parity = **`0.0012–0.0039%`** (250× under the 1% bar) and tail error RMS `4.6e-11` (−207 dBFS) |
| **D6** | Where to expose SSM first | (a) **Standalone opt-in (`--room ssm`) first**, then plugin *Room engine* parameter after listening approves; (b) Plugin + standalone together | **(a)**, matching T-078 C3 (keeps the CLAP/VST3 parameter table clean until listening approves) |

---

## Reviews of the feasibility study (2026-12-16)

- **GLM-5.3 (vibe, partial before monthly cap):** Independently re-ran `julia -t 8 --project=training training/scripts/t079_ssm_feasibility.jl` (exit 0), confirming clean `include("t076_room.jl")` without side effects, bit-identical AD/loop/drift/coloration outputs, and reproducing `F16-full` 16/16 T60 & 16/16 curve RMS while flagging minor numeric drift on the `normalized=true` fits.
- **Claude Opus (`claude -p`, read-only audit + in-memory Julia probes):** 10 findings (4 defects, 6 notes), all triaged:
  - **F1 (defect, high) & F2 (defect, low):** captured `err` variable in `fit79` caused a data race across `Threads.@threads` Jacobian columns and overwrote `err` during the AD check → **fixed** with `local err` and distinct `ad_err`. Repeat fits are now bitwise deterministic, AD relative L2 error dropped from `1.02e-6` to `1.60e-8`, and race-free `F16-full` improved slightly to 9.708% / 1.389 dB (16/16 on both).
  - **F4 (defect, medium):** N=8 stereo masks had `L·b = R·b = -4`, creating a second-pass correlation term that raised `F8` $|\rho_{LR}|$ to 0.148 → **fixed** with pairwise-orthogonal `0x000f`/`0x0033` masks (`F8` $|\rho_{LR}|$ dropped to 0.0295, `F8-full` rose to 15/16 T60, 16/16 curve RMS, and 1 kHz ripple SD dropped to 5.3–5.6 dB). Algebraic condition recorded in §3.
  - **F5 (defect, low):** NED threshold used std about window mean against uncentred `abs.(w)` → **fixed** to standard RMS-about-zero `sqrt(mean(abs2, w))`.
  - **F6 (note):** `F16-full` lacked its own rate-drift sweep → **added** `full-drift` to the script (max 3.66% at 192 kHz, recorded in §4).
  - **F10 (note):** EQ peaks lacked the `0.45 fs` Nyquist guard → **added** to `section`.
  - **F3, F7, F8, F9 (notes):** AD scope, equal-budget `D64-full` vs `diff16` comparison, `early24` vs 62-image early FIR distinction, and denormal/onset-buffer benchmark caveats → all documented explicitly in §§4–5 above.
  - **Verified clean by Opus:** bilinear shelf passivity & pole radii across 8–192 kHz, Hadamard scaling, allpass & external EQ stability, unmodified T-076 `score`/latency/distance scaling, coloration formulas, and Rust benchmark completeness (`black_box`, zero-alloc counter, state KiB).

---

## 8. D1(a) Listening Pack, Real Pi 3 Measurements, and D3/D4/D5 Verification (2026-12-17)

Reproducible via `training/scripts/t079_d1a_eval.jl` (`fit-and-render`, `check-rust-ir`) and `spikes/modal-bench/src/t079_fdn.rs` + `t079_fdn_bench.rs` (parameters & golden checkpoints embedded in `spikes/modal-bench/data/t079-params.txt`).

### Acoustic comparison: D3 (`early24`) and D4 (0.95 s long delay)

`early24` implements T-076's 24 physical 1st+2nd-order image sources (`model_image_geometry(..., third_order=false)`) on one shared circular delay buffer with linear fractional interpolation and 24 passive 1st-order bilinear high-shelves fitted to the 8-band octave wall gains. `F16-S6-long` extends the 16 delay targets to `16–103 ms` (45,721 samples = `0.953 s` at 48 kHz, keeping the 16 ms shortest line for identical onset alignment). Scores against T-076 `conv A` (full, 48 kHz; unmodified T-076 `score`):

| Configuration | T60 | Curve | C50 | Worst T60 % | Worst curve dB | Worst C50 dB | 125 Hz energy L/R (dB) | 125 Hz overlap | NED @ 100 ms L/R | Late $|\rho_{LR}|$ |
|---|---:|---:|---:|---:|---:|---:|---|---:|---|---:|
| `conv` (T-076 reference) | 16/16 | 16/16 | 16/16 | 0.00 | 0.00 | 0.00 | 0.00 / 0.00 | 3.24 | 1.03 / 0.97 | 0.007 |
| `F16-t076early` (0.58 s) | **16/16** | **16/16** | 6/16 | **9.71** | **1.39** | 4.01 | −1.92 / −1.29 | 0.77 | 0.99 / 0.97 | 0.028 |
| `F16-early24` (0.58 s) | **15/16** | **16/16** | 6/16 | **10.16** | **1.46** | 4.74 | **−3.84 / −3.68** | 0.78 | 1.00 / 0.99 | 0.030 |
| `F16long-t076early` (0.95 s) | 14/16 | 16/16 | 3/16 | 10.53 | 1.49 | 5.11 | −2.18 / −1.59 | **1.21** | 0.60 / 0.74 | 0.021 |
| `F16long-early24` (0.95 s) | 12/16 | 11/16 | 4/16 | 12.46 | 1.59 | 5.20 | −4.49 / −4.12 | **1.22** | 0.60 / 0.73 | 0.019 |
| `F8-early24` (0.29 s) | **15/16** | **16/16** | 4/16 | 10.43 | 1.46 | **3.28** | −3.25 / −3.73 | 0.38 | 0.80 / 0.88 | 0.030 |

**Key acoustic findings from D1(a):**
- **D3 (`early24`) 125 Hz interference dip & 8 kHz rolloff:** `early24` alone is −2.1/−2.9 dB below T-076's early FIR at 125 Hz (because it lacks the LR4 crossover phase rotation that shifts early/direct interference) and −1.6/−1.4 dB at 8 kHz @ 48 kHz due to linear fractional interpolation (rate-dependent; bands 63 Hz–4 kHz stay within 0.30 dB across 44.1–192 kHz). Testing a strong band-energy penalty in the late FDN fit fixed 125 Hz to ±0.9 dB but tilted the early-to-late Schroeder curve from 16/16 (1.46 dB) down to 4/16 (3.05 dB) — confirming the deficit lives in the early stage, not the late EQ.
- **D4 (0.95 s delay):** raises 125 Hz modal overlap from `0.78` to `1.22` (> 1.1 target), but slows 100 ms echo buildup (`NED 0.60/0.73` vs `0.99/0.99`) and drops complete-response T60/curve passes (`12/11` vs `15/16`). Listening to `data/t079/pairs_equal_direct/bass_check_f16_058s_vs_f16_095s.wav` settles whether bass ringing matters in practice.
- **Passivity:** all 20 Julia loop sweeps across 44.1–192 kHz passed (`peak <= bound < 1`, max loop magnitude `0.948`), and Rust unit tests verify passivity, Nyquist guards, stereo mask orthogonality, and exact 24-sample zero-latency shift.

### Real Raspberry Pi 3 and desktop measurements (supersedes §5 Pi 3 estimates)

Pi 3 Model B Rev 1.2, 6.18.65 **stock kernel, core 3 not isolated** (`taskset -c 3`; corrected 2026-12-17, this said "RT, isolated core 3", but the Pi had been running the stock kernel since 2026-12-15), `performance` governor, 48 kHz, 128-frame callbacks (2.667 ms budget), 1,024 warm-up + 3,000 timed callbacks, zero heap allocations verified by a counting `GlobalAlloc`. Three consecutive release runs with 2-second under-load clock sampling (`spikes/modal-bench/results/2026-12-17-pi3-t079-{1,2,3}-{clock.log,output.md}`): every sample 1.200 GHz (`min_clock=1200000000`), max 49.9 °C, `throttled=0x0`. Desktop: Ryzen 7 7800X3D, release.

| Case | State (KiB) | Desktop mean (ns/s) | Desktop peak (ms) | Pi 3 mean (ns/s, 3 runs) | Pi 3 p99.9 (ms, 3 runs) | Pi 3 peak (ms, 3 runs) |
|---|---:|---:|---:|---|---|---|
| T-017 Convolver `Full` (T-078) | ~2,700 | 112.6 | 0.060 | 4,215–4,235 | 2.620–2.637 | **2.653–2.671** |
| T-017 Convolver `−40 dB` (T-078) | ~950 | 97.3 | 0.056 | 3,434–3,453 | 2.586–2.629 | **2.593–2.653** |
| **`F16-S6` `f32` (0.58 s, late)** | **114.3** | 71.6 | 0.018 | **1,024.9–1,036.2** | **0.149–0.169** | **0.164–0.266** |
| `F16-S6` `f32/f64` (0.58 s, late) | 116.1 | 64.9 | 0.156 | 1,735.9–1,739.3 | 0.236–0.239 | 0.335–0.830 |
| `F16-S6` `f64` (0.58 s, late) | 228.2 | 62.0 | 0.013 | 1,686.5–1,692.3 | 0.307–0.321 | 0.323–0.331 |
| **`F16-S6-long` `f32` (0.95 s, late)** | **184.8** | 71.6 | 0.026 | **1,032.8–1,044.1** | **0.159–0.211** | **0.232–0.258** |
| **`F8-S6` `f32` (0.29 s, late)** | **59.3** | 28.4 | 0.005 | **570.4–573.8** | **0.085–0.098** | **0.091–0.131** |
| `early24` `f32` (24 stereo 1-pole) | 17.5 | 70.8 | 0.013 | 1,238.2–1,240.8 | 0.171–0.172 | 0.196–0.258 |
| **`F16-S6 + early24` `f32` (complete)** | **131.9** | 137.4 | 0.023 | **2,401.4–2,410.2** | **0.322–0.336** | **0.344–0.419** |
| `F16-S6 + early24` `f32/f64` | 133.6 | 123.7 | 0.022 | 3,154.8–3,165.5 | 0.421–0.442 | 0.445–0.526 |
| `F16-S6-long + early24` `f32` | 202.4 | 133.6 | 0.025 | 2,414.7–2,422.6 | 0.386–0.393 | 0.406–0.454 |
| `F8-S6 + early24` `f32` | 76.8 | 87.2 | 0.030 | 1,943.5–1,948.5 | 0.264–0.307 | 0.301–0.355 |
| `F16-S6 + early24` `f32` (23.5 s subnormal, FTZ on) | 131.9 | 133.7 | 0.021 | 2,401.2–2,410.3 | 0.323–0.348 | 0.387–0.431 |
| `F16-S6 + early24` `f32` (23.5 s subnormal, FTZ off) | 131.9 | 152.4 | 0.026 | 2,407.5–2,416.5 | **0.387–0.389** | 0.392–0.426 |

**Key Pi 3 findings:**
1. **Late FDN beats the §5 estimate:** `F16-S6` `f32` runs at **1,025–1,036 ns/s** (peak **0.16–0.27 ms**, **10–16× lower peak** than T-017 `Full`), and extending delay RAM from 114 to 185 KiB (`F16-S6-long`) costs `< 1%` (+8 ns/s), staying inside Pi 3's 512 KiB L2.
2. **D5 settled decisively for pure `f32`:** even though `f32/f64` was slightly faster on Ryzen 7800X3D, on Cortex-A53 pure `f32` is **1.69× faster** than `f32/f64` (`1,031` vs `1,738 ns/s`) thanks to 4-wide NEON.
3. **`early24` is the current bottleneck on Pi 3:** 48 stereo linear-interpolated 1-pole-shelf taps cost **1,239 ns/s** (above §5's 380–620 ns/s guess and more than `F16` itself). Combined `F16-S6 + early24` still achieves a **0.32–0.34 ms p99.9 / 0.34–0.42 ms peak** (**6.4–7.7× lower peak** than T-017 `Full`), and if built, `early24` could be slimmed down (e.g. shared wall-damped delay lines or 1st-order taps).
4. **FTZ is verified effective:** advancing 23.5 s into the subnormal tail (`< 1.2e-38`) shows a +14% mean slowdown on desktop and +18–20% p99.9 spike on Pi 3 (`0.388 ms` vs `0.323 ms`) without FTZ; enabling `ftz::enable()` eliminates it completely and flushes the 26 s tail to exact `0.0`.

### D5 Rust↔Julia precision parity (48 kHz, 115,200 frames, 8 octaves × 2 channels)

| Rust case | Max abs err | RMS err | Tail sig RMS (2.0–2.35 s) | Tail err RMS (2.0–2.35 s) | Worst octave ΔT60 % |
|---|---:|---:|---:|---:|---:|
| `f16_f32` | 7.61e−7 | 5.36e−8 | 8.04e−7 | **4.59e−11** | **0.00121%** |
| `f16_mixed` | 3.07e−8 | 1.94e−10 | 8.04e−7 | 6.68e−14 | 5.28e−7% |
| `f16_f64` | 8.33e−17 | 5.72e−18 | 8.04e−7 | 1.29e−19 | 9.08e−12% |
| `f16long_f32` | 9.10e−7 | 7.19e−8 | 9.44e−7 | 1.56e−10 | **0.00394%** |
| `f8_f32` | 5.20e−7 | 4.20e−8 | 9.11e−7 | 5.57e−11 | 0.00063% |
| `early24_f32` | 3.07e−8 | 1.63e−10 | 2.10e−44 | 2.10e−44 | 4.98e−6% |
| `early24_f64` | 8.33e−17 | 4.20e−19 | 0 | 0 | 1.34e−10% |

All 7 cases pass D5's `< 1%` T60 parity bar by > 250×; `f64` matches Julia to machine epsilon (`8.3e-17`) and `f32` matches bit-identically across x86_64 and aarch64.

### Listening pack (`data/t079/`, local gitignored)

Rendered at 48 kHz 24-bit stereo across 3 dry pieces (`ballad`, `test_velocity_register`, and custom 15.5 s `bass_check` with isolated A0/C1/F#1/C2/G2 + sustained low C1–G1–C2–E2 chord) × 5 variants (`conv`, `f16_t076early`, `f16_early24`, `f16long_early24`, `f8_early24`):
- `data/t079/pairs/`: RMS-matched sequential A/B pairs (600 ms gap; see `data/t079/README.md` for exact RMS, peaks, and direct-level offsets — note that RMS matching boosts dry piano by +3.6 to +4.9 dB on `bass_check` because SSM wet bass is quieter).
- `data/t079/pairs_equal_direct/`: **recommended for D3/D4 bass listening** — one shared gain across all variants per piece (identical dry piano level in A and B, capped at −1 dBFS): `bass_check_conv_vs_*`, `bass_check_f16_058s_vs_f16_095s.wav`, and `ballad_*`.

### Review of D1(a) (2026-12-17)

- **Claude Opus (`claude -p`, read-only audit + live Julia probes):** 0 high, 3 medium, 4 low findings — all 7 confirmed and addressed:
  - **M1:** original 8 s decay bench didn't reach `f32` subnormals (~23.5 s) and lacked a no-FTZ control → **fixed** with 8,800 untimed blocks (~23.5 s) + `subnormal_ftz` vs `subnormal_noftz` control, re-measured on desktop and Pi 3.
  - **M2:** 125 Hz band-energy deficit (−3.3 to −4.5 dB on `early24` variants) wasn't printed → **fixed** by reporting `band-energy-db` per variant; tested balanced fit and recorded the early-vs-late curve trade-off above.
  - **M3:** RMS matching jumped dry piano level up to +4.9 dB on `bass_check` → **fixed** by logging exact `direct_offset_dB` in `README.md` and adding `pairs_equal_direct/` with common gain.
  - **L1–L4:** strengthened `decay_with_ftz` to assert exact `0.0` + no subnormals (L1); separated `tail_sig_rms` and `tail_err_rms` (L2); added `early24` rate sweep and documented the 8 kHz linear-interp rolloff (L3); added direct `nyquist_guards_bypass_above_limit` unit test (L4); re-ran Pi 3 with 2-second under-load clock sampling.
  - **Verified clean by Opus:** Julia↔Rust parity (`f64` within `1e-16`, worst D5 ΔT60 `0.0039%`), Placement B scaling, 24-sample gauge, pole/loop passivity at all 4 rates, stereo masks, RMS/ceiling math, A/B pair alignment, allocation counter, `black_box`, and 3-run Pi consistency.

---

## 9. D1(b) The production room (2026-12-17)

`instruments_dsp::room::SsmRoom` (`crates/dsp/src/room/ssm.rs`) is `F16-S6` plus `early24`, with its 15 parameters and 24 taps in `crates/dsp/data/room-t079.txt`. The standalone selects it with `--room ssm`, or `tail = "ssm"` in `[room]` ([[t-026-standalone-app|T-026]]); plugin and web remote with *Room engine* (§10). Defaults are unchanged.

- **Piano room** (`crates/piano/src/dsp/room.rs`): holds the convolver and the `SsmRoom` (§10). Switch ramp and level smoothing are shared.
- **Going idle:** the room counts down `tail_samples()` (148,729 samples = 3.1 s at 48 kHz, from the slowest loop decay). It then stays active until the wet output has been at or below 1e-6 (−120 dBFS) for 60 ms, longer than the longest delay line, and clears its state. An idle room skips the processing.
- **Deviation from D5:** the seven mono EQ sections run in `f64`. In `f32` their poles near z = 1 raise the rounding noise to about −73 dB at 192 kHz (−92 dB at 48 kHz). The delay lines, loop filters and early taps stay `f32`.
- **Sample rates:** 8 to 768 kHz; others are rejected.

**Desktop measurement** (`room_cost`, release, Ryzen 7 7800X3D, 48 kHz, 128 frames, one run):

| Room | Mean | p99.9 | Peak | Engine (Medium, passage) p99.9 / peak |
|---|---:|---:|---:|---|
| off | — | — | — | 0.167 / 0.455 ms |
| `full` | 116.9 ns/sample | 0.059 ms | 0.062 ms | 0.188 / 0.467 ms |
| `60db` | 108.7 ns/sample | 0.059 ms | 0.063 ms | 0.186 / 0.453 ms |
| `40db` | 101.8 ns/sample | 0.060 ms | 0.061 ms | 0.182 / 0.441 ms |
| **`ssm`** | **122.2 ns/sample** | **0.021 ms** | **0.022 ms** | 0.183 / 0.441 ms |

On the desktop the SSM room costs slightly more on average than the convolution, but its peak is 2.8 times lower. On the Pi 3 it wins on both (§10).

**Review** (Claude Opus, read-only, of Codex's implementation): 0 critical or major, 4 minor findings, all addressed:

1. `f32` EQ precision at high rates → `f64` EQ, `eq_keeps_f64_precision_at_high_sample_rates`.
2. The energy floor could trigger on one quiet sample, so the result depended on the block size → the 60 ms hold, `ssm_energy_floor_does_not_reset_on_single_sample_zero_crossing`.
3. The golden test did not constrain the late tail → tighter and relative tolerances, and a tail RMS check.
4. No allocation checks on the SSM path → `assert_no_alloc` in the DSP, room and engine tests.

The acoustic gaps of §8 remain: 125 Hz energy −3.8 dB, C50 6/16.

## 10. Pi 3 timing and the plugin parameter (2026-12-17)

### Pi 3

`room_cost` from `f1b114f`, cross-built with `cargo-zigbuild`. Pi 3 Model B Rev 1.2, 6.18.65 stock kernel, core 3 pinned but not isolated, `performance` governor, 48 kHz, 128 frames (budget 2.667 ms), single-thread engine at Medium playing the dense passage. Three consecutive valid runs: 1.2 GHz throughout, at most 54.8 °C, no throttling. Raw output: `spikes/modal-bench/results/2026-12-17-pi3-room-ssm-{1,2,3}-{clock.log,output.md}`.

| Room | Room mean (ns/sample) | Room p99.9 (ms) | Room peak (ms) | Engine p99.9 (ms) | Engine peak (ms) |
|---|---|---|---|---|---|
| off | — | — | — | 3.970–4.052 | 9.898–10.438 |
| `full` | 4172.6–4199.9 | 2.614–2.635 | 2.625–2.713 | 4.922–4.964 | 9.786–9.875 |
| `60db` | 3700.3–3733.8 | 2.499–2.598 | 2.559–2.719 | 4.807–4.864 | 9.819–9.848 |
| `40db` | 3373.3–3389.5 | 2.568–2.592 | 2.580–2.629 | 4.783–4.884 | 9.511–9.599 |
| **`ssm`** | **2410.6–2422.1** | **0.323–0.402** | **0.397–0.443** | **4.353–4.418** | 9.884–10.032 |

- The SSM room takes about 12 % of a 128-frame callback on average and 17 % at its peak. Every convolution tail peaks at about a whole callback.
- The `f64` EQ costs under 1 % against the spike's 2401–2410 ns/sample.
- **The piano decides, not the room:** at Medium on one thread it misses the deadline in this passage with the room off. So this measurement cannot justify a room by default on `aarch64`, and the default stays off. `--room on` there still means the −40 dB convolution; `--room ssm` is the cheaper choice.
- Not measured: live audio at the Pi's own defaults (Low, 3 threads, 192 frames).

### *Room engine* in the plugin

- **Parameter:** id 33, *Convolution* (default) or *SSM*, automatable. Old projects and presets load as *Convolution*. It sits under *Quality* on the Edit tab, because the Play tab is full at the default window size; *Room* and *Room level* stay on Play. It is greyed out while the room is off.
- **Switching** is live. Both engines are built at activation. A change moves the mono input from one to the other over 20 ms, so the old reverb rings out and the new one builds up without a click. Until the old tail ends, both engines run. A choice made while the room is off applies at once when it is switched on.
- **Standalone:** an explicit tail (`--room full|60db|40db|ssm` or `[room] tail`) also sets *Room engine*, over a preset. `on` and `off` leave it alone.
- **Rates:** the room needs a rate above 11.3 kHz, also with `--room ssm`, because the convolution is always built.

**Review** (Codex): 4 findings. A reset, or a host that stops calling while nothing rings, left the switch half done, so the next note fed both engines: two findings, fixed, `reset_and_silence_complete_the_engine_change`. Accepted unchanged: the rate limit above, and the sample at which a tail below −120 dBFS is cut depends on the block size by up to 63 samples.
