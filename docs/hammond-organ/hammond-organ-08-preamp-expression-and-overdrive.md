---
title: "Hammond organ 08 — Preamp, expression and overdrive: valve stages, a loudness-dependent tone, and growl"
---
# Hammond organ 08 — Preamp, expression and overdrive: valve stages, a loudness-dependent tone, and growl

> [!tip] Builds on
> [[hammond-organ-07-vibrato-and-chorus-scanner|07]] (the vibrato's output). Next: [[hammond-organ-09-the-leslie-rotors|09 The Leslie rotors]].

So far the chain was linear (only its coefficients switched). From here on it is not. The console's **preamplifier** — on the B-3 and C-3 a valve chassis, the AO-28 — amplifies the tiny generator signal, carries the vibrato, the percussion keyer and the **expression** control, and drives the line to the Leslie. Pushed hard, it and the Leslie's own valve amplifier ([[hammond-organ-10-the-leslie-cabinet-and-microphones|page 10]]) **distort**, and the distortion is a large part of the rock and blues Hammond.

## The expression pedal

The expression (swell) pedal is the only continuous loudness control. It does not act as a plain volume knob: its network changes the **frequency response** with the setting, so that as the pedal closes, the **mid frequencies drop faster than bass and treble**. A soft Hammond is therefore relatively bassier and brighter, a loud one fuller in the mids — the circuit's loudness compensation. In the model the expression is a gain plus a **pedal-dependent shelving / peaking filter**, fitted from frequency responses measured at several pedal positions ([[hammond-organ-12-fitting-to-recordings|page 12]]), and smoothed so that fast pedal movements do not zipper.

Because the expression sits **before** the later amplifier stages, it also sets how hard they are driven: the pedal is a distortion control as much as a volume control.

## The valve stages

A valve stage is, to a first approximation, a **static nonlinearity between two linear filters**: the input coupling and grid network before it, the plate load and output coupling after it (a *Wiener–Hammerstein* structure). Its curve is soft and **asymmetric** (a triode saturates differently on the two half-waves), which gives **even harmonics** and, under strong drive, a shift of the operating point (bias) with the signal's level that makes the distortion depend on the recent past. Two ways to model it, as for guitar amplifiers (Pakarinen and Yeh, see [[hammond-organ-00-overview|page 00]], *Literature*):

| | Behavioural (Wiener–Hammerstein) | Circuit-level |
| --- | --- | --- |
| Structure | pre-filter → fitted static curve (e.g. asymmetric $\tanh$, or a table) → post-filter, plus a slow bias follower | the stage's circuit (triode model, e.g. Koren's equations; plate, grid and cathode networks) as a wave digital filter or nodal state-space model, solved per sample |
| Fits from | swept sines and level sweeps through the real preamp | component values and the valve's datasheet curves, then refined on measurements |
| Cost | a few dozen flops per sample, × oversampling | hundreds of flops per sample including a Newton step, × oversampling |
| Gets right | harmonics vs level; the steady growl | also the dynamic bias shift, the coupling between stages, the response to the attack |

For an organ, where the input is a sustained, harmonically dense signal, the behavioural model with a bias follower is the likely first stage; the circuit model is the check.

## Intermodulation, not just harmonics

A single sine through a waveshaper gains harmonics; a Hammond chord through it gains **intermodulation products** at sums and differences of all the wheels' frequencies — and since the wheels are tempered and not harmonic, these fall between the harmonics and beat. This is why a distorted Hammond chord sounds "dirty" in a way a distorted single note does not, and why the distortion must come **after** the mix, never per wheel or per note.

## Aliasing

The nonlinearity creates harmonics above Nyquist that fold back as inharmonic tones. Remedies, to be compared on the real signal: **oversampling** (2–4×, with good half-band filters) or **antiderivative anti-aliasing** (ADAA; Parker, Zavalishin and Le Bivic, page 00) for the static curve, at 1× or 2×. Whatever is chosen, the stages are parametrised in physical units (seconds, volts, hertz) so that a different host sample rate gives the same instrument ([[problem-log|Problem log]], P-001).

## The documented circuit

The service manual ([[hammond-organ-06-percussion|page 06]]) prints the AO-28 with all parts and stage gains. Solved for small signals, the channel without vibrato falls by 2.5 dB at 500 Hz, 6 dB at 1 kHz, 10 dB at 2 kHz and 13 dB at 4 kHz against 130 Hz. Two checks:

- One source resistance (227 kΩ ± 3 %) explains both printed gains, 27 and 30 at 130 Hz.
- The manual's Table V lists the output voltage of all 91 wheels, 9.8 V at the bottom and 0.25 V at the top. Divided by this response, wheels 1–43 lie on a nearly level line with 1.1 dB rms around it: much of the organ's soft treble is the preamplifier. (From wheel 44 up the table does not show the wheels as the keys hear them, see [[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]].)

**A contradiction, resolved 2026-12-23.** Moro et al. ([[hammond-organ-05-key-contacts-and-key-click|page 05]], figure 3) swept the preamplifier of a C-3 and found it much brighter: −3 dB at 1 kHz, −5 at 4 kHz, −11 at 10 kHz. Two things that the paper does not state explain it: how the sweep was fed in, and where the **tone control** stood. The first stage's feedback works against the resistance of its source, so a generator of low resistance loses hardly any treble there, while the matching transformer does. The tone control (R40 300 kΩ, R41 100 kΩ, C25 1 nF) does nothing at full brightness and is a shelf of −4 dB in the middle, −12 dB at the end.

| Measurement | Fed from | Against the circuit |
| --- | --- | --- |
| C-3, Moro et al. | not stated | 600 Ω and tone control in the middle: 0.9 dB rms from 250 Hz to 8 kHz, best of five positions; 227 kΩ: more than 5 dB at any position |
| AO-28, C. Meyer, two sweeps | low resistance, directly into the preamplifier | the same kind of curve, a shelf of −5 to −6 dB; 600 Ω, tone control in the middle: 1.0 and 1.9 dB rms |
| four consoles, each wheel's voltage at the generator and at the output, K. Zissis | the generator, by a busbar | 0.9 to 5 kHz: −7.1 to −7.8 dB in three C-3s with sound capacitors, −6.9 dB in an RT-3 with aged capacitors; the circuit at 227 kΩ −8.4 dB, at 600 Ω −1 dB |
| the same tables, tone control in the middle against full | drawbars | the tone circuit within 0.3 and 0.4 dB rms in two organs; a third loses up to 9 dB, more than the circuit can at that position |
| AO-28 of a B-3, B. Baker | not stated | flat to 500 Hz, −4.4 dB at 2 kHz, −9.4 at 4 kHz, −18 at 10 kHz: 3 dB rms from the circuit at 227 kΩ, another shape |
| M-3 with an AO-29, C. Meyer | a drawbar | −5.6 dB at 1 kHz, −10.3 at 2 kHz, −16 at 4 kHz: like the circuit up to 2 kHz, darker above; another preamplifier |

So the circuit at 227 kΩ stays the default. That Moro et al. fed the sweep that way is an inference from the curve's shape. The generator's filters add their own resistance above wheel 43, which the third row neglects. One more source reports that AO-28s differ by up to 12 dB at both ends through ageing and tolerances. Both values are settings ([[h-008-settings-to-experiment|H-008]]): `tone` and `preamp-source`.

Sources: [C. Meyer, technical information](https://meyer-musik.de/hammond/techinfo.html) (`Pegel_AO-28.xls`; K. Zissis' `Kons_TG_Tapering_data.XLS`), [HammondWiki, AO-28 frequency response](https://www.dairiki.org/HammondWiki/AO-28FrequencyResponse), [orgel.org](https://orgel.org/technik/).

With the pedal closed only the network R30–R34, C18–C21 passes: −19 dB at 130 Hz, −32 dB at 1 kHz, −13 dB at 8 kHz.

## What we have now

A console that sounds like an organ through a clean amplifier at low expression, and growls when pushed. Everything after this point belongs to the speaker.
