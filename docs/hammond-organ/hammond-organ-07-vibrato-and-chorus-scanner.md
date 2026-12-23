---
title: "Hammond organ 07 — Vibrato and chorus scanner: an LC delay line read by a rotating capacitor"
---
# Hammond organ 07 — Vibrato and chorus scanner: an LC delay line read by a rotating capacitor

> [!tip] Builds on
> [[hammond-organ-04-drawbars-busbars-and-the-mix|04]] (the manual signal). Delay lines and fractional delays: [[piano-02-digital-waveguide|Piano 02]]. Next: [[hammond-organ-08-preamp-expression-and-overdrive|08 Preamp, expression and overdrive]].

The Hammond's own vibrato is not an LFO on the wheels — they cannot change speed — but a **time-varying delay** applied to the whole manual signal. A lumped **LC delay line** delays the signal progressively along its length, and a rotating **capacitive scanner**, driven from the generator's shaft, reads it from one tap after another. The result is a vibrato and, mixed with the dry signal, a chorus with a character no clean modulated delay has.

## The parts

- **The line box.** A ladder of inductors and capacitors (a low-pass **artificial transmission line**) with taps between sections. Each section adds a little delay; the whole line delays by of the order of a millisecond, and attenuates and low-passes more towards its end. Its sections are not ideal: their impedance mismatch and the taps' loading make small ripples in the response.
- **The scanner.** A rotor turning inside a ring of stator plates, each plate wired to a tap of the line. The plates are wired so that, during **one rotation**, the rotor sweeps **up the line and back down**. The rotor couples capacitively to the plates it passes, so the output **crossfades** from tap to tap instead of jumping — a coarse, stepped interpolation of a delay sweep. The scanner turns at about **7 Hz** (geared from the shaft, so locked to the mains like the pitches).
- **The selector.** **V1, V2, V3**: vibrato of increasing depth (the scanner is connected to a shorter or longer part of the line). **C1, C2, C3**: chorus at the same three depths. There is no separate mixer: a switch opens, the line's return current passes a 22 kΩ resistor, and the voltage across it, mostly the dry signal, is added to every tap. Separate tablets switch it on for the upper and the lower manual; the pedals pass dry.

## What it does to the sound

A delay $\tau(t)$ that sweeps with rate $f_v$ shifts the instantaneous frequency of every component by the factor $1 - \dot\tau(t)$: a pitch vibrato whose depth grows with $f_v$ and the sweep width. V3 sweeps the whole line, about 0.8 ms, in half a turn; at 7 Hz that is on average ±1.1 % (some ±19 cents), more where the taps lie further apart. On top:

- The **line's low-pass** grows along its length, so as the scanner moves the treble is attenuated more and less: the vibrato carries a periodic **amplitude and timbre modulation** in the high harmonics.
- The **stepped crossfade** between taps makes the delay sweep slightly uneven, with a faint modulation at the rate the rotor passes plates — part of the scanner's "grit".
- In **chorus**, the delayed and dry signals interfere: a comb filter whose notches sweep with the scanner, so harmonics swell and fade at different moments. C3 is the classic gospel and jazz setting.

## As a model

Two levels of detail:

1. **Behavioural:** one fractional delay line (cubic Lagrange or similar; [[piano-02-digital-waveguide|Piano 02]]) whose delay follows a fitted periodic curve at the scanner rate, a time-varying low-pass driven by the same position, the stepping as a small fitted ripple in the curve, and the C-settings' dry mix. Cheap, and probably most of the effect.
2. **Circuit-level:** the LC ladder as a **wave digital filter** (or a state-space model of the ladder) with its taps, and the scanner as a set of time-varying capacitive couplings from the rotor to the plates. It reproduces the line's ripple, the tap loading and the crossfade exactly as the circuit does, at the cost of a few dozen states at audio rate and possibly 2× oversampling, since the LC line's top sections reach into the treble.

The engine uses the second from the start: stepped by leapfrog, the lossless ladder needs only about a hundred operations per sample and no oversampling ([[h-002-engine-stage-1|H-002]]); with the published component values (below). The first was the plan, with the second built only if a comparison shows a difference ([[hammond-organ-13-real-time-implementation|page 13]], *Stages*). Either way the scanner's phase comes from the shaft, so it is coherent with the motor's speed ramp ([[hammond-organ-01-the-tonewheel-generator|page 01]]): when the organ runs up, the vibrato runs up with it.

## The published circuit

K. J. Werner, W. R. Dunkel, F. G. Germain, "A computational model of the Hammond organ vibrato/chorus using wave digital filters", Proc. DAFx-16 (2016), open copy at Queen's University Belfast, gives the values of a late B-3 from the service manual: 18 sections of 500 mH and 4 nF (the last capacitor 1 nF), 15 kΩ at the end, voltage dividers of −2.9 to −0.6 dB at the first six taps, and the taps of each depth. The line's edge lies near 7.1 kHz. `crates/tonewheel-organ/src/model.rs` holds the values. The paper names a rotation of "about 6 Hz"; this series says about 7: open until measured.

## What we have now

A manual signal with the Hammond's own vibrato and chorus. Next: the preamplifier, the expression pedal, and the first nonlinearity in the chain.
