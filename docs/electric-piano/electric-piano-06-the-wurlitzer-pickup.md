---
title: "Electric piano 06 — The Wurlitzer pickup: a charged comb shared by all reeds"
---
# Electric piano 06 — The Wurlitzer pickup: a charged comb shared by all reeds

> [!tip] Builds on
> [[electric-piano-04-the-rhodes-pickup|04 The Rhodes pickup]] (the same idea, magnetically), [[electric-piano-05-the-wurlitzer-reed|05 The Wurlitzer reed]]. Next: [[electric-piano-07-dampers-pedal-and-noises|07 Dampers, pedal and noises]].

The Wurlitzer's pickup is **electrostatic**. One metal plate shaped like a comb runs along the whole reed bar, held at a DC voltage of over a hundred volts by the instrument's power supply (*about*; the value differs between models, check the schematic). The reeds are grounded, and each reed's tip vibrates in a slot between two teeth of the comb. Reed and plate form a small capacitor whose capacitance $C(x)$ depends on where the tip is.

## Capacitance against position

With the plate at voltage $V_b$, the charge on reed $k$'s capacitor is $q_k = C_k(x_k)\,V_b$, and the current it draws is

$$
i_k(t) = V_b\,\frac{d\,C_k\big(x_k(t)\big)}{dt} = V_b\,C_k'(x_k)\,\dot x_k .
$$

This is the same structure as the Rhodes pickup ([[electric-piano-04-the-rhodes-pickup|page 04]]), with charge for flux: the derivative of a **static map** of the tip position. The capacitance is largest when the tip lies in the plane of the plate, where it faces the slot's sides most fully. It falls as the tip moves up or down out of the slot, and levels off at a small stray value when the tip is well outside. $C_k(x)$ is therefore **bell-shaped** about the plate's plane too, and everything said about the Rhodes follows:

- A reed resting **in the plate's plane** gives a strong **second harmonic** at small amplitude.
- A reed resting **off the plane** gives a strong **fundamental**.
- A **large swing** carries the tip out of the slot. There the capacitance flattens out, so its slope changes abruptly, and the output gains strong, edgy harmonics: the Wurlitzer **growl** at forte, harder-edged than the Rhodes bark because the slot's edges are sharper than a magnet's field (*a plausible reading, to be checked against measurement*).

The rest position relative to the plate is set by the reed's bend and the plate's height. It is the Wurlitzer's equivalent of Rhodes voicing, and it drifts on old instruments.

## One plate for all reeds

All reeds share the plate, so their currents simply **add** on one node, which feeds the preamp through the bias network. As with the Rhodes, the engine evaluates $C_k(x_k)$ per key, sums, and differentiates once:

$$
i(t) = V_b\,\frac{d}{dt}\sum_k C_k\big(x_k(t)\big) .
$$

Two effects of the shared plate go beyond this first model:

- **The plate voltage is not quite constant.** $V_b$ is fed through a large resistor, and the plate node has a finite impedance, so when many reeds move the plate's voltage moves too. That couples the reeds electrically: each reed's output depends slightly on the others. It is expected to be small; a circuit simulation of the bias network, from the schematic, would show its size before anyone measures it.
- **The node is high-impedance.** It picks up hum and noise easily, and the bias resistor and the plate's capacitance form a **high-pass** that sets the low end. Both belong to the circuit model of the preamp's input ([[electric-piano-08-preamp-amplifier-and-speaker|page 08]]).

## Forms for $C$

The choices are those of page 04: a field model of a strip moving in a slot (parallel-plate and fringing terms), a fitted per-key bell with a cheap antiderivative, or a table. A per-key bell from a small family is the likely start. Its width is set by the slot's geometry, its centre by the reed's rest position, and its floor by the stray capacitance. That floor is what makes the Wurlitzer's map flatten more abruptly than the Rhodes'.

## Rhodes and Wurlitzer pickups side by side

| | Rhodes | Wurlitzer |
| --- | --- | --- |
| Transducer | magnet and coil, one per tine | charged comb, one for all reeds |
| Static map | flux $\Phi(x)$ | capacitance $C(x)$ |
| Output | voltage $-N\,d\Phi/dt$ | current $V_b\,dC/dt$ |
| Voicing | pickup position relative to the tine | reed rest position relative to the plate |
| Shared electrics | pickup network, resonant low-pass | bias network, high-pass, plate coupling |
| At forte | bark: rounder | growl: edgier |

## What we have now

Both instruments now produce their raw signal: one static map per key, summed and differentiated. What follows is about stopping notes, then the electronics after the pickup.
