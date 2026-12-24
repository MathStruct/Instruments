---
title: "C-001 — Two combo organs, computed from their circuit diagrams"
---
# C-001 — Two combo organs, computed from their circuit diagrams

**Status:** in progress: built and tested (2026-12-23), review pending ([[c-002-check-against-real-organs|C-002]]) · **Scope:** rust, dsp · **Depends on:** —

**What:** `crates/combo-organ` (`instruments-combo-organ`), framework-free, uses only `instruments-dsp`; in neither the plugin nor the app yet. One type, `ComboOrgan`, with two models:

| | `Model::Drawbars` | `Model::Tabs` |
| --- | --- | --- |
| After | Vox Continental, single manual V301H | Farfisa Compact |
| Keys | 49 | 49, and 12 of bass |
| Footages | 16′, 8′, 4′, mixture 2⅔′ 2′ 1⅗′ 1′ | 16′, 8′, 4′ |
| Wave of the dividers | square, rounded by a capacitor for each note | pulse, high for 63 to 78 % of the period |
| Colours | flute (two RC low-passes), reed (none) | nine voices, booster with knee lever |
| Vibrato | on, off | slow or fast, light or heavy |

The names are neutral because "Vox" and "Farfisa" are brands; the rules are those of [[h-005-plugin-and-app|H-005]].

## How it works

| File | What |
| --- | --- |
| `network.rs` | solves any drawing of resistors, capacitors, coils and small-signal stages in real time (trapezoidal rule); `Circuit::response` gives the exact answer for tests |
| `drawbars.rs`, `tabs.rs` | the two drawings, part by part |
| `generator.rs` | twelve oscillators with phase-locked octaves; one band-limited table per pitch |
| `contacts.rs`, `engine.rs`, `settings.rs` | keys, events, values to experiment with |
| `model.rs` | constants, each documented, derived or estimated |

Units are volts, amperes, ohms, farads, henries. The network is linear and passive apart from its amplifying stages, so the trapezoidal rule keeps it stable at every sample rate; tested at 44.1, 48 and 96 kHz. It squeezes the highest frequencies: what the circuit does at 10 kHz happens at 8.9 kHz with 48 kHz sampling.

**What follows from the circuit without being modelled:** chords on the tab organ get quieter per note, because the keys load their busbar; a tab brings its footage to all other voices that are down; the 8′ or 4′ strings change the oboe.

## Sources

Read as facts, nothing copied: Thomas/Vox V301H service manual, figures 13, 20 and 23; N. Dickinson's key schedule for the Continental 300; JMI owner's manual; Farfisa *Compact* drawings SE-10 to SE-15, SE-26 to SE-28, SE-35. All from [combo-organ.com](https://www.combo-organ.com/Schematics/index.htm).

The two Farfisa drawings disagree in two parts of the trumpet's filter: 4.7 kΩ and 2.2 nF in the diagram (used here), 47 kΩ and 8.2 nF on the board. The resistor is a setting. How the flute tabs join the points 10 to 12 of the filter board is read from the wiring diagram SE-35; a note by hand on one copy of SE-26 has it differently for the 4′ flute.

## Checked

- **Voltage:** SE-15 prints 130 mV peak to peak at the amplifier's input for *Bass 16′* on the second C. The model gives 161 mV, 1.9 dB more, with nothing fitted. At the output it gives 1.4 V where 0.7 V is printed, but the drawing does not say how the volume and tone controls stood.
- **Pulse widths:** ln 2 · 150 kΩ · C gives 0.63 to 0.78 of the period for the 60 capacitors in the factory's table. For the note A the printed collector voltages say 0.66 to 0.75, within 0.1 of the model.
- **Contacts:** the wiring rule gives 326 contacts, the number in the schedule.
- **Network in motion** against the exact solution: within 0.05 dB at 110 Hz, 800 Hz and 3 kHz.
- No allocation while playing, the same output for any block size, no alias above −70 dB for the highest key.

## Speed

This cloud machine, 48 kHz, blocks of 64: the pieces take 1.1 % (drawbars) and 3.3 % (tabs) of one core; with all keys down the median is 11 % of the block's time for both, the 99.9th percentile 18 to 28 % (noisy machine). Missed deadlines were not counted. The Raspberry Pi 3 is not measured.

## Try it

`cargo run --release -p instruments-combo-organ --example render -- target/combo-organ trumpet-resistor=47` writes `drawbars.wav` and `tabs.wav`; `-- list` prints the settings.

**Done when:** C-002 has reviewed it.
