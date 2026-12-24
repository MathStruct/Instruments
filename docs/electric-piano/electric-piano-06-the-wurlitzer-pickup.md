---
title: "Electric piano 06 — The Wurlitzer pickup: a charged comb shared by all reeds"
---
# Electric piano 06 — The Wurlitzer pickup: a charged comb shared by all reeds

> [!tip] Builds on
> [[electric-piano-04-the-rhodes-pickup|04 The Rhodes pickup]] (the same idea, magnetically), [[electric-piano-05-the-wurlitzer-reed|05 The Wurlitzer reed]]. Next: [[electric-piano-07-dampers-pedal-and-noises|07 Dampers, pedal and noises]].

The Wurlitzer's pickup is **electrostatic**. One metal plate shaped like a comb runs along the whole reed bar, held at a DC voltage by the instrument's power supply: 150 V in the 200A, 160–170 V in the 200 ([[electric-piano-15-parameters-and-sources|page 15]]). The reeds are grounded, and each reed's tip vibrates in a slot between two teeth of the comb. Reed and plate form a small capacitor whose capacitance $C(x)$ depends on where the tip is.

## Capacitance against position

With the plate at voltage $V_b$, the charge on reed $k$'s capacitor is $q_k = C_k(x_k)\,V_b$, and the current it draws is

$$
i_k(t) = V_b\,\frac{d\,C_k\big(x_k(t)\big)}{dt} = V_b\,C_k'(x_k)\,\dot x_k .
$$

This is the same structure as the Rhodes pickup ([[electric-piano-04-the-rhodes-pickup|page 04]]), with charge for flux: the derivative of a **static map** of the tip position. The capacitance is largest when the tip lies in or near the slot, facing its sides most fully. It falls as the tip moves up or down out of the slot, and levels off at a small stray value when the tip is well outside. $C_k(x)$ is therefore roughly **bell-shaped** too, and what was said about the Rhodes carries over. It need not be symmetric: the reed's section is not, and a finite-element model shows a deeper fall on one side, with the maximum only near the rest position ([[electric-piano-15-parameters-and-sources|page 15]]). So the map needs an asymmetry parameter, and "centred" below means resting at the map's maximum, not at the middle of the slot:

- A reed resting **at the maximum** of the map gives a strong **second harmonic** at small amplitude.
- A reed resting **off the maximum** gives a strong **fundamental**.
- A **large swing** carries the tip out of the slot. There the capacitance flattens out, so its slope changes abruptly, and the output gains strong, edgy harmonics: the Wurlitzer **growl** at forte, harder-edged than the Rhodes bark because the slot's edges are sharper than a magnet's field (*a plausible reading, to be checked against measurement*).

The rest position relative to the plate is set by the plate: technicians bend its teeth up or down and leave the reed alone, since bending a reed changes its pitch. It is the Wurlitzer's equivalent of Rhodes voicing, and it drifts on old instruments.

## One plate for all reeds

All reeds share the plate, so their currents simply **add** on one node, which feeds the preamp through the bias network. As with the Rhodes, the engine evaluates $C_k(x_k)$ per key, sums, and differentiates once:

$$
i(t) = V_b\,\frac{d}{dt}\sum_k C_k\big(x_k(t)\big) .
$$

Two effects of the shared plate go beyond this first model:

- **The plate voltage is not quite constant.** $V_b$ is fed through a large resistor, and the plate node has a finite impedance, so when many reeds move the plate's voltage moves too. That couples the reeds electrically: each reed's output depends slightly on the others. It is expected to be small; a circuit simulation of the bias network, from the schematic, would show its size before anyone measures it.
- **The node is high-impedance.** It picks up hum and noise easily, and the resistance at the node and the plate's capacitance form a **high-pass**. Its corner is not in the bass but roughly at 1–2 kHz (a first-order estimate from the 200A's schematic and one measured 240 pF, [[electric-piano-15-parameters-and-sources|page 15]]), so it tilts much of the keyboard: well below the corner the input voltage follows $dC/dt$ as above, well beyond it $C$ itself (for small changes of $C$). Both belong to the circuit model of the preamp's input ([[electric-piano-08-preamp-amplifier-and-speaker|page 08]]).

## Forms for $C$

The choices are those of page 04: a field model of a strip moving in a slot (parallel-plate and fringing terms), a fitted per-key bell with a cheap antiderivative, or a table. A per-key bell from a small family is the likely start. Its width is set by the slot's geometry, its centre by the reed's rest position, and its floor by the stray capacitance. That floor is what makes the Wurlitzer's map flatten more abruptly than the Rhodes'.

## Rhodes and Wurlitzer pickups side by side

| | Rhodes | Wurlitzer |
| --- | --- | --- |
| Transducer | magnet and coil, one per tine | charged comb, one for all reeds |
| Static map | flux $\Phi(x)$ | capacitance $C(x)$ |
| Output | voltage $-N\,d\Phi/dt$ | current $V_b\,dC/dt$ |
| Voicing | pickup position relative to the tine | reed rest position relative to the plate |
| Shared electrics | pickup network, resonant low-pass | bias network, high-pass at roughly 1–2 kHz, plate coupling |
| At forte | bark: rounder | growl: edgier |

## What we have now

Both instruments now produce their raw signal: one static map per key, summed and differentiated. What follows is about stopping notes, then the electronics after the pickup.
