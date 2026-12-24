---
title: "E-007 — Spike: a string with a moving termination for the Clavinet"
---
# E-007 — Spike: a string with a moving termination for the Clavinet

**Status:** done (2026-12-24) · **Scope:** julia, rust, dsp, epiano · **Depends on:** [[e-002-clavinet-explanatory-pages|E-002]]

**Read for that:** the Clavinet pages of [[e-002-clavinet-explanatory-pages|E-002]], [[t-042-hammer-contact-onset|T-042]], [[t-098-digital-waveguide-piano|T-098]], [[t-058-physical-strings|T-058]].

**What:** The Clavinet's string changes length when the tip lands and when it leaves, which the piano's fixed modes do not cover. Compare in Julia, against a fine finite-difference reference:

1. **Two modal sets** (held and released) with a projection of the state at each change;
2. a **digital waveguide** with a switched termination (Gabrielli et al. 2013);
3. held modes with a **fitted excitation**, and a fitted release transient.

Judge the attack, the release, repeated notes, stability and energy at the switch, and the cost in Rust.

**Done when:** A recommendation with error, stability and cost figures for all three, and what it means for the model file ([[e-008-model-file-formats|E-008]]).

## Outcome (2026-12-24)

`julia -t5 --project=training training/scripts/e007_clavinet_string.jl` (about 40 s) for the sound, `cargo run --release -p clavinet-string` for the cost.

**Reference.** A stiff, lossy string over its whole length in finite differences, with pinned ends, a yarn at the pin end, and a rubber tip and an anvil as springs at one point; 1.5 MHz for F1 and D3, 6.1 MHz for F5, whose contact needs it. Without losses the energy, springs included, drifts by less than $3\cdot10^{-10}$ both free and on the resting tip (checked at a quarter of these rates). Compared at the 21 % pickup, in velocity, everything limited to 18 kHz, for strikes of 1, 2 and 4 m/s and key lifts of 1 and 5 m/s.

> [!warning] Assumed, not measured
> String lengths (0.60, 0.50, 0.25 m), masses, tip and anvil stiffness, travel (1 mm), losses and the yarn. The tip is assumed to be pressed on with twice the string's own pull. Only the inharmonicity and the length ratio come from the paper ([[electric-piano-18-the-clavinet-pickups-and-preamp|Electric piano 18]]). The comparison says which **method** follows the same physics, not how a Clavinet sounds.

**Error against the reference**: RMS of third-octave levels down to −50 dB, in dB; range over three strings (F1, D3, F5) with three pairs of strike and lift each. The first column is what the reference changes by when its step doubles.

| Part | Reference's own | Modal, end moved as in the reference | Modal, end moved by a rule | Waveguide, end moved as in the reference |
| --- | --- | --- | --- | --- |
| Attack, 50 ms | 0.0–0.2 | **0.5–1.3** | 2.4–6.8 | 3.5–6.3 |
| Held, 0.1–0.3 s | 0.0–1.0 | **0.7–5.7** | 3.4–9.6 | 6.9–10.0 |
| Release, 50 ms | 0.2–1.4 | **0.8–6.2** | 2.8–11.1 | 7.0–22.9 |

1. **Two modal sets with projection follow the reference best.** Weakest at F1 (3.4–6.2 dB after the attack); why is open. With the end at rest, the projection at release keeps the kinetic energy to $10^{-4}$; energy with a moving end was not checked. The modes themselves cannot grow.
2. **Repeated notes work.** Struck again 20 ms after key-up, the released modes are projected back onto the held ones, less the straight line to the tip; what moves on the pin side is dropped. Error 0.4–1.8 dB; starting the string from rest gives 3.4–6.8 dB. One case per string.
3. **Two details matter.** The end's own position and speed belong in the projected state, its speed also in the output (without them the release at F5 was about 5 dB worse in two of three cases; run by the reviewer on the version before the last fixes, not part of the script). And the stiff string bends round the anvil, which shortens the vibrating length by half its bending length $\kappa/c$ (2 mm of 600 at F1, *derived*); without that the waveform error of the held F1 rose from 0.4 to 1.4.
4. **The end's motion is the weak point.** The rule tried (tip spring against the string's static pull and wave resistance, one state per key) costs about 1–6 dB in the attack. In the middle the string leaves the key 0.4 ms later than the rule says. In the treble the string *follows* the rising tip for about 2 ms and is not let go at once.
5. **A fixed release state** in place of the projection: 3.7–6.5 dB for the state of one moment, 3.9–7.9 dB for the mean state, against 1.2–5.0 dB projected. At F1 it makes no difference, at D3 and F5 it is clearly worse, since the state depends on the moment of release. That is candidate 3, for the release only; a fitted excitation for the attack was **not** tried, because the attack driven by the end's motion needs none.
6. **The waveguide** is a simple version of my own, not the paper's filter design; a better one would come closer. With 32 equal allpasses the highest F1 partials below 5 kHz are still off by several per cent in frequency (7.5 % at most by the reviewer's calculation, without the loss and delay filters); D3 needs the 32, F5 one. After release its lumped filters no longer fit the longer string.

**Cutting the projection short** to a band around equal wavelengths ($m \approx 1.19\,n$): 8 modes to each side drop −25 to −32 dB of the velocity, 16 drop −33 to −41 dB.

**Cost** (Ryzen 7 7800X3D, one core, 48 kHz, 64-sample blocks, AVX-512 through `pulp`; median, slowest batch in brackets):

| String | Released modes to 16 kHz | Modes, ns per sample | Waveguide at 1×, ns per sample | Projection, ns per release |
| --- | --- | --- | --- | --- |
| F1 | 147 | 43 (59) | 44 (58), 32 allpasses | 2540 (2700) |
| D3 | 101 | 24 (32) | 48 (62), 32 allpasses | 1130 (1250) |
| F5 | 26 | 6.8 (8.5) | 2.0 (3.4), 1 allpass | 130 (130) |

The lowest string as modes takes 0.2 % of a core. A full projection takes 2.5 µs of a block's 1333 µs, so ten keys released at once cost about 2 % of one block (*derived*). Only the product at release was timed; setting up the matrix, the way back at a repeated note and a real chord were not. The waveguide timed here is simpler than the one compared, which also runs at 4×; that one would cost more and was not timed. No deadlines were counted. **Raspberry Pi 3: not measured** (no access from the session).

> [!note] Superseded in part (2026-12-24)
> [[e-010-clavinet-reference-model|E-010]] computes the whole string as **one** set of modes with the tip as a contact. That follows the same reference more closely in most cases (not in the treble's repeated note) and needs no projection. But in the spikes it costs 9 to 14 times as much per sample as the released modes here, so the proposal there is to compute the contact only when it is needed, and modes of the resting string otherwise.

**Recommendation.** Two modal sets with projection both ways, driven by the end's motion, with the full matrix. The tip's motion deserves its own small contact model (tip spring, anvil, string force from the modes themselves), checked against this script; the rule above is the fallback. That belongs to [[e-010-clavinet-reference-model|E-010]] and [[e-012-clavinet-engine|E-012]].

**For the model file** ([[e-008-model-file-formats|E-008]]): per key the held modes (frequency, decay, weight per pickup), the released modes (the same), the two lengths, and the tip and anvil parameters. The matrix has a closed form and need not be stored. Fitted transients are not needed.

**Review.** Codex (gpt-6.2-sol). Fixed after it: the fixed-release state had been overwritten in place; the F5 reference had not converged (contact now conserves energy, finer step); the waveguide was sampled down without a filter and timed in another configuration; several statements went further than the runs. A second pass confirmed the fixes and corrected wording. **Gap:** a second independent family has not seen it (Gemini's allowance was used up until 2026-12-27).
