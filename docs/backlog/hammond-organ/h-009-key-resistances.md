---
title: "H-009 — The wires of the key contacts, and the high wheels"
---
# H-009 — The wires of the key contacts, and the high wheels

**Status:** in progress: built and tested (2026-12-23), independent review pending ([[h-003-review-and-listening|H-003]]) · **Scope:** rust, data · **Depends on:** H-002

**What:** Through keys and drawbars the engine was 6 to 16 dB too dark from wheel 85 up and about 5 dB too loud at wheels 13–18. Two causes, both removed:

1. **The wires.** Every manual contact has its own resistance, 10 to 100 Ω, by key and drawbar (*tapering*); the engine gave all the same. This was the error in the bass, and it changes the balance of the drawbars over the keyboard. It is not the error in the treble: those tables were measured through 24 Ω.
2. **Table V.** The levels of the high wheels came from the service manual's table, taken without key wires. There the busbar loads the generator's filters, from wheel 44 up. The levels now come from the open generators of ten consoles.

**The chain now:** open voltage of the wheel → 24 Ω / (wire + 6 Ω from wheel 44 up) → preamplifier. The 6 Ω is derived: without it the chain is a steady 1.3 to 2.6 dB louder from wheel 44 up than five tables of three organs.

**Check** against levels through the keys, in decibels against wheels 25–36, tone control full (for the C-3 of 1973 and the factory's curve corrected from the middle position; for the curve that position is an assumption). Not all of it is independent: the C-3 of 1959 and the RT-3 entered the 6 Ω, and both C-3s are among the ten consoles. The factory's curve entered nothing.

| Wheels | 13–16 | 37–43 | 49–54 | 61–66 | 73–78 | 79–84 | 85–91 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| factory's curve | −5 | −4 | −5 | −7 | −9 | −11 | −14 |
| C-3, 1959, recapped | −5 | 0 | −6 | −5 | −9 | −13 | −15 |
| RT-3, 1960, old capacitors | −3 | −1 | −9 | −13 | −16 | −18 | −18 |
| C-3, 1973 | −5 | −1 | −2 | −2 | −3 | −4 | −8 |
| engine before | +2 | −2 | −4 | −8 | −14 | −19 | −24 |
| **engine now** | −4 | 0 | −3 | −4 | −8 | −9 | −11 |

The engine is inside the spread of these organs in every group and 2 to 4 dB brighter than the factory's curve at the top.

**Old capacitors:** eight consoles with their old wax capacitors are 5 to 8 dB darker above wheel 55. That is the setting `old-capacitors`; `taper` scales the wires ([[h-008-settings-to-experiment|H-008]]).

**Default:** the maintainer decided on 2026-12-23 to keep the new, brighter sound.

**Still open:** the busbars' load is an estimate (now 0.6 Ω; that it is small fits the tables); the pedal wheels 1–12 keep their level from Table V, because their open voltage collapses under load; the lower manual is taken to have the same wires.

**Sources:** K. Zissis' tables and C. Meyer's tapering scheme ([technical information](https://meyer-musik.de/hammond/techinfo.html): `Kons_TG_Tapering_data.XLS`, `KeyboardTapering.pdf`). They agree on 545 of 549 contacts.

**Done when:** H-003 has reviewed it.
