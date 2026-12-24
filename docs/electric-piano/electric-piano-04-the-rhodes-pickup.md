---
title: "Electric piano 04 — The Rhodes pickup: a magnet that makes the harmonics"
---
# Electric piano 04 — The Rhodes pickup: a magnet that makes the harmonics

> [!tip] Builds on
> [[electric-piano-02-the-rhodes-tine-and-tonebar|02 The Rhodes tine and tonebar]], [[hammond-organ-02-the-tonewheel-and-its-pickup|Hammond organ 02]] (a magnetic pickup on a moving steel edge). Next: [[electric-piano-05-the-wurlitzer-reed|05 The Wurlitzer reed]].

Each tine has its own **pickup**: a coil wound around a permanent magnet, with a pole piece facing the tine's tip. The tip, a piece of steel, moves in the magnet's field. That changes the magnetic flux through the coil, and the coil produces a voltage

$$
v(t) = -N\,\frac{d\Phi\big(x(t)\big)}{dt} = -N\,\Phi'(x)\,\dot x ,
$$

with $N$ turns and $\Phi(x)$ the flux as a function of the tip's displacement $x$ across the pole face. The Hammond's tonewheel works by the same law ([[hammond-organ-02-the-tonewheel-and-its-pickup|Hammond organ 02]]). There, a designed tooth profile sets the waveform; here, the shape of $\Phi(x)$ and the tine's amplitude do.

## The flux is bell-shaped

The flux is largest when the tip is centred on the pole piece and falls off as it moves aside, so $\Phi(x)$ is a **bell-shaped** curve about the pole's axis. Neither its width nor a measured curve was found ([[electric-piano-15-parameters-and-sources|page 15]]). Its slope $\Phi'(x)$ is zero at the centre, largest on the flanks, and falls back towards zero far out.

## Voicing: where the tine rests

A technician sets each pickup's position relative to the tine. This adjustment, part of **voicing**, sets the tine's rest position $x_0$ on the bell. Write $x = x_0 + \tilde x(t)$ and expand:

$$
v \propto \Phi'(x_0)\,\dot{\tilde x} \;+\; \Phi''(x_0)\,\tilde x\,\dot{\tilde x} \;+\; \tfrac12\Phi'''(x_0)\,\tilde x^2\dot{\tilde x} \;+\;\dots
$$

For a tine moving sinusoidally at $f$, the first term is at $f$, the second at $2f$ (it is $\tfrac12\,d(\tilde x^2)/dt$), the third at $f$ and $3f$, and so on.

- **Centred** ($x_0$ on the axis, $\Phi'(x_0)=0$). The fundamental vanishes at small amplitude and the **second harmonic** dominates: a thin, glassy, bell-like tone.
- **Offset** ($x_0$ on a flank). A strong **fundamental** with a few harmonics: the round, warm tone most Rhodes are voiced for.
- **Large amplitude.** The tip swings beyond the flank, where the slope falls and then changes sign, and the output fills with harmonics: the **bark**. Where the tip sweeps quickly through the steep part of the curve and beyond it, as may happen in the bass, each pass gives a pulse. How early bark starts is a voicing decision: closer and more centred pickups bark sooner.

This is why velocity changes a Rhodes' timbre so much ([[electric-piano-03-the-hammer-and-the-strike|page 03]]): the higher terms grow with the second, third and higher powers of the amplitude. It is also why **the bark decays faster than the note**. As the tine's amplitude falls, the tone glides from barking back to round within the same note. The pickup scans its own curve as the note dies, and [[electric-piano-12-fitting-to-recordings|page 12]] uses that to fit it.

The upper tine modes (the ping) pass through the same curve. Mixed with the fundamental they produce **intermodulation**: sidebands at $f_2 \pm f_1$, $f_2 \pm 2f_1$, and so on, in the attack. No linear filter applied to a recording can reproduce that from a softer one, which is one reason sample layers sound stepped.

## Choosing a form for $\Phi$

1. **A field model** from the magnet's geometry (Falaize & Hélie 2017 derive one, and use it in an energy-consistent model of hammer, tine and pickup). It is physical, but its parameters, such as pole size, gap and magnetisation, are hard to measure on an instrument.
2. **A fitted smooth function per key**, from a family with few parameters, for example a Lorentzian bell $\Phi(x) = \Phi_0/(1 + ((x - x_0)/w)^2)$ with width $w$ and voicing $x_0$, or a low-order rational function. It is differentiable for fitting and cheap to evaluate, and it can be chosen so that its **antiderivative is cheap too**, for anti-aliasing (below).
3. **A table or spline per key**: the most flexible, and the most data-hungry.

The likely start is (2), checked against (1) for plausibility.

A second dimension, the axial gap, and a small sideways polarisation of the tine make $\Phi$ a function of two coordinates in reality. A one-dimensional $\Phi$ is the first model; the fit's residuals show whether more is needed.

## Compute the flux, differentiate after the sum

The output is a derivative, and the derivative is linear. So the engine evaluates the **static map** $\Phi_k(x_k)$ per key, **sums** over keys, and differentiates **once** after the sum:

$$
v(t) = -N\,\frac{d}{dt}\sum_k \Phi_k\big(x_k(t)\big) .
$$

Per key, then, the cost is one static nonlinear function of one signal. Static maps are exactly what **antiderivative anti-aliasing** (ADAA) handles well ([[hammond-organ-08-preamp-expression-and-overdrive|Hammond organ 08]]), and this matters: a treble note at 2.6 kHz barking up to its ninth harmonic reaches 23 kHz and would alias at 48 kHz. The options, first-order ADAA on $\Phi_k$ or 2× oversampling for the keys that need it, are weighed on [[electric-piano-13-real-time-implementation|page 13]].

The pickup also attracts the tine a little: the magnet's force acts as a small extra spring, which shifts the pitch slightly and depends on voicing. It is expected to be small, but measuring a tine with and without its pickup would show it.

## The electrical side

The pickups are wired in parallel groups of three, with the groups in series (early instruments: groups of about six), and each coil has inductance. With the volume control, the cable's capacitance and the amplifier's input impedance, the harp forms a **low-pass**. For the one harp whose inductance was found (0.85 H), a 10 kΩ volume control puts its corner near 2 kHz, while a resonance with the cable, at 5–10 kHz, appears only into a very light load ([[electric-piano-15-parameters-and-sources|page 15]]). Its peak and roll-off are part of the Rhodes' brightness and change with the cable and the amplifier. Because the network is linear and shared, it belongs after the sum, with the passive tone control, on [[electric-piano-08-preamp-amplifier-and-speaker|page 08]].

## What we have now

The Rhodes sound at the harp's output: a fitted bell-shaped flux curve per key, voiced by its rest position, turns the tine's near-sine into a tone whose harmonics grow steeply with velocity and fade as the note decays. Next: the Wurlitzer's vibrator.
