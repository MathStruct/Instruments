---
title: "Pipe organ 03 — Losses and radiation: how strongly the pipe holds each resonance"
---
# Pipe organ 03 — Losses and radiation: how strongly the pipe holds each resonance

> [!tip] Builds on
> [[pipe-organ-02-the-pipe-as-a-waveguide|02 The pipe as a waveguide]]; the string's version is [[piano-03-losses|Piano 03]] (loop filters, decay per partial). Next: [[pipe-organ-04-the-flue-jet-and-labium|04 The flue: jet and labium]].

A pipe loses the energy of a wave in three places. In a sounding pipe the jet or reed replaces it every period; how much is lost per harmonic decides how strongly the resonator supports that harmonic, how fast the pipe speaks, and how long it rings after the pallet closes.

## 1. Wall losses (viscous and thermal boundary layers)

Next to the wall the air sticks (viscosity) and exchanges heat with the metal (thermal conduction), in layers about 0.07 mm thick at 1 kHz that shrink as $1/\sqrt f$. A plane wave is attenuated by approximately

$$ \alpha(f) \approx 3 \cdot 10^{-5}\,\frac{\sqrt{f}}{a}\ \ \text{Np/m} \qquad (f \text{ in Hz},\ a \text{ in m}) $$

(Fletcher & Rossing, ch. 8). The losses grow only as $\sqrt f$ and fall with the radius: **narrow pipes lose relatively more** to the walls, wide pipes more to radiation. The same boundary layer slightly **slows** the wave at low frequencies (dispersion, $\propto 1/\sqrt f$), which detunes the lowest resonances a little flat.

## 2. Radiation at the open end and the mouth

An open end does not reflect all of the wave: part leaves as sound. For an unflanged cylinder the reflection magnitude is $\lvert R \rvert \approx 1 - \tfrac12 (ka)^2$ for small $ka$ (Levine & Schwinger), falling towards 0 near $ka \approx 3$. Radiation is therefore a **high-pass** on what leaves the pipe and a **low-pass** on what stays in it:

- Low harmonics are held well (high Q) but radiate weakly.
- High harmonics radiate efficiently but are poorly held.
- **Wide** pipes have larger $ka$ at the same frequency: they lose their upper resonances to radiation sooner (the flute sound of [[pipe-organ-01-the-air-column|page 01]]).

The mouth radiates too, and since it is the smaller opening with a large end correction it acts as a second, differently filtered source ([[pipe-organ-11-placement-radiation-and-room|page 11]]).

## 3. Losses at the mouth: the jet itself

At the mouth the oscillating flow separates at the sharp labium edge and sheds **vortices**. This loss grows with the **square** of the acoustic velocity, so it is small for small amplitudes and dominant at the sounding level: it is one of the two mechanisms that limit how loud a flue pipe becomes ([[pipe-organ-04-the-flue-jet-and-labium|page 04]]). Turbulence in the jet adds a broadband loss and the breath noise ([[pipe-organ-05-speech-attack-noise-voicing|page 05]]).

## The Q of a pipe, and the decay after release

Losses 1 and 2 are linear and give each resonance a quality factor $Q_n$; the tone dies by 60 dB in about $2.2\,Q$ periods ($T_{60} \approx 2.2\,Q/f$). Organ pipe resonances have $Q$ of a few tens to about a hundred: a treble pipe at 2 kHz with $Q \approx 40$ rings for ~45 ms after its pallet closes, a 16′ pipe at 33 Hz for over a second (before the room takes over, [[pipe-organ-10-action-swell-and-noises|page 10]]). Loss 3 adds a fast start to that decay while the amplitude is still large.

These release decays are directly measurable in recordings, harmonic by harmonic, like the piano's decays: they are the cleanest data about the **linear** resonator, free of the jet ([[pipe-organ-12-fitting-to-recordings|page 12]]).

## Inside and outside: two different spectra

What leaves the open end is a volume flow $Q(t)$; at a distance $r$ a small source radiates pressure $p \approx \rho\,\dot Q(t - r/c) / (4\pi r)$. The **time derivative** tilts the spectrum by **+6 dB per octave**, and the end's transmission ($1 - \lvert R\rvert^2$ in power) adds a further rise at low $ka$. So the sound outside is much brighter than the pressure inside the pipe: a model that is right about the internal oscillation still needs the radiation filter to sound right, and a fit must compare like with like (radiated sound with radiated sound).

## In the waveguide

All three end effects and the wall losses commute along the loop and are lumped into **one low-order loop filter** per pipe, as for the string ([[piano-03-losses|Piano 03]]): its magnitude gives each resonance its fitted $Q_n$, its phase the frequency-dependent end corrections (the slight sharpening of the upper resonances, page 01). A separate **radiation filter** (the transmission at the open end and at the mouth) turns the internal wave into the output. The nonlinear mouth loss belongs to the exciter, not to the loop.

## What we have now

A lossy, tunable resonator whose resonance heights and widths can be fitted to measured release decays, and an output that radiates. It is still silent: next, the jet that drives it.
