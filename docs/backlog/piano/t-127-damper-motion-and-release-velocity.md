---
title: "T-127 — Dampers that move: release speed, position and felt"
---
# T-127 — Dampers that move: release speed, position and felt

**Status:** measured in part; nothing built (2026-12-24) · **Scope:** julia, rust, piano · **Depends on:** T-123 (release velocity)

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Dampers*), [[piano-09-dampers-pedals-sympathetic|Piano 09]], [[t-010-pedals|T-010]], [[t-039-release-fit|T-039]].

**What:** A damper is a switch today: at note-off every partial's decay changes at once to its damped value, and in the half-pedal zone it blends linearly between the two. The same travel applies to every key and partial, and the note-off velocity is ignored. In a real piano the felt comes down over some milliseconds, damps partials with a node at the damper less, and rattles on loud bass strings; the page on dampers already states that a half pedal damps high partials more than low ones.

1. Damper motion: a landing time from the release velocity (fixed default without one).
2. Damping per partial from the damper's position and width, also for partial travel.
3. Small fixed differences of the pedal's bite point between keys.

Measure first on the Salamander release samples and MAESTRO's `after_release` and `half_pedal` contexts (`after_release` is one of the two largest excess errors, +2.0 dB for the measured model): which of the three explains anything?

**Done when:** The measurement decides which parts are built and is written here; `after_release` improves on MAESTRO without a worse isolated release; a slow and a fast release differ; default behaviour without release velocity stays within the golden tolerance or gets a new model version.

## Measured first (2026-12-24, not reviewed)

`training/scripts/t127_dampers.jl`, functions and synthetic tests in `InstrumentsTraining.Piano.Dampers`.

**Release velocity cannot be calibrated on MAESTRO.** In the 30 files looked at (three per year) every note-off is a note-on with velocity 0. Salamander has one release per key and layer, without a speed. A map from release velocity to the damper would be a guess today.

**Partials with a node at the damper: not supported.** On T-039's table (Salamander's `harm*` releases, 15 keys with enough partials), the damped rates of a key's partials do differ in a repeatable way: 45 % of the variance is the same in another release (shuffled partials: −4 to 4 %). But a pattern $c + a \sin^2(n\pi x)$ fitted to two releases removes only 5.3 % of the error in the third. With the partials relabelled alike in all releases of a key, which keeps what repeats and destroys any node pattern, it removes 3.6 % (16–84 %: 1.6 to 5.5), and is as good or better in 20 of 100 draws. The fitted positions jump between neighbouring keys (0.02 to 0.50 of the string). What repeats has another cause, for example the two polarisations or the coupled strings. **Part 2 is not built in this form.**

**The landing: at the note-off, and faster than ours.** MAESTRO, 50 pieces, note-offs with the pedal up, no strike from 0.09 s before to 0.27 s after, partials 60 Hz clear of other notes and 15 dB above the gap beside them before the release. That leaves only **19 releases with 29 partials**, mostly keys 60–74. The engine's render of the same MIDI, measured alike, lands at 0 ms by construction.

| | Start of damping, ms after the note-off | Fall, dB/s | Level after 80 ms | after 240 ms |
| --- | --- | --- | --- | --- |
| Recordings | −25 (−30 to −10) | 85 (71 to 121) | −10.1 dB | −16.2 dB |
| Engine | −5 (−10 to 5) | 42 (42 to 42) | −4.2 dB | −9.9 dB |

16–84 % bounds from drawing releases. The recordings' values include the hall, which can only make the fall look slower. So **a delay after the note-off would make the engine worse**; what is missing is a faster fall.

**MAPS confirms it with more notes** (measured by the electric piano's session, 2026-12-24; one Disklavier upright with ambient *Am* and close *Cl* microphones; `ISOL/NO`, no pedal; median over partials 1–12 below 5 kHz; script run once, not reviewed):

| Keys | Notes, partials (Am / Cl) | Level after 80 ms, dB (Am / Cl) | after 240 ms | Fall 20–80 ms, dB/s | 80–160 ms | 160–240 ms |
| --- | --- | --- | --- | --- | --- | --- |
| 45–59 | 25, 276 / 18, 202 | −7.7 / −10.9 | −29.0 / −30.8 | 107 / 139 | 155 / 138 | 113 / 105 |
| 60–74 | 19, 142 / 15, 117 | −10.0 / −13.5 | −30.6 / −30.9 | 127 / 184 | 153 / 135 | 111 / 93 |
| 75–89 | 18, 46 / 20, 56 | −11.6 / −14.8 | −25.0 / −26.2 | 152 / 148 | 121 / 134 | 47 / 15 |

Fitted with the same `fit_landing` as above (62 and 53 notes), the fall is 144 to 173 dB/s, starting 45 ms (15 to 50; ambient) or 30 ms (25 to 35; close) after the note-off, with 0 to 55 ms over registers and bands; −10 dB is reached 80 to 120 ms after it. Delay, rate and remainder trade off against each other, the two microphone sets of the same piano differ by 15 to 35 ms, and the level already falls slowly before the fitted start: a damper that lands gradually fits the picture, one fixed delay does not. In the table the fall is 107 to 184 dB/s for the first 160 ms. Below key 75 it is only a little slower after that, so it is **one fast fall of about 30 dB, not a short fast stage before the engine's rate**. In keys 75–89 it flattens after 160 ms, close to the background between the partials (−38 to −49 dB); a second stage and the room cannot be told apart there. Release velocities exist in these files but equal the strike's velocity in all 2232 note-offs, so they say nothing.

**What follows.** The engine's damped rate (T-039: T60 1.1–2.7 s, about 42 dB/s here) is about three times too slow against two recorded pianos. T-039 took it from Salamander's `harm*` files, which that library calls *string resonance releases*. A likely reason, not proven: those files hold what is left ringing after a release (other strings, body, room), not the struck string's own damping. That library has no recording of a held note being released, so it cannot settle it.

**Do faster dampers fit the performances?** Not shown. The same MIDI of 50 MAESTRO pieces, rendered with the damped rates ×1, ×2 and ×3 and compared with the recordings by T-066's method (regression over 202 709 frames, dB over one note sounding):

| Context | | ×1 | ×2 | ×3 |
| --- | --- | --- | --- | --- |
| after a release (69 334 frames) | cost | −1.08 | −1.05 | −0.92 |
| | signed | +1.90 | +1.65 | +1.43 |
| silent, nothing held (3 905 frames) | cost | 0.88 | 0.94 | 1.31 |
| | signed | +0.31 | −1.32 | −2.54 |

After a release the engine is less too loud with faster dampers, but the error itself does not fall, and with nothing held it becomes too quiet. T-066's per-piece table looks better for ×2, but only one piece has enough isolated frames, so it says nothing. The case for faster dampers is therefore the decay rate measured on single releases, not this comparison. A likely reason for the silent frames, not checked: the recordings' room and what other strings hold.

**Decision for the maintainer** (default sound and golden vectors change, so a new model version either way):

| | Option | For | Against |
| --- | --- | --- | --- |
| a | A *Damper* control: a factor on the damped rates, default 1 | no licence question, no new model, the player decides | the default stays too slow |
| b | **Recommended:** (a), and a new default of about 3 | matches the decay rate of single releases in both recordings (not the comparison above); the factor is one rounded number, stated as an estimate | whether one number read from CC BY-NC-SA recordings may be compiled in is a question of [[adr-0007-licences-of-data-and-fitted-parameters\|ADR-0007]] |
| c | Leave it until there is a free recording of releases | nothing to decide on licences | releases stay audibly long |

**To hear it:** `t127_dampers.jl listen` writes four phrases to `data/t127/listening/`, each with today's dampers, then 2 and 3 times as fast. In the detached chords the level 0.1 s after the release is 6, 11 and 16 dB below that at the release. With the factor 3 the engine falls at about 126 dB/s and is 10 dB down after 80 ms, as MAESTRO's pianos are and MAPS' after 80 to 120 ms.

Part 1 (a landing time) is a refinement for later: MAESTRO shows none, MAPS up to 55 ms, both without a measured key motion. Part 2 (nodes) is not worth building on this evidence. Part 3 (small differences of the pedal's bite point) has not been looked at.
