---
title: "Electric piano 18 — The Clavinet: two pickups that comb the string, and a preamp with four filters"
---
# Electric piano 18 — The Clavinet: two pickups that comb the string, and a preamp with four filters

> [!tip] Builds on
> [[electric-piano-04-the-rhodes-pickup|04 The Rhodes pickup]], [[electric-piano-16-the-clavinet-string-tangent-and-anvil|16 String, tangent and anvil]]. Next: [[electric-piano-19-the-clavinet-fitting-real-time-and-cost|19 Fitting, real time and cost]].

The bare strings are almost silent. The sound is made by two magnetic pickups and a small preamplifier, and most of the instrument's range of tone lies in their switches.

## A pickup hears a point of the string

Both pickups are long, epoxy-potted bars across all strings, electrically alike. The **centre pickup** lies below the strings, nearer to the middle and square to them. The **bridge pickup** lies above them near the tailpiece, tilted by about 30°. Inside, [G13] describes ten metal bars per pickup, each serving six strings; the schematic draws six coils per pickup.

A pickup at the distance $z_p$ from the tailpiece reads the string there, so partial $n$ is weighted by

$$
w_n = \sin\!\left(\frac{n\pi z_p}{L}\right),
$$

a **comb** with notches where $n z_p / L$ is a whole number. For one low note [G13] shows notches near multiples of 544 Hz at a fundamental of 116.5 Hz, which puts that pickup at roughly 21 % of the speaking length from the tailpiece (*derived* without dispersion, which shifts the notches a little). Three things follow:

- The comb is cheap: one fixed weight per mode and pickup, computed at load time.
- The pickups run straight across strings whose length changes, so $z_p/L$ **changes from key to key**. The positions were not published.
- At release $L$ becomes $L'$, and the weights change with the modes ([[electric-piano-17-the-clavinet-release-and-yarn|page 17]]).

## A gentle nonlinearity

As in the Rhodes, the output is the time derivative of a flux that depends nonlinearly on the string's position. But the string passes over the pole instead of swinging across it, so the flux falls **monotonically** with distance, roughly exponentially, instead of being bell-shaped. [G13] fits a fourth-degree polynomial to a magnetic simulation. With its coefficients, a sinusoidal motion of 1 mm peak to peak, the largest measured, gives a second harmonic 25 dB below the fundamental if it is centred where the simulated displacement is zero, and 20 dB if centred 5 mm away (*derived*; the printed constant term, 0.7951, is ten times the plotted flux and drops out of the derivative). Sideways motion gives 25 dB less than vertical motion and can be left out.

So no bark as in the Rhodes is expected. The map is weak and smooth, and a plain linear pickup is a fair first model, to be checked against a recording: where the strings rest on the curve is unknown.

## Two switches, four pickup settings

Two rocker switches, C/D and A/B, choose the wiring. By the Chicago Electric Piano Company's translated schematics:

| Setting | Pickups |
| --- | --- |
| C + A | centre ("rhythm") alone |
| C + B | bridge ("lead") alone |
| D + A | both, in parallel, in phase: full |
| D + B | both, in antiphase: thin, the low partials cancel |

J. Donald Tillman's description of his D6 can be read with the last two swapped. The translators also note that Hohner changed the switching during production. The engine should therefore offer the **four sounds by name**, and leave the letters to the interface.

In parallel, two equal source impedances average the two signals, so "both" is about half the sum (*derived*). With weights per mode, the four settings are four weight vectors: $w^c$, $w^b$, $\tfrac12(w^c + w^b)$ and $\tfrac12(w^c - w^b)$, as long as the pickups are taken as linear. With the nonlinear map each pickup needs its own sum.

## The preamp

From the D6 schematic: a 1 : 15 step-up transformer, a first transistor stage (BC 550C, 51 kΩ collector resistor), the tone network, a second stage (BC 148B), a volume control, on a 9 V battery.

**The tone network** hangs as one chain from the first stage's output to ground. It has four sections in series, and each switch shorts one of them out when its tab is **off**:

| Section | Parts | Character (*derived*) |
| --- | --- | --- |
| Soft | 30 kΩ ∥ 0.1 µF | low-pass, 53 Hz |
| Medium | 10 kΩ ∥ 15 nF | low-pass, 1.06 kHz |
| Treble | 2 H ∥ 4.7 nF | resonance at 1.64 kHz |
| Brilliant | 0.6 H | rises with frequency |

With all four off the signal is shorted to ground: the instrument is silent, as the owner's manual says.

The output follows the chain's **total** impedance $Z = \sum Z_i$ against the source. While $Z$ stays well below the source's impedance, the sections' contributions **add**. They do not multiply, although [G13] emulates the network by a cascade of filters. The sum also has a sign: around 3 kHz the *treble* section is capacitive and *brilliant* inductive, so together they are **quieter** there than either alone (*derived* from an ideal calculation with a 51 kΩ source). The model should be the network itself: one linear filter per switch setting, sixteen in all, computed from the parts.

**The rest is nearly clean.** Without the tone network [G13]'s circuit simulation is flat but for a gentle shelf at each end (−3 dB at 130 Hz, +3 dB at 4 kHz). Distortion measured on the instrument is 1 % at 400 mV, normal chord playing, and 3.6 % at rare fortissimo peaks. The pickup's own impedance changes its response by less than 1 dB. Noise and hum are considerable: the electronics are unshielded.

What players know as a distorted Clavinet comes from amplifiers and effects after it ([[e-021-external-valve-amplifier|E-021]]).

## Sources

- **[G13]** L. Gabrielli, V. Välimäki, H. Penttinen, S. Squartini, S. Bilbao, "A digital waveguide-based approach for Clavinet modeling and synthesis", *EURASIP J. Adv. Signal Process.* 2013:103 (open, CC BY). Measurements on one D6. Some of its note names do not match the frequencies given with them ("A2" at 116.5 Hz, "D2" at 77.78 Hz); this page trusts the frequencies.
- Hohner, *Clavinet D6 owner's manual*, as transcribed at clavinet.com.
- Hohner schematics of the D6 and E7 with translations by the Chicago Electric Piano Company (2015), chicagoelectricpiano.com; the same company's notes on the tone controls. They mention units with 15 µF where the drawing has 10 µF.
- J. D. Tillman, "Clavinet Resources" (1999/2004), till.com.
- Apple, *Logic Pro Instruments* manual, on the D6's history and its faults: a product manual, used for the sticky tips only.
- **Not read:** L. Remaggi et al., "A pickup model for the Clavinet", DAFx-12 (open, but the server did not answer), which has the magnetic simulations; S. Bilbao, M. Rath, "Time domain emulation of the Clavinet", 128th AES Convention, paper 8014 (2010); L. Gabrielli et al., ICMC 2011. No Hohner service manual was found.

**Unknown:** string lengths, gauges and tension; the pickups' positions; the tangent's travel, stiffness and mass; release times; how far pressure bends the pitch; the mute's effect; the transformer's and pickups' inductance.
