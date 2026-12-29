---
title: "T-134 — The electric grand (Yamaha CP-70/80): sources, an explanatory page and the decisions"
---
# T-134 — The electric grand (Yamaha CP-70/80): sources, an explanatory page and the decisions

**Status:** open (proposed) · **Scope:** docs, spec, piano · **Depends on:** —

**Read for that:** [[electric-piano-00-overview|Electric piano 00]] (*Is a Yamaha CP-70 or CP-80 an electric piano?*), [[electric-piano-11-models-relatives-and-ageing|Electric piano 11]], [[spec-001-physical-piano|Spec 001]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[t-096-piano-from-published-physical-measurements|T-096]].

**What:** The CP-70 (73 keys) and CP-80 (88 keys) are pianos with hammers and strings, heard through piezo pickups instead of a soundboard. They become a variant of the piano, not of the electric piano (maintainer, 2026-12-24). Before anything is built:

1. **Find the facts**, from the owner's and service manuals first: strings per note and the breaks between them, wound strings, string lengths and gauges, hammer covering, dampers, how many pickups there are and where they sit, tone controls with frequencies and gains, tremolo, outputs, differences between the CP-70, 70B, 80, D and M.
2. **Write the explanatory page**, *Piano 15*, in the style of the [[piano-00-overview|piano series]]: what stays the same as in a grand, what the short bass strings and the missing soundboard do to pitch, decay and coupling, and how a piezo pickup turns the force of the string into a signal. Every number is marked as measured, published, derived or assumed.
3. **Add the variant to Spec 001**, with its controls and what they mean for the acoustic piano's.

**Known so far**, from [Wikipedia](https://en.wikipedia.org/wiki/Yamaha_CP-70) only (read 2026-12-24), to be checked against the manuals: built 1976–1985; no soundboard; piezo pickups on the harp casting; longest bass strings about 68 cm; fewer strings than a grand; balanced stereo outputs; the B model has an effects loop, the D models a graphic equaliser, the M models MIDI. **Not found yet:** strings per note, pickups per string or group, hammer covering, tone controls, tremolo. Service manuals and a parts list are offered on elektrotanya.com and similar sites (not opened). The operating manuals of the CP-70B and CP-80 are on ManualsLib; the few pages tried so far returned little or no text, the others (specifications, controls, tremolo, tuning) are still to be read.

| | To decide | Recommendation |
| --- | --- | --- |
| D1 | Which instrument is the reference? | CP-80: all 88 keys; the CP-70's range as a second model or a key range, if the scale is the same |
| D2 | Where does it live? | A model of the piano instrument with the physical engine and the piano's parameter list (ADR-0010), no new instrument |
| D3 | Name in the product | **Electric Grand** (`electric-grand-1`), as neutral as the names of T-096 and Spec 006. "Yamaha" and "CP" appear in pages and sources only |
| D4 | First model without recordings? | A free CP80 set exists ([[t-135-electric-grand-data-and-measurements\|T-135]]): start from published values, then fit to it |
| D5 | The sound in the room? | No: only the pickups' signal, as on the instrument's outputs |
| D6 | When? | After the piano's open points on the bridge ([[t-126-bridge-and-radiation-per-key\|T-126]], [[t-129-exact-block-wise-bridge\|T-129]]), since both change the same code; T-134 and T-135 can start any time |

**Done when:** The page exists, with a table of values and their sources and a list of what could not be found; statements on Electric piano 00 and 11 are corrected where they differ; the maintainer has decided D1–D6; Spec 001 names the variant.
