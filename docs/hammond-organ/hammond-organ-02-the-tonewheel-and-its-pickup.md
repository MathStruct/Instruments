---
title: "Hammond organ 02 — The tonewheel and its pickup: from a rotating steel disc to a near-sine voltage"
---
# Hammond organ 02 — The tonewheel and its pickup: from a rotating steel disc to a near-sine voltage

> [!tip] Builds on
> [[hammond-organ-01-the-tonewheel-generator|01 The tonewheel generator]]. Next: [[hammond-organ-03-leakage-crosstalk-and-noise|03 Leakage, crosstalk and noise]].

A tonewheel is not a sine oscillator. It is a magnetic circuit whose flux is modulated by a rotating, toothed disc; the voltage it induces is close to a sine, but its harmonics, its level and the filter behind it differ from wheel to wheel. This page turns page 01's sine bank into a bank of **tonewheels**.

## Magnetic induction

Each pickup is a **permanent magnet** rod with a **coil** wound on its tip, pointing at the wheel's edge. As a high point (a "tooth") passes, the air gap shrinks, the magnetic circuit's **reluctance** drops and the flux through the coil rises; between teeth it falls. The coil's voltage is Faraday's law,

$$
v(t) = -N\,\frac{d\Phi}{dt} ,
$$

so the pickup reports the **derivative** of the flux. Two consequences:

- **Level rises with frequency.** For the same flux swing, a wheel passing its teeth twice as fast induces twice the voltage: +6 dB per octave at the source, levelled out again by the generator's design (coil turns, gaps) and by the filters below. Each wheel's output level is therefore a measured property, not a formula ([[hammond-organ-12-fitting-to-recordings|page 12]]).
- **Harmonics.** The edge is cut so that the flux varies nearly sinusoidally, but the gap–flux relation is nonlinear (reluctance $\propto$ gap, flux $\propto 1/\text{reluctance}$), the teeth are not perfect, and the derivative emphasises whatever harmonics there are by their order. A typical wheel's second and third harmonics sit some 25–45 dB below the fundamental; the exact numbers vary by wheel and instrument.

A simple behavioural model of the flux uses the gap $g(\theta) = g_0 - g_1\cos(T\theta)$ and a flux $\Phi \propto 1/(g(\theta) + g_\text{m})$ (with $g_\text{m}$ the rest of the magnetic circuit's reluctance as an equivalent gap); its derivative gives a waveform whose harmonics fall off geometrically with the ratio $g_1/(g_0+g_\text{m})$. Two parameters per wheel (or per wheel group) fit a measured second and third harmonic.

## Wheel shapes that are not sines

Not all wheels aim for a sine. On some consoles the lowest wheels, which feed the pedals and the lowest 16′, are cut with a **complex** profile to give a richer, more audible bass; spinet generators differ again ([[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]). The spec's choice of instrument decides which wheels these are; in the model they are a wavetable per wheel instead of the two-parameter flux model.

## Wheel filters

The pickups of the higher wheels pass through small **resonant LC filters** in the generator (a capacitor across a small transformer winding or coil, tuned near the wheel's frequency): they lift the fundamental against its harmonics and against hum, and they set the level. The lower wheels go out with a simpler network or none. In the model, a wheel filter is a fixed **second-order band-pass** per filtered wheel:

- Its centre frequency is near the wheel's frequency, its $Q$ moderate. Because the wheel's frequency never changes (except with the global speed), the filter's effect on a pure tonewheel is just a **fixed gain and phase per harmonic** — the bank can apply it once to the wheel's waveform and need not run it at audio rate.
- It matters at audio rate only for what is **not** the wheel's own tone: leaked signals from other wheels ([[hammond-organ-03-leakage-crosstalk-and-noise|page 03]]) are shaped by the receiving wheel's filter, which is why leakage on a filtered wheel is mostly from wheels near its pitch.
- On old instruments the capacitors drift and the filters detune: wheels lose level or gain harmonics ([[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]).

## One wheel as computed

```text
phase φ (shared per wheel, from page 01)
   │
   ├─▶ waveform w(φ): fundamental + a few harmonics with fitted amplitudes and phases
   │     (or a wavetable for complex wheels; eccentricity as a slow AM and PM at the rotation rate)
   │
   └─▶ × wheel level (fitted)  ──▶  wheel output  e_i(t)
```

Since $w$ has only a handful of harmonics, all well below Nyquist even for wheel 91 (its third harmonic is 17.8 kHz), it can be evaluated directly or from a small wavetable without aliasing concerns. The **filter's** fixed per-harmonic gain and phase are folded into $w$.

## What we have now

91 tonewheel signals with the right frequencies, levels and harmonic content, still perfectly clean. A real generator is not clean; the next page adds what leaks between them.
