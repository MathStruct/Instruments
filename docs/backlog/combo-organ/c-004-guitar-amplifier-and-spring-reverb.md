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

## Replaced by sources, 2026-12-26

| Value | Before | Now | Source |
| --- | --- | --- | --- |
| speakers' response, 200 Hz to 10 kHz | a peak at 2.7 kHz, up to 10 dB off below 8 kHz | dip at 1.4 kHz, plateau from 2 to 4 kHz; 0.8 dB off on average | curve in the [data sheet of the Celestion Blue](https://www.parts-express.com/pedocs/specs/294-2208--g12-blue-spec-sheet.pdf), 8 Ω, today's production |
| the organs' springs | 1 and 1.13; with three also 0.89 | 33 and 41 ms; with three also 37 ms | table for Accutronics tanks of types 4 and 9 at Amplified Parts, known from search results only (the page refuses automated visits); the maker's own page says 34 and 41 ms |

The sound is brighter through the amplifier, and with two springs the echoes lie further apart. The amplifier's level was set so that the presets peak as high as before. The maintainer compared both and decided to keep the new sound (2026-12-26).

**Check of the springs:** an [impulse response of a Fisher K-10](https://freesound.org/people/derickgtwk/sounds/528139/), a valve reverberation unit of the 1960s (derickgtwk, CC0, analysed as Freesound's MP3 preview). Its two springs answer after 30.5 and 39 ms at 1 kHz, 32 to 33.5 and 42.5 ms at 2.5 kHz, and again after three and five times that. The model: 26 and 32 ms at 1 kHz, 31.5 and 39 ms at 2.5 kHz. Decay in 1/s:

| | 1 kHz | 2.5 kHz | 4 kHz | 6 kHz |
| --- | --- | --- | --- | --- |
| K-10 | 2.3–2.7 | 2.7–3.1 | 3.1–3.7 | 3.7–4.4 |
| model | 3.2 | 4.3 | 6.0 | 10–11 |

The engine keeps the paper's decay: it belongs to the same spring as its other parameters, and how the K-10 was recorded is not known. If its even decay is typical, the reverberation should ring longer at high frequencies.

## Estimated

The most audible first:

- **speakers:** the loss of bass through the open back, the coil's inductance and both Q
- level of the reverberation, and how far the organ is turned up into the amplifier
- which tank either organ has: the common ones of Accutronics are taken
- decay of the springs at high frequencies: read from the paper's figure 6, which shows half of what its equation gives. The K-10 below falls more evenly
- supply (120 Ω), output transformer (25 Hz to 25 kHz, 7 % loss), grid current (2 kΩ), taper of the controls

**Left out:** the amplifier's vibrato channel; hum and noise; distortion in the reverberation's own valves; charging of the coupling capacitors before the output valves' stage; leakage inductance.

## Try it

`cargo run --release -p instruments-combo-organ --example render` also writes `drawbars-amp.wav` and `tabs-amp.wav`: the riff with the springs alone, through the amplifier softly, turned up, and turned up with the springs.

**Done when:** C-002 has reviewed it.
