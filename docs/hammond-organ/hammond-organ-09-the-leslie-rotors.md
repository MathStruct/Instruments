---
title: "Hammond organ 09 — The Leslie rotors: a rotating horn and drum, Doppler, and amplitude and spectral modulation"
---
# Hammond organ 09 — The Leslie rotors: a rotating horn and drum, Doppler, and amplitude and spectral modulation

> [!tip] Builds on
> [[hammond-organ-08-preamp-expression-and-overdrive|08]] (the signal the Leslie gets). Delay lines and fractional delays: [[piano-02-digital-waveguide|Piano 02]]; radiation: [[piano-11-radiation-and-room|Piano 11]]. Next: [[hammond-organ-10-the-leslie-cabinet-and-microphones|10 The Leslie cabinet and microphones]].

A **Leslie** speaker (the 122 for consoles, the 147 its general-purpose twin) does not move its loudspeakers' sound — it moves **where it comes from**. A compression driver fires into a **rotating horn**; a woofer fires into a **rotating drum** with a scoop. As they turn, each source moves towards and away from the listener and sweeps its beam around the room. This page models one rotor; the next one the cabinet around it.

## The two rotors

| | Horn (treble) | Drum (bass) |
| --- | --- | --- |
| Driver | compression driver firing up into the horn's hub | 15″ woofer firing down into the drum |
| Rotating part | a double horn: one horn sounds, the other is a dummy for balance | a cylinder with a curved scoop that throws the sound out sideways |
| Band | above the crossover (about 800 Hz) | below it |
| Radius of the source's path | about 0.15 m (the horn mouth) | the scoop's opening, about the drum's radius |
| Slow (*chorale*) | about 0.8 Hz | about 0.7 Hz |
| Fast (*tremolo*) | about 6.5–7 Hz | about 5.5–6 Hz |
| Speed change | quick: about 1 s | slow: several seconds (heavier rotor) |

The two rotors are driven by separate motors and belts, and run at **different, unrelated speeds**, so horn and drum drift against each other — one reason the Leslie never repeats exactly. The figures vary with the model, the motors, the belts' wear and the mains; they are fitted per instrument ([[hammond-organ-12-fitting-to-recordings|page 12]]).

## What a rotating source does

For a listener at distance $R \gg r$ in direction $\psi$, a source on a circle of radius $r$ at angle $\theta(t) = 2\pi\int \Omega\,dt$ has

- a **path length** $R - r\cos(\theta - \psi)$: a **delay** varying by $\pm r/c$ (about ±0.44 ms for the horn), hence a **Doppler** frequency modulation of $\pm 2\pi\Omega r/c$ — at fast speed about ±1.8 % (±32 cents) for the horn, at slow speed a few cents;
- a **directivity** that turns with it: the horn's mouth radiates a beam, strongest on its axis and increasingly **narrow at high frequencies**. The level and the spectrum at the listener rise and fall once per rotation, by many dB in the treble and a few in the lower band — **amplitude and timbre modulation**, much stronger to the ear than the Doppler;
- **reflections**: the beam also hits the cabinet's walls and louvres and the room, each reflection a further moving source with its own delay and Doppler sign, so the listener hears **several** Doppler-shifted copies at once.

The drum is similar at lower frequencies: its scoop gives a broad beam, the bass's wavelengths are long against the cabinet, so its effect is mostly a slow, deep **amplitude modulation** with little audible Doppler.

## As a model

Per rotor and per output (microphone or ear):

```text
rotor angle θ(t) ── integrated from the speed Ω(t) (page 10: motor, inertia)
       │
input ─┼─▶ direct path:     fractional delay τ_0(θ)  ─▶ directivity filter H_0(θ) ─┐
       ├─▶ reflection 1:    fractional delay τ_1(θ)  ─▶ filter H_1(θ)             ├─▶ Σ ─▶ output
       ├─▶ …                                                                    │
       └─▶ reflection K:    fractional delay τ_K(θ)  ─▶ filter H_K(θ)             ┘
```

- **Delays** follow the geometry (the source's position relative to the output and to each reflecting surface): a modulated fractional delay line per path, interpolated with a method that tolerates modulation (cubic Lagrange or a windowed sinc; **not** an allpass interpolator, which rings when its coefficient moves) — Smith, Serafin, Abel and Berners in [[hammond-organ-00-overview|page 00]], *Literature*.
- **Directivity** as a low-order filter whose gain and cutoff follow $\theta$: a broadband gain plus a treble shelf narrowing towards the axis, fitted from measured horn polar responses. A table over angle, interpolated, costs a few multiplies per sample.
- **Reflections**: a handful of paths, enough for the multiple Doppler copies; the rest of the cabinet and room goes into a static response ([[hammond-organ-10-the-leslie-cabinet-and-microphones|page 10]]).

**The measured alternative** (Herrera, Hanson and Abel, page 00): measure the cabinet's **impulse response at many rotor angles** with the rotors stepped and stopped, and play the rotor as a **time-varying FIR** that interpolates between the responses of neighbouring angles, plus a modulated delay for the Doppler that the stationary measurements cannot contain. It captures the real horn, scoop and cabinet in one, at the price of the measurement and of a longer filter per output.

**Measured directivity.** Figure 13 of Smith, Serafin, Abel and Berners, "Doppler simulation and the Leslie" (DAFx-02), shows one horn of a Leslie 600 in the free field. Behind, it is only 4 dB quieter below 1 kHz and about 6.5 dB above; the upper band falls quickly, by 3 dB at 30° and 6 dB at 45°. The engine uses these values; the cabinet adds its own reflections. The horn's average response in the same paper is not used: it includes another driver than a 122 or 147 has.

## What we have now

One rotor turning at a given speed, heard from one point: delays for Doppler, rotating directivity for amplitude and timbre, a few reflections. Next: two rotors in a cabinet, how their speed changes, and where the microphones are.
