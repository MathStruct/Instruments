---
title: "T-070 — Spike: build the turned-down piano model alternatives as selectable variants and compare them"
---
# T-070 — Spike: build the turned-down piano model alternatives as selectable variants and compare them

**Status:** open (D1–D6 proposed, waiting for the maintainer) · **Area:** docs, julia, rust, piano · **Depends on:** [[t-067-rust-physical-engine|T-067]] (done), [[t-061-fit-and-validate|T-061]] (done), [[t-022-evaluation-protocol|T-022]] (done), [[t-066-performance-error-measure|T-066]] (done); the convolution soundboard (D4) needs T-017

**Read for that:** [[t-058-physical-strings|T-058]] (*Decisions* D1–D5), [[t-067-rust-physical-engine|T-067]] (D2, D4: model dispatch inside `PianoEngine`), [[t-012-spike-soundboard-radiation-responses|T-012]] (*Why*: double counting; the recommendation), [[t-060-phantom-partials|T-060]] (D1), [[t-029-quality-levels-and-cost-settings|T-029]] (D3), [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[t061-validation|T-061 validation]], [[piano-14-computational-cost|Piano 14]], [[piano-model-file|Piano model file]], [[piano-notes|Piano notes]].

**Why:** every piano task decided between alternatives in its *Decisions* table and built one. The choices were reasoned, but most of the turned-down options were never built and measured: they were rejected on cost estimates, on what the data seemed to say, or to keep a task small. Today's only switch between ways of simulating the piano is the model file's `model` field (`measured-modal` or `physical`, T-058 D4, T-067 D1). The plugin is built with one model (T-067 D2 (a); a model switch in the plugin was option (b), turned down), and `instruments-demos --model <dir>` chooses one for renders. The evaluation tools exist now (T-022's frozen keys, objective scores and blinded listening; T-066's 50 MAESTRO pieces split by context; T-012/T-036's attack error; T-024/T-055's CPU measures). So the alternatives can be measured instead of argued. Where one wins on sound or on cost, it can become a choice for the player.

## What

1. **Inventory** (D1): list every turned-down alternative in the piano tasks' *Decisions* tables that changes how the piano is simulated (not tooling or UI choices). For each: what it is, which task turned it down and why, whether it reuses today's fitted data or needs its own fit, the format change it needs, the cost estimate (Piano 14), and what it could improve (which T-066 context or T-022 measure). Starting list below, to be completed.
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

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Scope of this task | (a) **inventory + selector + the cheap ablations + one real alternative (the soundboard family, D4), measured; later alternatives become their own tasks from the inventory**; (b) inventory and selector design only (docs); (c) build every alternative in the inventory | **(a)**: the inventory is cheap and decides the order; one real alternative proves the selector and the scorecard before more are built; (c) is several tasks' worth of fits and format versions |
| **D2** | What a variant is | (a) **two kinds: a *model variant* is its own model directory, fitted on its own (like `salamander-c5` and `salamander-c5-physical`), and an *engine variant* is a switch in `PianoEngine` that reuses the model's data (board coupling off, attack off, phantom off, as `set_phantom_amount` does today)**; (b) one model file holding every variant's tables, chosen at load | **(a)**: a variant that needs its own fit is only fair to compare when fitted on its own; one file with every variant's tables grows with each one and couples their format versions |
| **D3** | Where the selector lives, and valid combinations | (a) **engine and renders only: `PianoEngine` gets a variant setting (switched off the audio thread, like the quality settings), `instruments-demos` and the T-022/T-066 scripts get `--variant`; the engine refuses invalid combinations (a board response on `measured-modal`; the attack refitted for another board); no plugin parameter yet**; (b) a plugin parameter *Engine* from the start; (c) cargo features chosen at build time | **(a)**: no dead or misleading parameters for players (T-029 D3, T-060 D5, T-067 D2); (c) cannot compare variants in one binary or switch them in renders |
| **D4** | Which alternatives to build first | (a) **ablations that reuse the data (board feed-forward only, no attack, no phantoms, T-063's unrefitted attack) on `physical`; then the convolution soundboard (T-058 D1 c): a stereo response fitted in Julia from the modal board and T-012's estimates, played by T-017's convolution, which this reactivates**; (b) ablations only; (c) the precomputed hammer first (T-058 D3 b), the biggest CPU saving on the Pi | **(a)**: the soundboard is the part P-005 called the largest risk, and the convolution is the one alternative whose infrastructure (T-017) other instruments need too (the pipe organ's room, Pipe organ 14). (c) is the strong candidate for the next task if the Pi stays short of CPU |
| **D5** | Scorecard per variant | (a) **the same table for each: T-022 objective scores on the frozen keys and layers, T-066's 50-piece context table (`onset`, `after_release`, `pedal_down`, `soft_pedal`, `restrike`, `notes_8plus` …), attack error 0–0.3 s by register (T-012/T-036), CPU on the desktop and the Pi (T-024's dense passage and attack block), latency; blinded T-022 listening only for variants that are close on the numbers or win somewhere**; (b) objective numbers only; (c) listening only | **(a)**: the numbers already exist for today's variants (`docs/evaluation/t061-validation.md`), so each new row is comparable; listening is the expensive step and is kept for the finalists |
| **D6** | What happens to a variant after scoring | (a) **kept as an engine/render variant if it wins on any axis (a T-066 context, the attack, CPU); offered to players (like `quality`) only if it wins on sound somewhere or on CPU at an acceptable sound loss; removed from the code if it wins nowhere, with its scores kept on this page**; (b) keep everything that was built | **(a)**: every variant kept must pass golden vectors, stay allocation-free and work with T-024's threads; variants that lose cost maintenance for nothing |

## Done when

- The inventory table is complete for all piano tasks' *Decisions* tables.
- `PianoEngine` and the render tools choose variants (D2, D3); invalid combinations are refused with a test.
- The ablations and the convolution soundboard are scored with D5's table in `docs/evaluation/t070-variants.md`; finalists in a blinded T-022 pack in `data/t022/t070-<date>/`.
- Each built variant has its D6 outcome on this page; follow-up tasks for the next alternatives are written; T-017's row says what it is for.
