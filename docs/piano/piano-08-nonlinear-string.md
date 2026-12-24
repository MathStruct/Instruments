---
title: "Piano 08 — The nonlinear string: phantom partials and the bass growl"
---
# Piano 08 — The nonlinear string: phantom partials and the bass growl

> [!tip] Builds on
> [[piano-04-stiffness-and-inharmonicity|04 Stiffness]], [[piano-05-the-hammer|05 Hammer]]. Next: [[piano-09-dampers-pedals-sympathetic|09 Dampers and pedals]].

Everything so far was linear: twice the hammer velocity, twice the vibration (apart from the hammer felt). At *ff* in the bass the string stretches enough for that to fail audibly.

## Tension modulation

A displaced string is longer than a straight one, so its tension rises. Averaged over the string (Kirchhoff–Carrier model):

$$
T(t) = T_0 + \frac{E A}{2L}\int_0^L \big(\partial_x y\big)^2\,dx ,\qquad A = \pi d^2/4 .
$$

Large vibrations raise the tension and with it the pitch: a loud note starts slightly **sharp and glides down** as it decays. On a piano this *pitch glide* is small (piano strings are already under high tension) but measurable in the bass at *ff*. In the Salamander recordings it is under 1 cent at the loudest layer ([[t-131-duplex-scale-and-pitch-glide|T-131]]), so no model has it.

## Longitudinal waves

The wire can also vibrate **along its length**, like a spring. Those waves are fast ($c_L = \sqrt{E/\rho} \approx 5000$ m/s in steel, ~15× the transverse speed of our C4 string) so their modes are high: $f_{L,1} = c_L/2L$, a few kHz for mid-range strings and lower for the long bass strings. The longitudinal motion pushes the bridge **along the string**, and the bridge transmits that into the soundboard efficiently.

How do longitudinal waves get excited when the hammer hits transversely? Through the same stretching: the longitudinal force is driven by $(\partial_x y)^2$, which is **quadratic** in the transverse motion. Squaring a sum of partials at $f_m$ and $f_n$ produces components at

$$ f_m + f_n \quad\text{and}\quad |f_m - f_n| . $$

These are the **phantom partials** (Conklin 1999): extra spectral lines between and above the normal (inharmonic) partials, strongest in the bass and at high velocity, and they are a large part of the bass's metallic, growling character. Because longitudinal waves are fast, they also arrive at the bridge **before** the transverse wave, as a short *precursor*.

## Should we model this?

Yes, but after the linear piano works: without phantom partials, *ff* bass notes sound too smooth. A practical model (Bank & Sujbert 2005): compute the squared transverse slope from the modal string, feed it into a few **longitudinal resonators** per string, and add their output at the bridge. The cost is small because only the bass needs it.

Implemented for `model = "physical"` (format v8) in [[t-060-phantom-partials|T-060]]: per-string parity-split slope sums ($S_+^2 + S_-^2$ even DC-blocked at 15 Hz, $2S_+S_-$ odd, alias-free cap $f_n < \min(f_{\text{cut}}, 0.24 f_s)$) drive four damped longitudinal resonators per copper-wound bass key (`A0–G#2`), radiating feed-forward through the modal soundboard while preserving the transverse bridge's exact passivity.
