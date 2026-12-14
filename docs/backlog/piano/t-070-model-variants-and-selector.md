---
title: "T-070 — Spike: build the turned-down piano model alternatives as selectable variants and compare them"
---
# T-070 — Spike: build the turned-down piano model alternatives as selectable variants and compare them

**Status:** done (2026-12-13; D1–D6 decided by the maintainer; blinded listening of the finalists pending, Pi CPU measured 2026-12-14) · **Area:** docs, julia, rust, piano · **Depends on:** [[t-067-rust-physical-engine|T-067]] (done), [[t-061-fit-and-validate|T-061]] (done), [[t-022-evaluation-protocol|T-022]] (done), [[t-066-performance-error-measure|T-066]] (done); the convolution soundboard (D4) needs T-017

**Read for that:** [[t-058-physical-strings|T-058]] (*Decisions* D1–D5), [[t-067-rust-physical-engine|T-067]] (D2, D4: model dispatch inside `PianoEngine`), [[t-012-spike-soundboard-radiation-responses|T-012]] (*Why*: double counting; the recommendation), [[t-060-phantom-partials|T-060]] (D1), [[t-029-quality-levels-and-cost-settings|T-029]] (D3), [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[t061-validation|T-061 validation]], [[piano-14-computational-cost|Piano 14]], [[piano-model-file|Piano model file]], [[piano-notes|Piano notes]].

**Why:** every piano task decided between alternatives in its *Decisions* table and built one. The choices were reasoned, but most of the turned-down options were never built and measured: they were rejected on cost estimates, on what the data seemed to say, or to keep a task small. Today's only switch between ways of simulating the piano is the model file's `model` field (`measured-modal` or `physical`, T-058 D4, T-067 D1). The plugin is built with one model (T-067 D2 (a); a model switch in the plugin was option (b), turned down), and `instruments-demos --model <dir>` chooses one for renders. The evaluation tools exist now (T-022's frozen keys, objective scores and blinded listening; T-066's 50 MAESTRO pieces split by context; T-012/T-036's attack error; T-024/T-055's CPU measures). So the alternatives can be measured instead of argued. Where one wins on sound or on cost, it can become a choice for the player.

## What

1. **Inventory** (D1): list every turned-down alternative in the piano tasks' *Decisions* tables that changes how the piano is simulated (not tooling or UI choices). For each: what it is, which task turned it down and why, whether it reuses today's fitted data or needs its own fit, the format change it needs, the cost estimate (Piano 14), and what it could improve (which T-066 context or T-022 measure). Starting list below; the complete list is *Inventory* after the decisions.
2. **The selector** (D2, D3): how a variant is chosen, in the engine and for renders, and which combinations are valid.
3. **Build and measure the first group** (D4, D5): the cheap ablations first, then one real alternative, each scored the same way.
4. **Decide what stays** (D6): each variant is kept, offered to players, or removed, and the result goes on this page and in `docs/evaluation/`.

### Starting inventory

| Part | Built (where) | Turned down (where) | Same data? | Notes |
| --- | --- | --- | --- | --- |
| Whole model | `physical` refined by T-061; plugin ships `measured-modal` | — (both exist; plugin default open until T-061's listening test) | separate model dirs | the selector exists for renders only |
| Soundboard | modal, 334 modes, 11 low modes coupled both ways (T-058 D1 a) | (b) feed-forward only, no reactive board feedback; (c) convolution with a rendered stereo response (needs T-017) | (b) yes, coupling off; (c) needs a fitted response | on `measured-modal` the board is in the per-mic gains: adding one counts it twice (T-012) |
| Strings and bridge | full passive coupling of 1–3 strings × 2 polarisations (T-058 D2 a) | (b) uncoupled strings with fitted fast/slow decays + T-056's bridge for sympathetics only | needs a refit | (b) loses real una corda |
| Hammer | coupled nonlinear hammer, Newton per sample in contact (T-058 D3 a) | (b) precomputed contact pulses per velocity layer (`hammer.pulse`) | needs export of pulses, format change | `measured-modal` already uses a precomputed Hann contact; deferred `hammer_mode` knob (T-029 D3) |
| Knock and ring after the strike | parametric attack, refitted on the physical residual (T-063, T-058 D5 a) | recorded attack sample per key/layer/mic (T-012 recommendation (i)); keep T-063's unrefitted attack (T-058 D5 b); no attack (D5 c) | no attack: yes; sample: needs data, format change, 23–46 MB | |
| Phantom partials | parity-split longitudinal resonators, no pitch glide (T-060 D1 a) | (b) with tension-modulation pitch glide; (c) single sum without parity split | (c) needs a refit; (b) new per-sample work | off: `set_phantom_amount(0)` exists |
| Sympathetic resonance (`measured-modal`) | resistive bridge, `prompt` modes up to 16 partials < 4 kHz (T-056 D1, D2) | fewer modes (D2 b, c) | yes | already a quality setting (T-029) |
| Low notes' fast fundamental (P-007) | fourth fitted component on `measured-modal` (T-062); board coupling on `physical` | — | — | compared already by the whole-model switch |

## Decisions (decided by the maintainer 2026-12-13: the proposals)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Scope of this task | (a) **inventory + selector + the cheap ablations + one real alternative (the soundboard family, D4), measured; later alternatives become their own tasks from the inventory**; (b) inventory and selector design only (docs); (c) build every alternative in the inventory | **(a)**: the inventory is cheap and decides the order; one real alternative proves the selector and the scorecard before more are built; (c) is several tasks' worth of fits and format versions |
| **D2** | What a variant is | (a) **two kinds: a *model variant* is its own model directory, fitted on its own (like `salamander-c5` and `salamander-c5-physical`), and an *engine variant* is a switch in `PianoEngine` that reuses the model's data (board coupling off, attack off, phantom off, as `set_phantom_amount` does today)**; (b) one model file holding every variant's tables, chosen at load | **(a)**: a variant that needs its own fit is only fair to compare when fitted on its own; one file with every variant's tables grows with each one and couples their format versions |
| **D3** | Where the selector lives, and valid combinations | (a) **engine and renders only: `PianoEngine` gets a variant setting (switched off the audio thread, like the quality settings), `instruments-demos` and the T-022/T-066 scripts get `--variant`; the engine refuses invalid combinations (a board response on `measured-modal`; the attack refitted for another board); no plugin parameter yet**; (b) a plugin parameter *Engine* from the start; (c) cargo features chosen at build time | **(a)**: no dead or misleading parameters for players (T-029 D3, T-060 D5, T-067 D2); (c) cannot compare variants in one binary or switch them in renders |
| **D4** | Which alternatives to build first | (a) **ablations that reuse the data (board feed-forward only, no attack, no phantoms, T-063's unrefitted attack) on `physical`; then the convolution soundboard (T-058 D1 c): a stereo response fitted in Julia from the modal board and whole notes (I6), played by T-017's convolution, which this reactivates**; (b) ablations only; (c) the precomputed hammer first (T-058 D3 b), the biggest CPU saving on the Pi | **(a)**: the soundboard is the part P-005 called the largest risk, and the convolution is the one alternative whose infrastructure (T-017) other instruments need too (the pipe organ's room, Pipe organ 14). (c) is the strong candidate for the next task if the Pi stays short of CPU |
| **D5** | Scorecard per variant | (a) **the same table for each: T-022 objective scores on the frozen keys and layers, T-066's 50-piece context table (`onset`, `after_release`, `pedal_down`, `soft_pedal`, `restrike`, `notes_8plus` …), attack error 0–0.3 s by register (T-012/T-036), CPU on the desktop and the Pi (T-024's dense passage and attack block), latency; blinded T-022 listening only for variants that are close on the numbers or win somewhere**; (b) objective numbers only; (c) listening only | **(a)**: the numbers already exist for today's variants (`docs/evaluation/t061-validation.md`), so each new row is comparable; listening is the expensive step and is kept for the finalists |
| **D6** | What happens to a variant after scoring | (a) **kept as an engine/render variant if it wins on any axis (a T-066 context, the attack, CPU); offered to players (like `quality`) only if it wins on sound somewhere or on CPU at an acceptable sound loss; removed from the code if it wins nowhere, with its scores kept on this page**; (b) keep everything that was built | **(a)**: every variant kept must pass golden vectors, stay allocation-free and work with T-024's threads; variants that lose cost maintenance for nothing |

## Inventory (D1, 2026-12-13)

Every turned-down option in the piano tasks' *Decisions* tables that changes how the piano sounds or is fitted (tooling, UI, layout and process rows left out). *Kind*: **E** an engine variant on today's data (D2), **M** a model variant with its own fit, **—** not worth a variant (superseded, contradicted by data, or licence-barred). Pages without a Decisions table with options (T-006, T-011, T-013, T-024, T-029, T-041, T-043, T-051–T-054, T-062–T-066, T-075) contribute nothing; T-062/T-063 decided in prose.

| Part | Turned down (task, D) | Why | Kind | Status here |
| --- | --- | --- | --- | --- |
| Soundboard | feed-forward only, no reactive board (T-058 D1 b) | two-way low modes give C3's fast fundamental | E | **built: `board-ff`** |
| Soundboard | convolution with a rendered stereo response (T-058 D1 c) | modal needs no IR resampling; T-017 was deferred | M | **built: `board-conv`** |
| Soundboard | per-mic board IR on top of the measured gains (T-007 H2 b; T-015 D1 b) | counts the board twice (T-012) | — | |
| Attack | no attack (T-058 D5 c) | the knock is non-string energy the board does not make | E | **built: `no-attack`** |
| Attack | T-063's unrefitted attack (T-058 D5 b) | the refit avoids counting the board ring twice | E (table from the measured model) | **built: `attack-t063`** |
| Attack | recorded attack sample per key/layer/mic (T-012 recommendation i) | 23–46 MB, recordings stay out (ADR-0007) | M | follow-up candidate |
| Attack/noises | physical model without `[attack]`, `[noises]` (T-067 D5 b) | knock cut attack error 9.23 → 4.59 dB | E | = `no-attack` (+ noise amounts 0) |
| Phantoms | off | — | E | **built: `no-phantom`** (`set_phantom_amount(0)`) |
| Phantoms | with Kirchhoff–Carrier pitch glide (T-060 D1 b) | ≤ 2 cents, A0–C1 only | E (new per-sample work) | candidate, no task (≤ 2 cents) |
| Phantoms | single sum, no parity split (T-060 D1 c); per-key slope before squaring (T-060 D2 c); hand-tuned curves (T-060 D4 b) | data show both parities; cross-string terms unphysical | M | low value |
| Phantoms | separate longitudinal bank per unison string (T-060 D2 b) | equivalent, dearer | — | |
| Strings | uncoupled strings with fitted fast/slow decays, bridge for sympathetics only (T-058 D2 b) | loses real una corda | M | **[[t-092-uncoupled-strings\|T-092]]** (CPU) |
| Hammer | precomputed contact pulses per velocity (T-058 D3 b; T-042 D2 c) | single-width pulses fail above C4 | M + format | **[[t-091-precomputed-hammer-pulses\|T-091]]** (if the Pi is short of CPU, D4) |
| Hammer (measured) | half-sine pulse (T-042 D2 b); one contact time / literature law (T-042 D3 b, c) | Hann is smoothest; measured per sample | E | low value |
| Hammer (measured) | felt law driving the timbre tilt (T-035 D2 b) | only if it fits v1–v16 as well as the free tilt | M | low value |
| Sympathetics (measured) | partials 1–8 < 4 kHz / < 2 kHz (T-056 D2 b, c) | already the quality setting (T-029) | E | exists |
| Sympathetics (measured) | block-rate feed-forward bank (T-056 D1 b); pairwise table (D1 c); only with sustain (D3 b); η₀ = 0.50 (D4 b) | duplicate bank; misses silent-key holding | E | η₀ is the *Sympathetic resonance* control |
| Dampers | on/off at 64 (T-010 D1 b); fixed landing ramp (T-010 D2 b; T-039 H2 c) | spec wants half-pedalling; delay not measurable | E | low value |
| Dampers | second slow damped component (T-039 H2 b); one rate per key (H3 c); per-partial rates unsmoothed (H3 b); damper added to free rate (H4 b) | residual overlaps sympathetics; noisy | M | low value |
| Pedals | rod-style sostenuto (T-010 D3 b) | freezes ringing keys in common pedalling | E | follow-up candidate (player option, not sound model) |
| Pedals (measured) | una corda moves energy to slow components (T-010 D4 c) | no data; `physical` has real una corda | — | |
| Measured fit | two mode pairs / three sinusoids per partial (T-036 D1 b, c); fourth slower component (T-038 G3 b); v1, v2 as excitation layers (T-035 D1 c, T-050 D1 c); tilt as a curve (T-035 D1 b) | fits well enough at today's size | M | superseded by `physical` work |
| Fits from MAESTRO | damper zone (T-010 D1 c), η₀ (T-056 D4 c) | NC licence (ADR-0007) | — | |
| Physical fit | Enzyme through the sample loop (T-061 D2 b); refit on all 29 keys (D3 b) | slow; keeps the frozen keys honest | — | |
| Noises | downloadable recording pack (T-057 D1 b); hand-tuned synthesis (D1 c); breath as noise band (D2 b) | ADR-0007; Spec 001 Req 3 | — | |

## Implementation design (2026-12-13)

**I1 — The variant type** (D2, D3). `crates/piano/src/dsp/variant.rs`: `EngineVariant { board: Board, attack: AttackChoice, phantom: bool }` with `Board::{Fitted, Modal, FeedForward, Convolution}`, `AttackChoice::{Fitted, Off, Table(Arc<AttackModel>)}`; `EngineVariant::default()` is the model as fitted. Text form for tools: `fitted` or `+`-joined names `board-ff`, `board-conv`, `no-attack`, `attack-t063`, `no-phantom` (`FromStr`; unknown or conflicting names, e.g. `no-attack+attack-t063`, are an error). The engine gets it at construction, off the audio thread: `PianoEngine::with_variant(&model, &variant) -> Result<Self, VariantError>`; `PianoEngine::new` is `with_variant(.., default)` and stays bit-identical (golden vectors unchanged). No plugin parameter; the plugin keeps calling `new`.

**I2 — Valid combinations, refused with a test** (D3). `VariantError` for: any non-default variant on `measured-modal` (engine variants are for `physical`); `board-conv` on a model without a board response; a model's attack used with a board other than the one it was fitted for (`[attack] fitted_for_board`, I5) unless the attack is `Off` or an explicit `Table` (`attack-t063` is a named ablation, so it is allowed); a `Table` whose channel count differs from the model's outputs, a `Table` on a physical model without `[attack]`, or a `Table` whose velocity knots do not match the physical attack grid. Shorter tables may match an exact prefix and hold their final row above its knot.

**I3 — The ablations** (D4, first group), all in the physical core:
- `board-ff`: all retained modes run feed-forward, with bridge admittance `Y0` and no board term in `vfree`. The formerly coupled modes keep their modal force-to-mic gain and receive transverse bridge force alone. The higher modes and the direct path receive transverse bridge force plus phantoms.
- `no-attack`: no strike knock (`note_on` skips the attack bank start); T-057's release and pedal noises stay.
- `attack-t063`: the knock from the shipped measured model's `[attack]` (T-063's unrefitted table, which `instruments_piano::model::model()` embeds); the tools build the `AttackModel` and pass it as `Table`.
- `no-phantom`: phantom amount fixed at 0 (as `set_phantom_amount(0)`).

**I4 — The convolution soundboard** (D4, the real alternative). With `board-conv` the physical core runs no board modes (coupled or feed-forward), `y = Y0`, and the radiated force (`f_rad`, bridge force plus phantoms) is the mono input of an `instruments_convolution::Convolver<2>` whose kernel is the model's board response; it replaces both the board modes and the direct path. The kernel is stored at 48 kHz and resampled off the audio thread in `prepare` when the engine rate differs; latency stays zero (T-017). **Oracle:** a response rendered from the model's own feed-forward board (unit transverse bridge-force impulse → direct path + all 334 modes as feed-forward, 48 kHz, long enough for −90 dB) played with `board-conv` must equal `board-ff` within the golden tolerance (1e-4 of peak) — this is the main correctness test of I4 and of the convolution path. Run this comparison with phantoms off. With phantoms on, a single kernel driven by `f_rad` also applies the low-mode response to the phantom force, while `board-ff` routes that force through the higher modes and direct path.

**I5 — Format v9.** v8 plus, for `physical` models only, an optional `[board_response]` (`rate_hz`, `seconds`; tensor `board_response.ir` `[samples, 2]` f32) and `[attack] fitted_for_board = "modal" | "convolution"` (absent = `"modal"`). The loader accepts v8 and v9; a `[board_response]` on `measured-modal` is a load error. Julia writer and validator (`PianoModelFile.jl`) get the same fields with tests.

**I6 — The fitted response and its model directory.** Start from the I4 oracle and fit the per-mic radiation to whole rendered Salamander notes on the T-061 training split. Rerender with Rust `board-conv` and update a smooth, bounded minimum-phase correction using third-octave level differences over 0–2 s. Export `models/piano/salamander-c5-physical-conv/<date>/` in format v9 with the response, the T-058 D5 knock refitted on its residual, `fitted_for_board = "convolution"`, and Julia golden vectors. Use the same strings, hammer, phantoms and mechanical noises as `salamander-c5-physical/2026-12-10`.

**I7 — The tools.** `--variant <text>` in `instruments-demos render`, `measure`, `eval-notes`, and in `crates/piano/examples/pi_passage.rs` (next to `--physical`; also `--model DIR`). `training/scripts/t022_eval.jl` gets `--variant`, passes it to every render and puts it in the render stamp (so renders are not reused across variants); `t066_context.jl`'s `measure` call gains `--model`/`--variant` where the T-066 table is built for a model.

**I8 — Scorecard** (D5), `docs/evaluation/t070-variants.md`, one row per variant on `salamander-c5-physical/2026-12-10` (`fitted` from T-061's run, `board-ff`, `no-attack`, `attack-t063`, `no-phantom`) and on the conv directory (`board-conv`): T-022 objective scores on the frozen keys and layers, the T-066 50-piece context table, attack error 0–0.3 s by register (the measure behind T-067 D5's 9.23 → 4.59 dB), desktop CPU from `pi_passage` (RTF and worst block, 1 and 4 threads), latency. The Pi timings are in the same scorecard. Finalists (close on the numbers or winning a context) go into a blinded pack `data/t022/t070-<date>/`.

**I9 — Work packages.** WP1 (Codex): I1–I3, I7 with tests. WP2 (Codex, after WP1): I4–I6. WP3: I8's runs (long renders; Codex or a sonnet subagent), then D6 by the maintainer's listening and this page. Reviews: GLM for each package; I5/I6 (format, fit) get a second reviewer.

## WP1 implementation

The Rust engine and render tools implement I1–I3 and I7. The physical selector accepts
`fitted` or `+`-joined options such as `board-ff+no-phantom`. The fitted physical attack
could be used with the modal and feed-forward boards in WP1. A convolution selection
then returned “model has no board response”. WP2 supplied the response and added
the `fitted_for_board` compatibility check.

At the default quality and 48 kHz, all 334 modes in the committed physical model go
through the feed-forward bank in `board-ff`. The 11 formerly coupled modes use
`c·μ·(1+θ²)` drive with the raw mic gains, or `c·(1+θ²)` when `μ = 0`. They
keep the modal sample-rate cutoff and use the feed-forward bank's f32 stability
correction. The higher modes retain the quality cutoff.

The built-in T-063 table carries the same six velocity knots as the physical
attack. The swap uses the physical model’s existing velocity interpolation and
low-velocity slope.

For T-022, `--variant` is part of the render stamp. For T-066, pass `--model DIR` and
`--variant TEXT` to the script’s `render` command, which renders each MIDI file with
`instruments-demos measure`.

## WP2 implementation

`Board::Fitted` resolves against the model’s attack-board metadata at construction.
The physical convolver takes the bridge-plus-phantom force after the string step,
including when string tasks use the thread pool. With phantoms off, a unit force
can drive both feed-forward groups to make a stereo oracle. The equivalence test
uses `no-phantom` because `board-ff` sends only transverse force through its eleven
formerly coupled modes. With phantoms enabled the single convolution response
applies those modes’ radiation to the phantom force as well. The oracle tests
use a 1e-4 peak-relative limit at 48 kHz and a 5e-4 limit at a 44.1 kHz host rate.

The coefficient worker prepares a convolver once for each requested engine
rate. A layout swap at the same rate keeps its board tail and fades it back
in. A rate change uses a separate convolver with cleared history. The
offline feed-forward oracle in Rust and Julia renders up to 10 seconds
before trimming at −90 dB, including for undamped modes.

The v9 model is `models/piano/salamander-c5-physical-conv/2026-12-13/`. The
residual-shaped response scored 9.02 dB raw MRSTFT and +1110 cents and was replaced.

`training/scripts/t070_board_ir.jl` starts with the feed-forward oracle and
renders the 24 T-061 training keys at six training layers in Rust. It aligns
the onset as in T-022 and uses a shared stereo RMS gain per recording pair.
For each mic the correction follows the median third-octave level difference
over 0–2 s, from 31.25 Hz to 16 kHz. The cumulative correction is smoothed in
log frequency, limited to ±12 dB, and realized minimum phase per mic. Both
mics share the level anchor to the oracle’s mean training gain. The first of
three updates had the lowest training raw MRSTFT within the centroid tolerance.
Its 48 kHz kernel has 252,526 taps (5.261 s). The D5 refit improved the 0–0.3 s
training attack-envelope error from 5.508 to 3.602 dB weighted and from 6.451 to
4.511 dB unweighted.
The knock refit uses only training keys, with dB interpolation between neighbouring
training keys for the five frozen keys and constant extension from the highest
training key to C8.

On the Salamander-only T-022 objective, whole-note raw MRSTFT was 6.507 dB
overall and 6.751 dB on the five frozen keys. Mean centroid bias was
−56 and −48 cents respectively. The overall raw score improved on
`board-ff` (6.56 dB) and trailed coupled modal `fitted` (6.00 dB).

## WP3: scorecard and D6 outcomes (2026-12-13)

The D5 scorecard is [[t070-variants|T-070 variants]]. It has the Salamander notes, the ten frozen MAESTRO performances with T-066 contexts, and desktop and Pi 3 CPU measurements. The finalists' blinded pack is `data/t022/t070-2026-12-13/` (`fitted`, `attack-t063`, `board-conv`, `no-phantom`). `t022_eval.jl listening` now takes `NAME=DIR@VARIANT`.

| Variant | Wins on | Loses on | D6 outcome |
| --- | --- | --- | --- |
| `fitted` | note decay 0.3–2 s, centroid bias | MAESTRO onset/after-release contexts | default, unchanged |
| `attack-t063` | raw and aligned note error (5.80 vs 6.00 dB; 3 of 4 registers, held-out keys), MAESTRO aligned | centroid bias (−73 cents) | **kept; finalist.** If listening confirms, T-063's attack replaces the refitted one in the physical model; the refit over-attenuates the mid registers |
| `no-phantom` | CPU (−10 % at 1 thread, −17 % at 4) at equal sound (overall within 0.01 dB; A0–B1 +0.03 dB) | — | **kept; finalist.** If listening hears no loss, it is offered on CPU, as the low quality setting's phantom amount 0 on the Pi |
| `board-conv` | MAESTRO raw (7.12 vs 7.41 dB) and band MAE, onset/silent contexts | notes, 0.3–2 s envelope +1 dB | **kept; finalist.** Not offered unless listening prefers it: no CPU saving (the strings dominate), plus a 4.8 MB model directory |
| `board-ff` | note envelope 0–0.3 s, MAESTRO band MAE, after-release context | notes overall +0.56 dB | **kept** as a tools-only engine variant; not offered. It measures what the reactive coupling is worth: about 0.5 dB |
| `no-attack` | nothing (only band bias) | treble (G5–C8 7.42 vs 6.12 dB), bias +79 cents | **removed** from the candidates. The switch stays in the tools as the ablation that prices the attack |

Among the original coupled variants the main CPU saving comes from `no-phantom`, so the CPU follow-ups are the turned-down options that touch the strings and the hammer: [[t-091-precomputed-hammer-pulses|T-091]] (precomputed contact pulses) and [[t-092-uncoupled-strings|T-092]] (uncoupled strings). The 2026-12-14 Pi measurements show that even T-092 with phantoms disabled exceeds the deadline during and after contact. The recorded attack sample and the phantom pitch glide stay candidates in the inventory, without tasks: the first is barred by ADR-0007's size and licence, the second is worth at most 2 cents.

[[t-017-partitioned-convolution|T-017]]'s convolver is used for the room (T-078) and for `board-conv`.

## Done when

- The inventory table is complete for all piano tasks' *Decisions* tables.
- `PianoEngine` and the render tools choose variants (D2, D3); invalid combinations are refused with a test.
- The ablations and the convolution soundboard are scored with D5's table in `docs/evaluation/t070-variants.md`; finalists in a blinded T-022 pack in `data/t022/t070-<date>/`.
- Each built variant has its D6 outcome on this page; follow-up tasks for the next alternatives are written; T-017's row says what it is for.
