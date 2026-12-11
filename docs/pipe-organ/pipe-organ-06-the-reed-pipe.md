---
title: "Pipe organ 06 — The reed pipe: a beating brass tongue and its resonator"
---
# Pipe organ 06 — The reed pipe: a beating brass tongue and its resonator

> [!tip] Builds on
> [[pipe-organ-02-the-pipe-as-a-waveguide|02 Waveguide]] (conical bores, the source at a closed end), [[pipe-organ-04-the-flue-jet-and-labium|04 The flue]] (self-oscillation). Next: [[pipe-organ-07-ranks-stops-and-scaling|07 Ranks, stops and scaling]].

## The parts

```text
        resonator (conical, cylindrical or short)
              │
   block ─────┼───── holds shallot and tuning wire
              │
   tuning wire ▶ presses the tongue: sets its vibrating length
   tongue (curved brass strip) ─┐  beats against
   shallot (brass tube with a flat face and an opening) ─┘
   boot (filled with wind from the chest)
```

Wind fills the **boot**. The only way out is through the **shallot**: a brass tube closed at the bottom, with an opening in its flat face covered by the **tongue**, a slightly curved brass strip clamped at the top. The **tuning wire** presses on the tongue and sets the length that can vibrate. On top of the block sits the **resonator**.

## A valve that the wind closes

The pressure difference $\Delta p = p_\text{boot} - p_\text{shallot}$ pushes the tongue **against** the shallot: the organ reed is a valve **blown closed** (an *inward-striking* reed, like a clarinet's, unlike the lips of a brass player). With the tongue as a damped oscillator of displacement $x$ (opening), natural frequency $\omega_r$, damping $g_r$ and effective mass per area $\mu_r$:

$$ \ddot x + g_r \dot x + \omega_r^2 (x - x_0) = -\frac{\Delta p}{\mu_r}, \qquad Q_r = w\,x_+\,\sqrt{\frac{2\lvert\Delta p\rvert}{\rho}}\,\operatorname{sign}(\Delta p), $$

where $x_0$ is the rest opening (the tongue's curve), $w$ the width of the opening, $x_+ = \max(x, 0)$ the opening that is not closed, and $Q_r$ the flow through it (Bernoulli flow through a narrow slit). Two nonlinearities:

- **The flow law**: more pressure pushes more flow through, but also closes the slit; the flow has a maximum at an intermediate pressure and then *falls*. That falling branch is a **negative resistance**, which feeds energy into the resonator.
- **Beating**: at normal wind pressures the tongue **hits the shallot** once per cycle and rolls along its face. The flow is cut off abruptly, which gives the reed its **bright, brassy spectrum** with strong high harmonics. The shape of the shallot's opening (wide French shallots: bright and loud; narrow German ones: darker) shapes this closure.

## Who sets the pitch

The tongue has its own resonance; so does the resonator. The pipe sounds where the two agree in phase, near a **maximum** of the resonator's input impedance at the shallot end ([[pipe-organ-02-the-pipe-as-a-waveguide|page 02]]).

- An organ tongue is a **stiff, heavy brass strip**, so unlike a clarinet's cane reed it has a strong say in the pitch: the reed pipe is **tuned by the tuning wire**, i.e. by the tongue.
- The **resonator** decides how strongly the tone is supported and coloured; its length is adjusted (slots, rolled flaps) to "regulate" the pipe — too far from the tongue's pitch and the pipe becomes weak and unstable.

| Resonator | Example stops | Character |
| --- | --- | --- |
| **conical, full length** (≈ an open flue pipe of the same pitch) | Trumpet, Posaune, Bombarde, Oboe (narrow, with a cap) | all harmonics, powerful, brassy |
| **cylindrical, half length** (acts like a stopped pipe) | Krummhorn, Clarinet | mostly odd harmonics, hollow, nasal |
| **short or fractional** (a fraction of the pipe's length) | Regal, Vox humana, Rankett | the tongue dominates; buzzy, vocal; resonator only colours |

## Temperature: reeds and flues drift apart

The tongue's pitch depends on its brass, not on the air, so it barely moves with temperature; the flue pipes rise by about 3 cents per °C ([[pipe-organ-01-the-air-column|page 01]]). An organ tuned at 15 °C has reeds that are flat against the flues at 25 °C. For the model this is one more global control: the temperature, with a full coefficient for flues and a small one for reeds.

## Speech

Reeds speak **fast**: the tongue starts moving as soon as the pressure rises, and the resonator follows within a few periods. The first few milliseconds have the tongue's own frequency and a short, bright "blat" before the resonator locks it; low reeds (16′, 32′) can be heard as distinct beats of the tongue before they settle into a tone. Reed loudness grows strongly with wind pressure, which is why romantic reeds sit on higher pressure than the flues ([[pipe-organ-08-the-wind-system|page 08]]).

## As a computation

The reed is a **junction at a closed end**: the shallot pressure depends on the flow the reed lets through, and that flow depends on the shallot pressure. With the bore as a waveguide of characteristic impedance $Z_0$, $p_\text{shallot} = 2p^- + Z_0 Q_r$ (incoming wave plus the pressure the flow creates). Together with the flow law that is an **implicit equation per sample**: solved with one or two Newton steps, or with a precomputed **reflection table** in the style of Smith's clarinet model (*Physical Audio Signal Processing*, "single-reed instruments"), extended by the tongue's state $x$. The tongue is a two-state oscillator (a second-order filter) updated with the same step. Beating is a hard nonlinearity: its harmonics extend far past Nyquist and must be handled by oversampling ([[pipe-organ-13-real-time-implementation|page 13]]).

## What we have now

The organ's second family: a reed oscillator coupled to a conical, cylindrical or short resonator, tuned by its tongue. Next: from single pipes to ranks, stops and a whole disposition.
