---
title: "H-009 — The resistance wire of each key contact"
---
# H-009 — The resistance wire of each key contact

**Status:** open · **Scope:** rust, data · **Depends on:** H-002

**What:** Every key contact feeds its busbar through a resistance wire whose value depends on key and drawbar (*tapering*). The engine gives all contacts the same one.

**Why:** The levels of the wheels come from the service manual's Table V, which was measured without these wires. Through keys and drawbars, organs measure otherwise. Mean per group in decibels against wheels 25–36, tone control full (for the C-3 of 1973 and the factory's curve corrected from the middle position; for the curve that position is an assumption):

| Wheels | 13–18 | 37–43 | 49–54 | 61–66 | 73–78 | 79–84 | 85–91 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| factory's curve | −4 | −4 | −5 | −7 | −9 | −11 | −14 |
| C-3, 1959, recapped | −4 | 0 | −6 | −5 | −9 | −13 | −15 |
| RT-3, 1960, old capacitors | −3 | −1 | −9 | −13 | −16 | −18 | −18 |
| C-3, 1973 | −4 | −1 | −2 | −2 | −3 | −4 | −8 |
| engine | +2 | −2 | −4 | −8 | −14 | −19 | −24 |

The engine is 6 to 16 dB too dark from wheel 85 up, and about 5 dB too loud at wheels 13–18, which these tables read at 16′. Nothing was changed yet: a new curve per wheel would hide that the cause belongs to the contact.

**Sources:** K. Zissis' tables and the tapering scheme ([C. Meyer](https://meyer-musik.de/hammond/techinfo.html): `Kons_TG_Tapering_data.XLS`, `KeyboardTapering.pdf`), with wires from 10 to 100 Ω.

**To do:** resistance per key and drawbar in the busbar network; derive the busbars' load from the tables (now an estimate); wheel levels from the generator's own voltages; check against the table above.

**Done when:** The engine is inside the spread of the measured organs in every group.
