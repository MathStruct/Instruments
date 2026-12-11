---
title: "Pipe organ 04 — The flue: how a jet and an edge keep the air column oscillating"
---
# Pipe organ 04 — The flue: how a jet and an edge keep the air column oscillating

> [!tip] Builds on
> [[pipe-organ-02-the-pipe-as-a-waveguide|02 Waveguide]] (the junction at the mouth), [[pipe-organ-03-losses-and-radiation|03 Losses]]. Next: [[pipe-organ-05-speech-attack-noise-voicing|05 Speech]].

## The parts

```text
            upper lip (labium edge)
                 ▼          pipe body (air column) ▲
   ─────────────┐ ◀─ jet bends in and out ─▶
   mouth  W ↕   │      with the acoustic flow
   ─────────────┘
   flue (windway, thickness h) ──▶ jet, speed U
   languid │ lower lip
           │
   pipe foot (wind from the toe hole)
```

Wind from the foot leaves the **flue**, a slit of thickness $h$ (0.3–1 mm) between the **languid** and the **lower lip**, as a flat **jet** of speed $U \approx \sqrt{2 p_f/\rho}$ ($p_f$ the pressure in the foot, somewhat below the chest pressure). The jet crosses the **mouth**, a gap of height $W$ (the **cut-up**), and hits the sharp **upper lip** (labium). Part of the jet goes into the pipe, part outside.

## The feedback loop

1. The air column oscillates; at the mouth, air flows in and out **across** the jet with acoustic velocity $v_m(t)$.
2. That cross-flow pushes the jet sideways where it is most sensitive, **at the flue exit**. A jet is hydrodynamically unstable: the small displacement grows as it travels and is carried towards the labium at a **convection speed** $u_c \approx 0.4$–$0.5\,U$, slower than the jet itself.
3. After the **jet delay** $\tau = W / u_c$ the displacement $\eta(t) \approx g\,v_m(t-\tau)$ reaches the edge and changes how much of the jet goes in: the flow into the pipe $Q_j(t)$ oscillates.
4. That oscillating injection of flow drives the air column — closing the loop.

The pipe sounds where the loop's total phase (jet delay + the drive mechanism + the pipe's impedance at the mouth) closes. Its **pitch** is set mostly by the pipe (the high-Q part of the loop) and pulled slightly by the jet: as the wind pressure rises, $U$ rises, $\tau$ shrinks, and the pipe moves up its resonance curve to restore the phase — **flue pipes sharpen with pressure** by a few cents. The dimensionless number that matters is $f\,W/U$: organ builders choose the cut-up to suit the pitch and the wind pressure.

**Overblowing.** If $U$ is too high for the cut-up, the fundamental's loop phase no longer closes and a higher resonance takes over: the pipe jumps to its octave (open pipe) or twelfth (stopped pipe). Too low, and the pipe speaks slowly or not at all. Harmonic flutes (Flûte harmonique) are open pipes of double length deliberately overblown to the octave by a small hole in the middle.

## The jet drive and its nonlinearity

The standard lumped model (Fletcher 1976; Verge, Hirschberg & Caussé 1997) treats the jet as a **flow source** at the edge. With a jet of half-thickness $b$ and width $H$ (the mouth's width), and a labium offset $y_0$ from the jet's centre line,

$$ Q_j(t) = b H U \left[ 1 + \tanh\!\left(\frac{\eta(t) - y_0}{b}\right) \right]. $$

Because the flow is injected at two points (into the pipe and out of the mouth) a short distance apart, it acts on the air column as a **pressure difference across the mouth**,

$$ \Delta p_j(t) = -\frac{\rho\,\delta_d}{W H}\,\frac{dQ_j}{dt}, \qquad \delta_d \approx \tfrac{4}{\pi}\sqrt{2 h W}, $$

and the **vortex-shedding loss** at the labium ([[pipe-organ-03-losses-and-radiation|page 03]]) adds $\Delta p_v = -\tfrac{\rho}{2}\,(v_m/\alpha_v)^2 \operatorname{sign}(v_m)$ with $\alpha_v \approx 0.6$. $\Delta p_j + \Delta p_v$ drives the air column through the mouth's inertance. The constants are of the right order rather than exact; [[pipe-organ-12-fitting-to-recordings|page 12]] fits them per rank.

What the nonlinearity does:

- **Saturation** ($\tanh$): when $\eta$ exceeds about $b$, the jet goes entirely in or entirely out. The flow becomes square-ish and **rich in harmonics** — the source of the pipe's spectrum — and the gain per cycle falls, which (with $\Delta p_v$) **limits the amplitude**. The steady loudness is therefore set by geometry and wind, not by the player.
- **Offset** $y_0$: a jet aimed exactly at the edge splits symmetrically and produces mainly **odd** harmonics in the flow; an offset makes the split asymmetric and adds **even** harmonics. Moving the upper lip in or out is one of the voicer's main tools ([[pipe-organ-05-speech-attack-noise-voicing|page 05]]).
- **Locking**: the nonlinearity couples all harmonics to one period, so the steady tone is exactly periodic even though the resonances are not exactly harmonic ([[pipe-organ-01-the-air-column|page 01]]).

## As a computation

Per sample, in the waveguide of page 02:

1. From the two waves at the mouth, the acoustic velocity $v_m = (p^+ - p^-)/(\rho c)$.
2. Write $v_m$ into a short **jet delay line**; read it back $\tau f_s$ samples later (fractional, typically 5–30 samples).
3. $\eta = g\,v_m(t-\tau)$, then $Q_j$ through the $\tanh$, $dQ_j/dt$ as a difference, plus $\Delta p_v$.
4. Inject $\Delta p$ into the bore at the mouth junction; the losses and the far end do the rest.

The jet delay is at least one sample, so there is **no delay-free loop** to solve: the scheme is explicit. The simplest well-known version of this structure, a bore delay, a jet delay and a cubic nonlinearity $x - x^3$, is the flute model of Cook's STK; the model above is its physically parametrised relative. The nonlinearity creates harmonics up to and above Nyquist, which **alias**: [[pipe-organ-13-real-time-implementation|page 13]] discusses oversampling and smoother nonlinearities.

## What we have now

A self-oscillating flue pipe: wind pressure in, a periodic tone out, its spectrum set by the scale (page 01), the losses (page 03) and the jet's offset and saturation. What it lacks is the noise of the jet and a realistic start: next.
