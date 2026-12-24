---
title: "E-006 — Spike: the pickup map per key — aliasing and cost"
---
# E-006 — Spike: the pickup map per key — aliasing and cost

**Status:** done (2026-12-24) · **Scope:** rust, dsp, epiano · **Depends on:** —

**Read for that:** [[electric-piano-04-the-rhodes-pickup|Electric piano 04]], [[electric-piano-06-the-wurlitzer-pickup|Electric piano 06]], [[electric-piano-13-real-time-implementation|Electric piano 13]] (*The per-key pickup*), [[electric-piano-14-computational-cost|Electric piano 14]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]].

**What:** The per-key nonlinear map is the one new thing in the audio loop. In `spikes/`, for sums of a few decaying modes through a bell-shaped map:

- compare plain evaluation, first-order ADAA, 2× oversampling and both together, against a high-rate reference; test treble keys at forte, at 44.1, 48 and 96 kHz;
- compare map families (Lorentzian, rational, bell with a floor for the Wurlitzer) by cost and by how cheap their antiderivative is; check ADAA's small-difference fallback in `f32`;
- vectorise across keys and measure 10, 30 and 73 active keys on the desktop and the Pi 3.

**Done when:** Alias level and ns per key-sample per method, with buffer size, sample rate and hardware stated; a recommendation per quality level; the estimates on [[electric-piano-14-computational-cost|Electric piano 14]] replaced. Pi 3 figures marked as missing if it is not available.

## Outcome (2026-12-24)

Spike crate `spikes/pickup-map`: `cargo run --release -p pickup-map --bin alias` and `--bin cost`.

**Setup.** Steady tones: a sine of peak swing $A$ in units of the bell's width $w$, at rest positions 0, 0.5 and 1 $w$, for the key named and the two below it, optionally with an upper mode at 7.11 times the frequency and 1 % or 10 % of the swing. The worst case is shown. Against a 16× reference in `f64`, the methods in `f32`; 2× and 4× use the taps of the Hammond's half-band filter. Energy ratio after the derivative, 20 Hz to 16 kHz. For the plain methods **every** deviation from the reference counts, in phase and amplitude, after allowing for the filter's response. ADAA changes the true lines, so for it only the bins between them count, a lower bound. Decaying and repeated notes, and the asymmetric bell, were not measured.

**Aliases** (algebraic bell; dB of the signal at a swing of one width, then the largest swing tested, of 0.1 to 10, up to which all stay below −60 dB):

| Rate, key | Upper mode | Plain 1× | ADAA 1× | Plain 2× | ADAA 2× | Plain 4× |
| --- | --- | --- | --- | --- | --- | --- |
| 48 kHz, 440 Hz | 10 % | −110, 4 | −68, 4 | −113, 10 | −74, 10 | −116, 10 |
| 48 kHz, 1318 Hz | none | −118, 2 | −110, 2 | −121, 4 | −115, 4 | −124, 10 |
| 48 kHz, 1318 Hz | 10 % | −56, 0.7 | −71, 1 | −122, 4 | −89, 4 | −124, 10 |
| 48 kHz, 1661 Hz | 10 % | −46, 0.5 | −64, 1 | −120, 2 | −95, 4 | −121, 4 |
| 48 kHz, 2637 Hz | none | −73, 1 | −83, 1 | −127, 2 | −129, 4 | −129, 4 |
| 48 kHz, 2637 Hz | 1 % | −56, 0.7 | −77, 1 | −126, 2 | −100, 4 | −128, 4 |
| 48 kHz, 2637 Hz | 10 % | −31, none | −48, none | −81, 1 | −96, 2 | −106, 4 |
| 44.1 kHz, 2637 Hz | 10 % | −21, none | −46, none | −74, 1 | −79, 2 | −76, 4 |
| 88.2 kHz, 2637 Hz | 10 % | −74, 1 | −95, 2 | −130, 4 | −101, 4 | −132, 10 |
| 96 kHz, 2637 Hz | 10 % | −85, 1 | −96, 2 | −130, 4 | −102, 4 | −133, 10 |

The Lorentzian bell is 1–10 dB cleaner in the plain forms. Real swings in widths are unknown, since no pickup width was found ([[electric-piano-15-parameters-and-sources|Electric piano 15]]).

**Map families and ADAA.** The textbook difference quotient fails in `f32` for slow motion (a test shows an error above $10^{-3}$). Both families have an equal form without a fallback, exact to $4\cdot10^{-7}$ over all tested segments, with $s = \sqrt{1+u^2}$:

- algebraic $(1+u^2)^{-3/2}$: $\dfrac{1 + s_a s_b - ab}{(s_a + s_b)\,s_a s_b}$, where $s_b$ is the previous sample's $s_a$;
- Lorentzian: $\operatorname{atan2}(|a-b|,\,1+ab)\,/\,|a-b|$, with a polynomial arctangent.

A constant **floor** (the Wurlitzer's stray capacitance) disappears in the derivative and needs no term. An **asymmetric** bell, with a different width on each side, is the useful extra for the Wurlitzer ([[electric-piano-06-the-wurlitzer-pickup|Electric piano 06]]); it costs one select in the plain form.

**Cost** (Ryzen 7 7800X3D, one core, AVX-512 through `pulp`, 64-sample blocks at 48 kHz, 16 keys per vector; median ns per key and sample; frequency governor *powersave*):

| Kernel | 10 keys | 30 keys | 73 keys | 73 keys, share of a core |
| --- | --- | --- | --- | --- |
| algebraic, plain | 0.49 | 0.32 | 0.31 | 0.11 % |
| algebraic, ADAA | 0.54 | 0.37 | 0.36 | 0.12 % |
| algebraic, two widths, ADAA | 1.06 | 0.72 | 0.72 | 0.25 % |
| Lorentzian, plain | 0.58 | 0.38 | 0.39 | 0.14 % |
| Lorentzian, ADAA | 1.75 | 1.18 | 1.19 | 0.42 % |
| four resonators and their sum | 0.91 | 0.62 | 0.66 | 0.23 % |
| resonators and algebraic ADAA | 1.19 | 0.79 | 0.86 | 0.30 % |

Each batch starts from a fresh strike. A first version let the modes decay for seconds and measured up to twice these times. Ten keys occupy 16 lanes, hence the higher figure. This is a kernel benchmark, not a real-time run: no deadlines were counted. **Raspberry Pi 3: not measured** (no access from the session); run `cost` there.

**Recommendation.** The algebraic bell, plain, at **2× for all active keys** with one shared decimator after the sum. It stays below −60 dB for swings up to one bell width everywhere, two below the top octave. What it does not cover is a top-octave key with a strong upper mode swinging two widths or more: 4×, or leaving that mode out, would. First estimates from one Rhodes suggest that it does not: about 5 widths at F1, 1.3 at D3 and 0.4 at B4 and E5 for the loudest notes ([[e-015-note-analysis-bars-and-pickups|E-015]]). In the treble they rest on the assumption that the recording's equaliser did not change the harmonics, and the fit is rough, so a direct measurement is still wanted ([[e-005-record-and-measure-instruments|E-005]]). At host rates from 88.2 kHz plain 1× is enough for the same swing of one width in the top octave (2× there: four widths). 1× at 48 kHz (*Low*) is a **trade-off**, not a clean setting: −46 dB at 1.7 kHz with a 10 % mode at 11.8 kHz. No ADAA to start with. Wording on [[electric-piano-13-real-time-implementation|Electric piano 13]]; levels on [[electric-piano-14-computational-cost|Electric piano 14]].

**Review.** Codex (gpt-6.2-sol). It found that the first alias measure missed aliases falling on a true line (now counted, with its example as a test), that the rules went further than the measured range (now limited), and that the benchmark could time subnormal tails (each batch now starts from a fresh strike). It derived the ADAA forms independently. **Gap:** a second independent family has not reviewed it, which the project asks for in numerical work.
