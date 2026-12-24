---
title: "E-010 — Julia reference model of the Clavinet, with a model from published values"
---
# E-010 — Julia reference model of the Clavinet, with a model from published values

**Status:** in progress (one key, without a model file) · **Scope:** julia, epiano · **Depends on:** [[e-002-clavinet-explanatory-pages|E-002]], [[e-007-spike-clavinet-string|E-007]], [[e-008-model-file-formats|E-008]]

**Read for that:** the Clavinet pages of [[e-002-clavinet-explanatory-pages|E-002]], [[e-007-spike-clavinet-string|E-007]] (outcome), [[t-096-piano-from-published-physical-measurements|T-096]].

**What:** The string method chosen in [[e-007-spike-clavinet-string|E-007]], tip strike and hold, release with yarn damping, mute slider, two pickups with their switch combinations, linear tone network. A first model from published values, under the same rules as [[e-009-bar-pickup-reference-model|E-009]].

**Done when:** It renders notes, releases, repeated notes and every pickup combination offline; tests cover partial frequencies against the stiff-string law, the pickup comb, and energy that never grows when the termination switches; golden vectors are written; the maintainer has clips.

## One key (2026-12-24)

Built ahead of the model file, since it needs neither [[e-008-model-file-formats|E-008]] nor the spec: `training/src/epiano/ClavinetString.jl`, tests in `training/test/clavinet_string.jl`, comparison with [[e-007-spike-clavinet-string|E-007]]'s reference in `training/scripts/e010_clavinet_compare.jl` (about 10 s with `-t6`).

**A different way than E-007 recommended.** Not two sets of modes with a projection between them, but **one set, that of the whole string from pin to tailpiece**. Tip and anvil are springs at one point, and the yarn is a row of eight dashpots where it lies. Strike, hold, release, a string that follows the rising tip, and a new strike on a moving string all follow from the contact. No rule for the end's motion is needed, which was E-007's weak point.

- **Step:** every mode exactly, for a force that is constant within the step. The force is the springs' energy difference over the way moved.
- **Modes above the highest one** (18 kHz here) still give way under the force. They are kept as one massless spring, from the closed form for a stiff string less the computed modes.
- **Energy:** while the key rests it never grows, also when a contact ends. Without losses it is constant in steady contact and on the free string (to $10^{-9}$ in the test); a step in which the contact ends can lose a little.

**Error against E-007's reference**, same physics and same assumed values, RMS of third-octave levels in dB, range over F1, D3 and F5 with three pairs of strike and lift each (repeated note: one case per string):

| Part | Contact at 48 kHz | at 96 kHz | at 384 kHz | E-007, two sets, end moved as in the reference |
| --- | --- | --- | --- | --- |
| Attack, 50 ms | 0.1–0.4 | 0.0–0.4 | 0.0–0.4 | 0.5–1.3 |
| Held, 0.1–0.3 s | 0.1–1.3 | 0.0–1.4 | 0.1–1.8 | 0.7–5.7 |
| From key-up, 50 ms | 0.2–1.4 | 0.4–1.2 | 0.5–1.3 | not compared |
| From the string's leaving, 50 ms | 0.2–1.4 | 0.4–1.2 | 0.5–1.3 | 0.8–6.2 |
| Repeated note, 50 ms | 0.1–1.3 | 0.2–0.7 | 0.3–1.0 | 0.4–1.8 |

1. **48 kHz is a usable rate for the contact.** Finer steps help in some cases (F5's repeated note 1.3 → 0.7 dB at 96 kHz) and hurt in others (D3's fast strike after key-up 1.4 → 1.8 dB at 192 kHz, which the table leaves out), without a trend. What is left is about the size of the reference's own change with its step (up to 1.4 dB).
2. **Against E-007** the ranges are smaller, but not in every single case: F5's repeated note is worse at 48 kHz (1.3 against 0.4 dB, by the reviewer's calculation). The modes also go to 18 kHz here and to 16 kHz there, so the difference is not the method's alone.
3. **The waveforms** differ by 0.02–0.25 of their size. Why is open.
4. **Two mistakes to avoid** in the engine: the yarn as an extra decay of the modes damped the held note too, and the compliance of an *ideal* string for the modes left out was four times too large at D3.

The held partials of D3 lie 0.3–0.7 cents below the law for a string pinned half a bending length beyond the anvil: tip and anvil give a little. The released note is three semitones lower, and a pickup at a fifth of the speaking part misses the fifth partial.

> [!warning] Assumed, not measured
> The same as in E-007: lengths, masses, tip, anvil, travel, losses and yarn. The comparison shows that the method follows the physics put in, not that it sounds like a Clavinet.

**Open:** the cost in Rust (more modes than the held string has, a contact at every sample, and the yarn's eight sums over all modes, probably the largest part); the model file, all keys from published values, the mute slider, pickup combinations, tone network, knock, golden vectors, and clips. The energy a moving key puts in was not checked on its own.

**Review.** Codex (gpt-6.2-sol), two passes. Six findings in the first, all fixed: energy gained when a contact ended, the compliance above, overlapping strokes (now refused), an unfair comparison, a sign error the tests would have missed, rounding at the anvil's edge. The second confirmed the fixes and corrected the comparison's window and several statements here. **Gap:** a second independent family (Gemini's allowance is used up until 2026-12-27).
