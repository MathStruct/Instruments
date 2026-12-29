---
title: "E-010 — Julia reference model of the Clavinet, with a model from published values"
---
# E-010 — Julia reference model of the Clavinet, with a model from published values

**Status:** in progress (one key, without a model file) · **Scope:** julia, epiano · **Depends on:** [[e-002-clavinet-explanatory-pages|E-002]], [[e-007-spike-clavinet-string|E-007]], [[e-008-model-file-formats|E-008]]

**Read for that:** [[electric-piano-21-what-the-sources-contain|Electric piano 21]] (Clavinet), [[electric-piano-model-file|Electric piano model file]], the Clavinet pages of [[e-002-clavinet-explanatory-pages|E-002]], [[e-007-spike-clavinet-string|E-007]] (outcome), [[t-096-piano-from-published-physical-measurements|T-096]].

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

**Cost in Rust** (`cargo run --release -p clavinet-string`; Ryzen 7 7800X3D, one core, 48 kHz, 64-sample blocks, AVX-512 through `pulp`; ns per sample, median, slowest batch in brackets). The port (`spikes/clavinet-string/src/contact.rs`) follows the Julia model to a relative error of $2\cdot10^{-5}$ with single-precision sums (velocity at one pickup, one strike and release per string, every 97th sample), so single precision looks sufficient.

| String | Modes to 18 kHz | Held, 8 yarn points | Free, 8 | Held, 2 | Held, none | E-007's released modes to 16 kHz, no hand-over |
| --- | --- | --- | --- | --- | --- | --- |
| F1 | 157 | 387 (399) | 340 (347) | 176 (184) | 135 (144) | 37 (43) |
| D3 | 109 | 266 (277) | 220 (224) | 144 (148) | 141 (157) | 26 (33) |
| F5 | 29 | 146 (154) | 95 (104) | 98 (102) | 81 (87) | 6.9 (8.6) |

A held F1 takes 1.9 % of this core, and the free string costs 9 to 14 times E-007's released modes, whose code is simpler and whose hand-over is not in that time. E-007's held modes were not timed. Fewer yarn points do not save the bass: 50 to 150 ms after the string has left, the F1 error is 9 dB with one point, 4–5 dB with two, 1.0–2.7 dB with four and 0.3–0.7 dB with eight; sixteen change nothing. At F5 two are enough. The code was not tuned. No deadlines were counted, and **the Raspberry Pi 3 was not measured** (no access from the session).

**Hand-over to cheap modes** (`play(...; settle)`, `resting_modes`). While the key rests, there are two states in which everything is linear: the string presses on tip and anvil, or it is free. In each, string, springs, compliance and yarn together have modes of their own, found numerically once per key. They need no contact and no yarn sums, only one decaying oscillator each, as many as the string has modes (157 at F1). Taking the string's state over is a change of basis, unlike E-007's projection between a shortened and a whole string.

The rule: 5 ms after the key has stopped these modes take over, if the string is in one of the two states. When it would leave that state, which its position at the anvil shows, the contact takes over again for at least 5 ms. Error against the contact at every sample (48 kHz, strikes of 1 and 4 m/s, fingers of 0.3 to 8 N), third-octave RMS in dB:

| String | Its static pull | Attack | Held | After key-up, 50 ms | Struck again 50 ms after key-up |
| --- | --- | --- | --- | --- | --- |
| F1 | 0.17 N | 0.0–0.1 | 0.0–0.1 | 0.0–0.9 | 0.0–0.1 |
| D3 | 0.40 N | 0.0–0.1 | 0.1–0.7 | 0.0–0.8 | 0.0–0.2 |
| F5, without the 2 N finger | 1.83 N | 0.0 | 0.0–0.1 | 0.0–1.5 | 0.0–1.8 |
| F5, 2 N | 1.83 N | 0.3–1.0 | 2.2–3.9 | 1.1–2.9 | 1.2–1.9 |

1. **What is left at F5 comes from the contact's step**, not from the hand-over: with the contact at 192 kHz it is at most 0.14 dB, at 768 kHz at most 0.01 dB (fingers of 3.7 and 8 N).
2. **A finger that presses hardly more than the string pulls** (2 N at F5) makes the string slap in a way that depends on the smallest detail. With a strike of 4 m/s two computations drift apart at any step tried; only the character can be compared there.
3. **How often the contact is needed depends on the finger.** From about 1–2 N at F1 and D3 and 4 N at F5 the cheap modes compute 98–100 % of the held note. With the force E-007 assumed they compute 35–72 % at F1 and 24–54 % at D3: the string lifts off tip or anvil again and again. A finger weaker than the string's pull (F5, 0.5 and 1 N) does not hold it on the anvil at all.

So how hard a key really presses its string decides the sound of a loosely held note, and the cost. It cannot be measured by us; [[e-005-values-from-published-sources|E-005]] derives a range. The owner's manual asks for a firm touch; whether this is the reason is a guess.

**Proposal for the engine:** this rule. Not timed yet: the change of basis (two full matrices per key and state) and the peak when many keys move at once or are held loosely. The matrices are badly scaled in SI units (condition about $10^5$) and need scaling before single precision.

**Open:** strings with overdamped modes, which both model readers accept and the reference refuses to play; the hand-over in Rust; the finger's force; the model file, all keys from published values, the mute slider, pickup combinations, tone network, knock, golden vectors, and clips. The energy a moving key puts in was not checked on its own.

**Review.** Codex (gpt-6.2-sol), two passes. Six findings in the first, all fixed: energy gained when a contact ended, the compliance above, overlapping strokes (now refused), an unfair comparison, a sign error the tests would have missed, rounding at the anvil's edge. The second confirmed the fixes and corrected the comparison's window and several statements here. The port to Rust and the hand-over were reviewed separately; after the latter the rule above replaced a hand-over that had only counted when it was wrong. **Gap:** a second independent family (Gemini's allowance is used up until 2026-12-27).
