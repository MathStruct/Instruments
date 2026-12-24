---
title: "C-004 — Guitar amplifier and spring reverberation"
---
# C-004 — Guitar amplifier and spring reverberation

**Status:** in progress: built and tested (2026-12-23), review pending ([[c-002-check-against-real-organs|C-002]]) · **Scope:** rust, dsp · **Depends on:** [[c-001-two-organs-from-their-circuits|C-001]]

**What:** Two additions to `crates/combo-organ`, for both organs, both off in a new organ:

- **Spring reverberation** inside the organ: on/off, medium/long (tab organ), depth.
- **Guitar amplifier** with speakers, after the Vox AC30/6 with treble and bass controls, the usual partner of these organs: volumes of the normal and the brilliant channel, bass, treble, cut. The organ plays through both channels at once.

New settings to experiment with: `spring-ring`, `spring-speed`, `amp-input`, `amp-sag`, `speaker` (0 is the signal at the speaker terminals, for a cabinet simulation of one's own).

## How the springs work

| Part | Source |
| --- | --- |
| Equations, parameters and effect of the magnets | M. van Walstijn, *Numerical Calculation of Modal Spring Reverb Parameters*, [DAFx 2020](https://pureadmin.qub.ac.uk/ws/files/219698629/DAFx2020_paper_18.pdf) (CC BY 3.0), fitted there to a measured Accutronics tank |
| Driver and recovery stage, switches | Farfisa drawing SE-15 |
| Number of springs: two (drawbars), three (tabs) | drawings of the Continental 300 and SE-15 |

`spring.rs` finds the vibration modes of the helical spring and runs them as a bank of resonators at half the sample rate. The paper gets its modes from a large matrix; here the ends of the spring are added as conditions to a series of sines, and the modes below any frequency are counted (Wittrick–Williams), so none is missed. This takes about 0.6 s once per program, when the first organ is created.

The drawbar organ on which C-001 is based had no reverberation. The larger model's drawing has it at the output, but gives no usable part values, so there the electronics around the tank are left out.

## How the amplifier works

`amp.rs` runs at four times the sample rate. Valves are curves from Koren's formulas (`valve.rs`); everything between them is solved from the drawing. Slow voltages move with the signal: cathodes, coupling capacitors charged by grid current, and the supply. There is no negative feedback in this amplifier, so the impedance of the speakers shapes the sound.

Drawings read as facts, nothing copied: OS/010 (1961) and OS/013 (1969), and EME's redrawing, all from [voxac30.org.uk](https://www.voxac30.org.uk/vox_ac30_top_boost_integrated.html).

## Checked, with nothing fitted

| | Model | Printed |
| --- | --- | --- |
| Output valves' cathode at rest | 10.5 V | 10 V |
| The same at full power | 11.9 V at 32 W | "12.5 V at 30 watts" |
| Phase inverter's anodes | 224 V | 230 V |
| Tone stage's anode, cathode | 196 V, 1.40 V | 180 to 190 V, 1.66 V |
| Input stage's anode | 180 V | 170 V |
| Organ's reverberation stages, anode, cathode | 133 V, 1.0 V | 145 V, 1.3 V |
| Spring's transition frequency | 4300 Hz | 4.3 kHz (figure 6 of the paper) |
| Spring's modes below 20 kHz | 1064 | 1009 |

- The modes agree with the same equations solved as a matrix in numpy (six frequencies to 0.03 %, and the counts below 4.3 and 6 kHz).
- Aliases of a 3.1 kHz tone at heavy overdrive stay below −50 dB, up to 2.9 kHz.
- No allocation while playing, the same output for any block size, safe at 44.1, 48 and 96 kHz.
- `drawbars.wav` and `tabs.wav` of C-001 are unchanged with both additions off (at most one step of the 24-bit file).

## Speed

This cloud machine, 48 kHz, blocks of 64, all keys, reverberation and amplifier on: median 17 % (drawbars) and 14 % (tabs) of the block's time, 99.9th percentile 19 to 20 %. The demonstration pieces take 4.5 % and 7.2 % of a core. Missed deadlines were not counted. The Raspberry Pi 3 is not measured.

## Estimated

The most audible first:

- **speakers:** only 6.4 Ω, 75 Hz and the range 75 to 5000 Hz are the maker's figures (for today's Celestion Blue, taken from search results; the data sheet itself could not be opened). The peak at 2.7 kHz, the loss of bass through the open back, the coil's inductance and both Q are estimates
- level of the reverberation, and how far the organ is turned up into the amplifier
- lengths of the second and third spring (13 % longer, 11 % shorter); the tank of either organ is not known, the paper's is another one
- decay of the springs at high frequencies: read from the paper's figure 6, which shows half of what its equation gives
- supply (120 Ω), output transformer (25 Hz to 25 kHz, 7 % loss), grid current (2 kΩ), taper of the controls

**Left out:** the amplifier's vibrato channel; hum and noise; distortion in the reverberation's own valves; charging of the coupling capacitors before the output valves' stage; leakage inductance.

## Try it

`cargo run --release -p instruments-combo-organ --example render` also writes `drawbars-amp.wav` and `tabs-amp.wav`: the riff with the springs alone, through the amplifier softly, turned up, and turned up with the springs.

**Done when:** C-002 has reviewed it.
