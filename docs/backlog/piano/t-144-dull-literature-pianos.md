---
title: "T-144 — The literature pianos sound dull: string-to-bridge coupling flat over the partials"
---
# T-144 — The literature pianos sound dull: string-to-bridge coupling flat over the partials

**Status:** in progress (2027-01-01, stiffness-only candidate rejected) · **Scope:** julia, piano · **Depends on:** [[t-116-literature-pianos-acoustics-and-coupling-fixes|T-116]] (done)

**Read for that:** [[t096-literature-pianos|T-096 evaluation]], [[t061-validation|T-061 validation]], [[t-126-bridge-and-radiation-per-key|T-126]], `training/src/piano/LiteraturePiano.jl` (`bridge_gamma`, `make_key`, `intrinsic_rate`).

**Why (maintainer, listening 2026-12-23):** the newer pianos all sound somewhat dull (*dumpf*); the fitted `salamander-c5` sounds most like a piano; something is wrong in those built from physical data.

## Measured (2026-12-23)

`instruments-demos eval-notes`, Ultra, 48 kHz, keys 28, 36, 48, 60, 72, 84, 96, velocity 80. Each band's share of the note's energy, in dB relative to `salamander-c5`, mean over the keys. The reference is the fitted model, not the recordings.

| Model | 0–0.1 s: 1–2 kHz | 2–4 kHz | 4–8 kHz | 0.1–1 s: 1–2 kHz | 2–4 kHz | 4–8 kHz |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `salamander-c5-physical` | 0.0 | −1.3 | +3.4 | +1.0 | −2.1 | +2.7 |
| `salamander-c5-literature` | −4.5 | −8.6 | −4.6 | −6.6 | −9.5 | −3.7 |
| `german-classical-piano-1` | −5.1 | −6.4 | −5.0 | −7.8 | −14.8 | −20.2 |
| `japanese-jazz-piano-1` | −5.1 | −3.7 | −1.2 | −8.6 | −12.2 | −16.0 |
| `parlour-grand-piano-1` | −10.4 | −9.1 | −3.3 | −14.4 | −18.4 | −21.8 |
| `studio-upright-piano-1` | −10.0 | −11.8 | −6.6 | −14.9 | −21.3 | −24.3 |

**Which parameters.** Groups of `salamander-c5-literature` replaced by those of `salamander-c5-physical` (scratch copies):

| Replaced | 0–0.1 s: 2–4 kHz | 0.1–1 s: 2–4 kHz |
| --- | ---: | ---: |
| nothing | −8.6 | −9.5 |
| hammer (mass, felt, width) | −10.9 | −12.1 |
| string loss (`sigma_int`, `sigma_damped`) | −8.4 | −7.1 |
| soundboard | −5.2 | −8.9 |
| `bridge_gamma` and `modal_mass_kg` | −2.2 | −5.9 |
| these two and the string loss | −2.0 | −3.7 |
| these two and the soundboard | −1.4 | −5.0 |

- **Main cause in the hybrid: coupling and modal mass.** The median fitted `bridge_gamma` rises with frequency (5.5 at 250–500 Hz, 21 at 4–8 kHz). The literature formula $\sqrt{2T/L}$ is the same for all partials of a string (medians 20–32), so relative to the fit it favours the low partials.
- **Second, in the sustain: string loss.** Median `sigma_int` at 2–4 kHz is 4.1 /s in the hybrid and 3.2–6.1 /s in the four designs, against 0.74 /s fitted.
- **Not the hammer:** the fitted one makes the hybrid duller.

**Not established:** the swaps were done on the hybrid only. The four designs share both formulas but have their own boards, and lose more in the sustain. `salamander-c5-physical` has nearly the right balance in these bands, so if it sounds wrong too, the reason is another one ([[t-126-bridge-and-radiation-per-key|T-126]] is the candidate).

## What

1. Repeat the comparison against the recordings, and the swaps on the four designs.
2. Derive the coupling's dependence on the partial (bridge impedance, string stiffness and termination) from the literature, and check the loss law against measured decay times. Do not copy the fitted values: they are the independent check.
3. Regenerate the five models, with T-116's dead-spot and passivity tests.

**Done when:** the 1–8 kHz balance is within a bound agreed before the fit, on keys not used to choose anything; T-116's tests hold; the maintainer's blind comparison no longer calls them dull.

## Recording comparison and rejected candidate, 2027-01-01

**Decision.** Keep the five shipping models. The stiffness correction alone fails on every design. On the five development keys, replacing coupling and mass alone leaves the four MIT designs 5.36–12.72 dB below the recorded 2–4 kHz sustain share. A weaker share can also mean stronger bass. Investigate loss and radiation separately. Under [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]] the recordings and fitted swaps are validation only. The hybrid remains CC BY 4.0. No recording-derived values enter the MIT generator.

**Protocol.** At commit `ed7c08f`, Rust `instruments-demos eval-notes`, Ultra, stereo 48 kHz, MIDI velocity 80, held 1.3 s. Compare with [Alexander Holm's Salamander Grand Piano V3](https://sfzinstruments.github.io/pianos/salamander/) ([CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)), layer v10 (midpoint 76.5). Align each note independently at 1% of its stereo absolute peak. Apply a Hann window separately to 0–0.1 and 0.1–1 s. Sum squared FFT magnitudes over channels with one-sided power weights. Divide each half-open octave band by full-spectrum power, subtract recording dB from model dB, then average the differences over keys. This emphasizes the middle of each window. Very quiet bands are sensitive to background noise.

**Development.** MIDI 36, 48, 72, 84, 96. See `training/results/salamander/t144_development.csv` for all 260 per-key rows, including the two fitted controls. The following entries are 2–4 kHz attack / sustain bias in dB. Each column starts from the original design and replaces only the named group from `salamander-c5-physical`.

| Design | Original | Hammer | Loss | Board | Coupling + mass | Coupling + mass + loss |
|---|---:|---:|---:|---:|---:|---:|
| german-classical-piano-1 | -4.78 / -9.06 | -4.52 / -8.66 | -4.33 / -4.31 | -6.05 / -9.03 | -1.08 / -8.18 | -0.67 / -3.89 |
| japanese-jazz-piano-1 | -2.01 / -6.37 | -3.84 / -7.67 | -1.57 / -2.24 | -4.20 / -8.97 | 2.04 / -5.36 | 2.47 / -1.56 |
| parlour-grand-piano-1 | -7.76 / -13.08 | -8.63 / -13.79 | -7.08 / -6.48 | -6.47 / -10.99 | -2.33 / -10.82 | -1.84 / -5.30 |
| salamander-c5-literature | -9.50 / -8.07 | -11.69 / -10.46 | -9.30 / -6.00 | -5.18 / -6.57 | -4.28 / -5.74 | -4.15 / -3.56 |
| studio-upright-piano-1 | -10.20 / -14.08 | -11.53 / -15.19 | -9.23 / -6.08 | -7.23 / -12.90 | -3.94 / -12.72 | -3.10 / -5.66 |

Hammer replaces hammer mass, felt coefficients and width. The separate `mass` swap changes string modal mass only. Board replaces the modal arrays, coupled count, direct gains and bridge admittance floor. Loss replaces both sigmas. Partial swaps use matching string, polarisation and partial indices where both are active, keeping unmatched modes. The CSV separates gamma and mass and includes the combined board swap. The `stiff` development rows change only gamma in the existing tensor files. These are sensitivity tests with different donor geometry.

**Decay check.** For nine contiguous 100 ms Hann windows from 0.1 to 1 s, fit log absolute band power against seconds and multiply the slope by −½ to estimate amplitude decay in s⁻¹. CSV entries give model minus recording. The recordings average 2.51 s⁻¹ at 2–4 kHz. The four MIT designs exceed this by 0.50–1.33 s⁻¹, the hybrid by 2.88 s⁻¹. With donor loss the MIT differences are −0.33 to −0.10 s⁻¹. Beating, radiation, bridge losses and noise all affect these slopes. Individual string loss still needs checking against isolated partial measurements.

**Derivation.** For the [stiff string equation](https://www.acoustics.ed.ac.uk/wp-content/uploads/AMT_MSc_FinalProjects/2012__Teng__AMT_MSc_FinalProject_PianoSynthesis.pdf#page=10) with pinned ends, let $k=nπ/L$, linear density $ρ$, modal mass $m=ρL/2$, and $ω²=k²(T+EI k²)/ρ$. Integrating the spatial operator gives end shear $T u_x-EI u_{xxx}$. For a sinusoidal mode the magnitude per energy-normalised displacement is

$$γ_n= \frac{k(T+EI k^2)}{\omega\sqrt m}=\sqrt{2T/L}\sqrt{1+B n^2},\qquad B=π² EI/(TL²).$$

This retains the engine's sign convention. For weak coupling to a passive bridge the single-mode amplitude loss is $γ_n² Re(1/Z_b(ω))/2$ in s⁻¹. The existing bridge already supplies the admittance. The discrete integrator's prewarping factor is separate. This approximation neglects rotational restraint and spatial variation of the bridge. See [Elie et al. (2022), §§2–3](https://www.pure.ed.ac.uk/ws/portalfiles/portal/375600405/aacus210096.pdf) for a more detailed termination model.

**Held-out test.** Before evaluating the candidate, set the limit at 3 dB absolute signed mean bias in each band and each window for each model, as delegated by the maintainer. MIDI 30, 42, 54, 66, 78, 90 have direct recordings. This single pitch class is held out for T-144 only. No fit. In Julia replace the scalar in `LiteraturePiano.make_key` with `gamma_v=[bridge_gamma(g.tension,g.length_m)*sqrt(1+g.B*j^2) for j in 1:n]`, then call `T096.export_model` for each design with a scratch output directory. Pass that directory (one subdirectory per design) to `julia --project=training training/scripts/t144_bands.jl data/t144/candidate` in the original checkout. The script prints design, variant, six biases and pass/fail using unrounded means. Each cell below gives original → regenerated bias in dB.

| Design | Attack 1–2 | 2–4 | 4–8 | Sustain 1–2 | 2–4 | 4–8 kHz |
|---|---:|---:|---:|---:|---:|---:|
| german-classical-piano-1 | -7.61 → -7.54 | -9.47 → -9.27 | -1.03 → -0.83 | -11.81 → -11.79 | -17.67 → -17.53 | -16.74 → -16.63 |
| japanese-jazz-piano-1 | -7.06 → -6.99 | -6.84 → -6.64 | 0.30 → 0.51 | -10.77 → -10.76 | -13.89 → -13.77 | -17.77 → -17.70 |
| parlour-grand-piano-1 | -10.25 → -10.16 | -7.95 → -7.71 | -1.81 → -1.60 | -14.44 → -14.44 | -16.42 → -16.27 | -20.31 → -20.18 |
| salamander-c5-literature | -6.95 → -6.92 | -7.03 → -6.95 | -0.52 → -0.39 | -8.00 → -8.01 | -6.73 → -6.71 | 2.20 → 2.24 |
| studio-upright-piano-1 | -6.92 → -6.79 | -6.24 → -5.88 | -0.19 → 0.06 | -12.26 → -12.25 | -13.78 → -13.59 | -20.22 → -20.03 |

**Checks and gaps.** Original and scratch exports each passed the Julia literature suite (145,197 assertions including T-116 dead spots, admittance and coupled eigenvalues). The physical piano suite passed 9,983 assertions including sample-level passivity. Mistral 5 Flash independently derived the same stiffness factor and flagged its limited size. The renders confirm this. That audit covered the physics only. All 13 Rust literature tests passed with paths redirected to the candidates, including parity at 1/64/513 and culling bounds. A full-spectrum FFT with a time-domain denominator reproduced the initial 260 Python rows to rounding precision. The Julia rerun exactly matched all 235 rows outside the stiffness probe at five decimals. Reconstructing B in Float64 for the 25 stiffness rows changed individual values by at most 0.00764 in their respective units. The CSV uses the Julia results. Blind listening remains open for a future viable candidate. No shipping model changed. Reserve fresh keys for a future candidate if these results inform its design.

## Matched partial decay, 2027-01-01

Run `julia --project=training training/scripts/t144_decay.jl`. The two T-144 tables live with the CC BY 4.0 Salamander analysis, separate from the model generator. Match each T-006 v10 microphone observation to the same development key and partial number. The model estimate uses the first string and vertical polarisation, common to both microphone observations. Use both two-component and beating fits with both initial components at least 6 dB above the floor, retaining only matches in the same octave band. Each eligible channel and partial contributes one observation. The test favours resolvable components. The two microphones are correlated.

[Bensa et al. (2003), Eqs. 8 and 36–37](https://www.pure.ed.ac.uk/ws/portalfiles/portal/11222473/1.1587146.pdf#page=10) fit equivalent losses to measured piano tones. Evaluate their coefficients at the design's flexible fundamental in Hz and use the design's wavenumber in rad/m. This estimates total amplitude decay including termination. Adding it to the explicit bridge would count bridge loss twice.

At 2–4 kHz (39 channel/partial observations, five keys), median measured prompt and slow rates are 1.44 and 0.64 s⁻¹. Median intrinsic rates alone are 1.91–3.93 s⁻¹. Estimated in-phase unison totals are 4.01–7.88 s⁻¹ against 0.87–1.12 s⁻¹ for Bensa's regression. At 4–8 kHz the measured prompt median is 10.03 s⁻¹, within the models' 8.31–13.25 s⁻¹ range, with only 11 observations. Do not apply a blanket reduction.

**Limiting case.** On the same development notes, zeroing intrinsic loss above 1 kHz in scratch copies while retaining the damper increment leaves 2–4 kHz attack biases of −4.18, −1.39, −6.87, −9.04 and −9.23 dB (German, Japanese, Parlour, Studio, hybrid). The Japanese 4–8 kHz sustain overshoots by 6.73 dB. This diagnostic is neither a physical proposal nor a bound for nonlinear renders. Investigate radiation and bridge loading alongside loss.

## Review and checks

- **DeepSeek and Mistral** flagged the missing swap recipe, tensor layout and interpretation of shares. Reproduce the development CSV with `training/scripts/t144_bands.jl` and check it with `training/test/t144_bands.jl`. The latter requires local recordings and the release renderer. The v8 exporter (`PhysicalExport.jl`, lines 241–259) indexes key, string, polarisation, partial. The script checks dimensions, matches those ordinals on active slots, and regenerates tensor metadata through the piano validator. Equal indices can have different frequencies. The loss swap changes both sigmas. The limiting case preserves their difference because `LiteraturePiano.make_key` sets damped loss to intrinsic plus the felt rate.
- **Rate units.** T-006 reports amplitude rates in s⁻¹. The generator's `T60` constant is ln(1000), so dividing it by the prompt T60 in seconds recovers the in-phase rate. A separate calculation using exported tension, density, length and stiffness reproduced the counts and measured, intrinsic and Bensa medians in all 15 rows. The 4–8 kHz Bensa medians are 9.42–10.56 s⁻¹. The 10.03 s⁻¹ measured prompt median covers only 11 identifiable components. Whole-band decay at 4–8 kHz (2.56 s⁻¹) includes slower tails, noise and unresolved modes. These estimators answer different questions.
- **Limits.** The 60-partial cap puts the last F♯1 string mode below 4 kHz on all five designs. The upper band can therefore include mainly attack and noise on that note. Onset thresholds of 0.3%, 1% and 3% all reject all candidates. Signed means can cancel across notes. For example, German 4–8 kHz attack averages −0.83 dB with mean absolute error 7.20 dB on the six F♯s. The held-out test rejects this correction alone and cannot identify the cause.
- **Gemini** raised possible overlap between the baseline and bridge losses. Bensa's equivalent coefficients include termination. No independent evidence established a replacement steel loss factor or a specific amount of overlap in our baseline. Keep the existing coefficients pending direct evidence.
- **Rechecks.** DeepSeek's ordering concern did not reproduce. The development CSV and decay CSV have independent stable orders. Both the synthetic and render tests cover all three bands. The holdout ran successfully and reproduced all 60 rounded biases and ten decisions. `eval-notes` creates the output directory. The decision uses the first six dB metrics and excludes the three decay rates in s⁻¹. Gemini reviewed the integrated changes and requested the explicit 4–8 kHz label above.
- **Verification.** Formatting and Clippy passed. Rust nextest passed 1,527 tests with 12 skipped. Julia passed 177,347 assertions. The optional band integration test passed 524 checks. The shipping engine and model files are unchanged.
