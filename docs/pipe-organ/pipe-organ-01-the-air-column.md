---
title: "Pipe organ 01 — The air column: open and stopped pipes, end corrections and scale"
---
# Pipe organ 01 — The air column: open and stopped pipes, end corrections and scale

> [!tip] Builds on
> [[pipe-organ-00-overview|00 Overview]]. Next: [[pipe-organ-02-the-pipe-as-a-waveguide|02 The pipe as a waveguide]]. The string has the same equation: [[piano-01-the-ideal-string|Piano 01]].

## Plane waves in a tube

Below a cut-off frequency (next section) sound in a narrow tube travels only as **plane waves** along the axis. Acoustic pressure $p(x,t)$ and particle velocity $v(x,t)$ obey the one-dimensional wave equation

$$ \frac{\partial^2 p}{\partial t^2} = c^2 \frac{\partial^2 p}{\partial x^2}, \qquad \rho \frac{\partial v}{\partial t} = -\frac{\partial p}{\partial x}, $$

the same equation as the ideal string, with pressure in place of displacement. Its solution is again two travelling waves, $p = p^+(x-ct) + p^-(x+ct)$. What makes a pipe a pipe is what happens at its **ends**:

- An **open end** lets air move freely: the pressure is (almost) atmospheric, an acoustic **pressure node**. A wave arriving there reflects **inverted** in pressure.
- A **closed end** (the stopper of a stopped pipe, the reed end of a reed pipe) stops the air: a **velocity node** and a pressure antinode. A wave reflects **upright**.

The **mouth** of a flue pipe is an opening in the side near the foot: for the air column it is an open end, partly obstructed by the jet and the upper lip.

## Open pipe, stopped pipe

| Pipe | Ends | Resonances | Lowest note for a given length |
| --- | --- | --- | --- |
| **Open** (principals, open flutes, strings) | open – open | $f_n = n\,\dfrac{c}{2 L_\text{eff}}$, all harmonics | $c / 2L$ |
| **Stopped** (Gedackt, Bourdon) | open (mouth) – closed (stopper) | $f_n = (2n-1)\,\dfrac{c}{4 L_\text{eff}}$, odd harmonics | $c / 4L$: an octave lower than an open pipe of the same length |

So a stopped 8′ stop needs only about 4 feet of pipe — the organ builder's way to get low pitches cheaply. Its tone is dominated by odd harmonics, which gives the hollow, flute-like Gedackt sound. In practice the even harmonics are **weak, not absent**: the mouth is not an ideal open end, and the jet's nonlinearity ([[pipe-organ-04-the-flue-jet-and-labium|page 04]]) generates them; the resonator just does not support them.

**Half-stopped** pipes (Rohrflöte, chimney flute) have a stopper pierced by a narrow tube, the chimney. The chimney has its own resonance, tuned by the builder to reinforce one higher harmonic (often the 5th or 6th), and shifts the pipe's resonances off the odd series.

## End corrections

Air just outside an open end still moves with the wave, so the pipe behaves as if it were longer: $L_\text{eff} = L + \Delta L_\text{top} + \Delta L_\text{mouth}$.

- At an unflanged open end of radius $a$, $\Delta L_\text{top} \approx 0.61\,a$ at low frequencies (Levine & Schwinger, 1948), falling towards $\approx 0.4\,a$ as $ka$ approaches 1 ($k = 2\pi f/c$).
- At the mouth the correction is **much larger**, because the mouth is smaller than the cross-section and partly blocked: the air in the mouth has to be accelerated through a narrow opening, which adds an inertance. For usual mouths it is of the order of the pipe's diameter and depends on the mouth's width and cut-up. Rather than computing it, the fit takes the tuning from the recording ([[pipe-organ-12-fitting-to-recordings|page 12]]).

Because the end corrections **shrink with frequency**, a pipe's higher resonances are not exactly harmonic: they drift sharp of $n f_1$, more so in wide pipes. In the **steady tone** this does not show as inharmonicity — the self-sustained oscillation locks all components to exact multiples of one frequency ([[pipe-organ-04-the-flue-jet-and-labium|page 04]]) — but it decides **how strongly** each harmonic is supported: a harmonic that falls on a resonance is strong, one that falls between resonances is weak. In the **attack**, before locking, the resonances' own frequencies are briefly audible ([[pipe-organ-05-speech-attack-noise-voicing|page 05]]).

## Scale: the diameter decides the timbre

For the same pitch an organ builder can make a pipe **wide** or **narrow**; the ratio of diameter to length is the pipe's **scale** (German *Mensur*).

| Scale | Families | Sound | Why |
| --- | --- | --- | --- |
| **wide** | flutes | strong fundamental, few harmonics, soft | large end corrections and radiation losses detune and damp the upper resonances |
| **medium** | principals (diapasons) | the organ's characteristic full tone | |
| **narrow** | strings (Gamba, Salicional, Viola) | many harmonics, thin, "stringy" | upper resonances stay aligned and lightly damped far up |

Above the frequency $f_c \approx 1.84\,c / (2\pi a)$ the tube also carries non-planar modes and the plane-wave picture breaks down. For the 8′ C principal ($a \approx 78$ mm) $f_c \approx 1.3$ kHz, i.e. above about its 20th harmonic; for a narrow string pipe it lies far higher. Harmonics above $f_c$ are still produced by the jet but no longer find clean resonances.

Scale also changes **across a rank**: if every pipe were a scaled copy of the lowest, the treble pipes would be far too narrow. How builders let the diameter shrink more slowly than the length is on [[pipe-organ-07-ranks-stops-and-scaling|page 07]].

## Temperature

$f \propto c \propto \sqrt{T}$, so a flue pipe rises by about **3 cents per °C** (0.17 % per kelvin). A whole organ rises and falls with the church's temperature, which is harmless — except that reed pipes do not follow ([[pipe-organ-06-the-reed-pipe|page 06]]), and pipes in a warm upper case sound sharp against cold ones below. For the model, temperature is one global pitch control for the flues and a smaller one for the reeds.

## What we have now

An air column with harmonic (open) or odd-harmonic (stopped) resonances, an effective length, and the scale as the main timbre parameter. It has no losses yet, and nothing drives it. Next: compute it with delay lines.
