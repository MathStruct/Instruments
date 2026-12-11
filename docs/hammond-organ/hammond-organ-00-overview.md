---
title: "Hammond organ 00 — How a Hammond organ makes sound, and the order in which we model it"
---
# Hammond organ 00 — How a Hammond organ makes sound, and the order in which we model it

> [!important] What this series is for
> The third physical instrument, after the piano and the [[electric-piano-00-overview|electric piano]] ([[roadmap|Roadmap]], T-032), is a **tonewheel organ of the Hammond B-3 / C-3 kind with its Leslie speaker**, explained the way the [[piano-00-overview|piano series]] and the [[pipe-organ-00-overview|pipe organ series]] explain theirs: each page one mechanism, its physics, what it does to the sound, and how to compute it, starting with the simplest model that makes a tone. Read the pages in order. Where the earlier series already explain something (delay lines and fractional delays, fitting, the real-time rules, quality levels), these pages link to them instead of repeating them.

> [!warning] Planning material, not decisions
> The Hammond has **no spec yet** (T-032 starts when the piano is finished). Where a page weighs options (circuit detail, the Leslie, data), it names the choice the spec has to make; nothing here is decided. Figures are from the literature and the service documentation as far as they are known, marked *about* where they vary between instruments; a measurement replaces them. The open questions are collected at the end of this page.

## How the Hammond differs from the piano and the pipe organ

The piano and the pipe organ are acoustic: a string or an air column vibrates and radiates. The Hammond is **electromechanical**: 91 steel **tonewheels** turn on one motor-driven shaft in front of magnetic pickups, each making a nearly sinusoidal voltage, **all the time**, whether a key is down or not. A key only **switches** some of those voltages onto **busbars**, where **drawbars** mix them; the sum goes through a **vibrato** line, a tube **preamplifier**, and usually into a **Leslie** cabinet whose rotating horn and drum throw the sound around the room. So the "physical model" of a Hammond is mostly a model of **mechanics and circuits** — gears, magnets, contacts, an LC line, valves — with acoustics only in the Leslie.

| | Piano | Pipe organ | Hammond |
| --- | --- | --- | --- |
| Oscillators | one string set per key, struck | one pipe per key and rank, self-oscillating | **91 wheels for the whole organ**, always running |
| Note on | hammer strike | pallet opens wind | **contacts close**: wheels switched onto busbars |
| Timbre set by | hammer, string, soundboard | pipe scaling and voicing | the player's **drawbars** (additive mix of 9 pitches) |
| Partials | inharmonic | harmonic (locked) | **tempered**: each "harmonic" is another wheel, a few cents off |
| Attack | hammer contact | speech, chiff | **key click**: contacts switching a running sine; **percussion** |
| Loudness control | velocity per note | none per note | none per note; **expression pedal** for all |
| Character lives in | decays, beating, soundboard | speech, wind, room | **leakage, click, scanner vibrato, overdrive, Leslie** |
| Linear? | almost | no (the exciter) | the tone generator almost; **preamp, amplifier and Leslie are not** |

Two consequences run through the series. First, the Hammond's raw tone is cheap to compute — an additive synthesizer with 91 oscillators — so the effort goes into the **imperfections** that make it sound like the real thing rather than like a sine-wave organ. Second, its signal chain is a fixed sequence of **stages** after the keys (vibrato, preamp, Leslie), each of which can be modelled, measured and tested on its own.

## The chain from key to ear

```text
synchronous motor ──▶ shaft + gears ──▶ 91 tonewheels ──▶ 91 pickups ──▶ filters ──▶ wheel outputs
                                                                                         │ (leakage between them)
key ──▶ 9 contacts per key close on 9 busbars ◀──────────────── wheel wires per key ─────┘
                │
     drawbars (9 per set, levels 0–8) ──▶ matching transformer ──▶ manual signal ──┬─▶ percussion (upper manual)
                                                                                   │
                                     vibrato / chorus: LC delay line + rotating scanner
                                                                                   │
                         preamp (valves) ◀── expression pedal                       │
                                │
                     Leslie: valve amplifier ──▶ crossover ──▶ rotating horn  (treble) ──┐
                                                         └──▶ woofer → rotating drum (bass)─┴─▶ cabinet ──▶ room / mics
```

1. A **synchronous motor** locked to the mains frequency turns a shaft at a constant speed; **gear pairs** turn the tonewheels at twelve speed ratios, one per note name ([[hammond-organ-01-the-tonewheel-generator|page 01]]).
2. Each **tonewheel**, a steel disc with a wavy edge, passes a **magnetic pickup** and induces a voltage close to a sine; small filters clean the upper wheels ([[hammond-organ-02-the-tonewheel-and-its-pickup|page 02]]). Some of every wheel's signal **leaks** into its neighbours' wires ([[hammond-organ-03-leakage-crosstalk-and-noise|page 03]]).
3. A **key** pushes nine **contacts** onto nine **busbars**, one busbar per **drawbar** pitch (16′ to 1′); each contact connects the wheel for that pitch of that key ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]). The contacts close a little apart in time and bounce: **key click** ([[hammond-organ-05-key-contacts-and-key-click|page 05]]).
4. The upper manual can add **percussion**: a decaying second or third harmonic on the first notes of a phrase ([[hammond-organ-06-percussion|page 06]]).
5. The mixed signal passes the **scanner vibrato / chorus** ([[hammond-organ-07-vibrato-and-chorus-scanner|page 07]]) and the **preamplifier** with the **expression pedal** ([[hammond-organ-08-preamp-expression-and-overdrive|page 08]]).
6. The **Leslie** amplifies it, splits it at a crossover, and radiates it from a **rotating horn** and a **rotating drum** ([[hammond-organ-09-the-leslie-rotors|page 09]]) inside a **cabinet**, picked up by microphones or heard in the room ([[hammond-organ-10-the-leslie-cabinet-and-microphones|page 10]]).

## The series

| Page | Adds | Why it matters |
| --- | --- | --- |
| [[hammond-organ-01-the-tonewheel-generator\|01 The tonewheel generator]] | motor, gears, 91 wheels, the Hammond's tuning | where the pitches come from, and why they are not quite equal-tempered |
| [[hammond-organ-02-the-tonewheel-and-its-pickup\|02 The tonewheel and its pickup]] | magnetic induction, the tooth profile, wheel filters, levels | the waveform of one wheel |
| [[hammond-organ-03-leakage-crosstalk-and-noise\|03 Leakage, crosstalk and noise]] | wheels bleeding into each other, hum, generator noise | the "dirt" a clean additive organ lacks |
| [[hammond-organ-04-drawbars-busbars-and-the-mix\|04 Drawbars, busbars and the mix]] | nine footages, tempered harmonics, foldback, the resistive mixing network | the additive core, and why chords don't simply add |
| [[hammond-organ-05-key-contacts-and-key-click\|05 Key contacts and key click]] | contact timing, bounce, switching a running sine | the Hammond's attack |
| [[hammond-organ-06-percussion\|06 Percussion]] | single-trigger decaying harmonic, its side effects | the jazz organ's attack |
| [[hammond-organ-07-vibrato-and-chorus-scanner\|07 Vibrato and chorus scanner]] | LC delay line, rotating capacitive scanner, V1–C3 | the Hammond's own modulation |
| [[hammond-organ-08-preamp-expression-and-overdrive\|08 Preamp, expression and overdrive]] | valve stages, the expression pedal's frequency-dependent law, distortion | loudness, growl |
| [[hammond-organ-09-the-leslie-rotors\|09 The Leslie rotors]] | rotating horn and drum, Doppler, amplitude and spectral modulation | the sound most people mean by "Hammond" |
| [[hammond-organ-10-the-leslie-cabinet-and-microphones\|10 The Leslie cabinet and microphones]] | amplifier, crossover, speed changes, cabinet, mics and room | the Leslie as an instrument and as a recording |
| [[hammond-organ-11-manuals-pedals-models-and-ageing\|11 Manuals, pedals, models and ageing]] | two manuals and pedals, preset keys, model variants, the state of an old instrument | from one generator to an instrument |
| [[hammond-organ-12-fitting-to-recordings\|12 Fitting to recordings]] | data, measuring a generator, fitting each stage | turning recordings and measurements into parameters |
| [[hammond-organ-13-real-time-implementation\|13 Real-time implementation]] | wheel bank, contact events, circuit models, the Leslie at audio rate | from equations to the plugin |
| [[hammond-organ-14-computational-cost\|14 Computational cost]] | where the effort lies, savings, quality levels | the whole organ on a desktop and on a Raspberry Pi |

## Units and symbols used throughout

| Symbol | Meaning | Typical value |
| --- | --- | --- |
| $f_m$ | mains frequency the synchronous motor locks to | 60 Hz (US instruments) |
| $f_\text{shaft}$ | speed of the generator's driving shaft | 20 rev/s (1200 rpm at 60 Hz) |
| $r_k$ | gear ratio of note name $k$: wheel speed over shaft speed | A: 88/64 |
| $T$ | number of teeth (high points) on a tonewheel | 2, 4, 8, …, 128, 192 |
| $f$ | wheel frequency, $f = f_\text{shaft}\, r_k\, T$ | wheel 1 (C1): 32.7 Hz; wheel 91 (F♯8): 5.92 kHz |
| $d$ | drawbar setting | 0 (off) to 8 (full) |
| $\Omega_h$, $\Omega_d$ | rotation rate of the Leslie horn and drum | slow ≈ 0.7–0.8 Hz, fast ≈ 6–7 Hz |
| $r_h$ | radius of the horn mouth's path | about 0.15 m |
| $f_s$ | sample rate | 48 kHz |

**Pitch names.** Wheels are numbered 1–91 from the lowest; this series uses scientific pitch (A4 = 440 Hz, C4 = middle C). On a manual the **8′** drawbar sounds at written pitch: the lowest key of a 61-key manual is C2 (65.4 Hz) at 8′. Footages work as in the [[pipe-organ-07-ranks-stops-and-scaling|pipe organ]] (16′ an octave down, 4′ an octave up, 2⅔′ a twelfth up); the names come from organ pipes, there are no pipes.

## Questions for the Hammond spec

1. **Which instrument?** A console B-3 / C-3 (two 61-key manuals, 25-note pedalboard, percussion, scanner vibrato) with a Leslie 122 is the reference most players mean; spinets (M-3, M-100) and the A-100 differ in generator, manuals and amplification ([[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]). One instrument, or one generator with model switches?
2. **Is the Leslie part of the instrument?** For the piano the room is the user's ([[piano-11-radiation-and-room|Piano 11]]); for the Hammond the Leslie is usually considered part of the sound, but players also send a dry organ to their own rotary effect or a real cabinet. Built in and bypassable is the likely answer ([[hammond-organ-10-the-leslie-cabinet-and-microphones|page 10]]).
3. **Which data?** No Hammond dataset has been checked against [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]. Much of a Hammond can be **measured** rather than fitted (gear ratios are known, a wheel's output can be recorded directly); recordings decide the rest ([[hammond-organ-12-fitting-to-recordings|page 12]]).
4. **How much circuit?** Behavioural models (a sine bank, a modulated delay, a static waveshaper) or circuit-level models (the LC line and scanner as a circuit, valve stages with their bias)? The likely answer is behavioural first and circuit-level where a comparison shows a difference ([[hammond-organ-13-real-time-implementation|page 13]], *Stages*).
5. **Clean or old?** A freshly serviced organ and a 60-year-old one differ in leakage, click, crackle and filter drift; an *age* setting could cover both ([[hammond-organ-11-manuals-pedals-models-and-ageing|page 11]]).
6. **What runs on the Raspberry Pi?** Probably the whole instrument, Leslie included ([[hammond-organ-14-computational-cost|page 14]]).

## Literature

- Hammond Organ Company, service manuals for the B-3, C-3, A-100 and related consoles (generator, wiring, the AO-28 preamplifier); Electro Music / Leslie service manuals for the 122 and 147 speakers.
- J. Pekonen, T. Pihlajamäki, V. Välimäki, "Computationally efficient Hammond organ synthesis", Proc. DAFx-11 (2011) — tonewheel waveforms, leakage, key click, vibrato scanner.
- J. O. Smith, S. Serafin, J. Abel, D. Berners, "Doppler simulation and the Leslie", Proc. DAFx-02 (2002).
- J. Herrera, C. Hanson, J. S. Abel, "Discrete time emulation of the Leslie speaker", AES 127th Convention (2009).
- C. A. Henricksen, "Unearthing the mysteries of the Leslie cabinet", Recording Engineer/Producer (1981).
- J. Pakarinen, D. T. Yeh, "A review of digital techniques for modeling vacuum-tube guitar amplifiers", Computer Music Journal 33(2) (2009).
- D. T. Yeh, J. S. Abel, J. O. Smith, "Automated physical modeling of nonlinear audio circuits for real-time audio effects", IEEE TASLP 18(4) (2010).
- A. Fettweis, "Wave digital filters: theory and practice", Proc. IEEE 74(2) (1986); K. J. Werner, *Virtual Analog Modeling of Audio Circuitry Using Wave Digital Filters*, PhD thesis, Stanford (2016).
- V. Välimäki, J. Pakarinen, C. Erkut, M. Karjalainen, "Discrete-time modelling of musical instruments", Rep. Prog. Phys. 69 (2006).
- J. Parker, V. Zavalishin, E. Le Bivic, "Reducing the aliasing of nonlinear waveshaping using continuous-time convolution", Proc. DAFx-16 (2016) — antiderivative anti-aliasing.

> [!warning] Check the figures
> Several numbers in this series (wheel filter ranges, contact timing, drawbar step size, scanner and Leslie speeds, percussion decay times) vary between instruments and sources. The first step of T-032 is to check them against the service manuals and a measured organ ([[hammond-organ-12-fitting-to-recordings|page 12]]).
