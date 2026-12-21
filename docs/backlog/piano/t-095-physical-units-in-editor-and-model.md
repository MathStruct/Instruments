---
title: "T-095 — Relate editor and piano parameters as closely as possible to physical quantities"
---
# T-095 — Relate editor and piano parameters as closely as possible to physical quantities

**Status:** done (2026-12-21; D1–D5 accepted 2026-12-19; WP1 `5b2b40e`, WP2 `3c57166`, independent review & fixes below; interactive editor check pending) · **Area:** rust, piano, plugin, gui, docs · **Depends on:** [[t-068-editor-string-scope|T-068]] (done), [[t-080-short-labels-and-hover-descriptions|T-080]] (done), [[t-089-translate-the-remaining-editor-text|T-089]] (done); complements [[t-096-piano-from-published-physical-measurements|T-096]]

**Read for that:** [[spec-003-piano-editor|Spec 003]], [[piano-model-file|Piano model file]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[t-025-crates-params|T-025]], [[t-047-editor-inspector|T-047]], [[t-068-editor-string-scope|T-068]], [[t-019-state-and-presets|T-019]], [[piano-notes|Piano notes]].

**Why:** the maintainer wants the values in the editor and the piano model to relate as closely as possible to real physical quantities (2026-12-16). Today, several controls are dimensionless multipliers (`×`), abstract percentages (`%`), or hybrid labels (e.g. *String sustain* `×`, *Release* `×`, *Hammer contact* `×`, *Brightness* `dB/oct` which actually scales felt stiffness $K_H$ on `physical`, *Velocity curve* `%`, *Inharmonicity* `×`, *Bridge coupling* `×`), even though the underlying `physical` model already holds SI quantities (`modal_mass_kg`, `hammer_mass_kg`, `felt_k`, `felt_p`, `felt_alpha`, `strike_pos`, `width_ratio`, `pol_angle`, `freq_hz`, `sigma_int`, `sigma_damped`, `bridge_gamma`, `y0`, `v_min`/`v_max`).

## What

1. **Audit every parameter across Instrument, Note, and String scopes:** map each existing control (`crates/piano/src/params.rs`, `NoteField`, `StringField`) to its underlying physical quantity, unit, and model-kind semantics (`physical` vs `measured-modal`).
2. **Physical readouts and units in the editor:** display concrete physical values alongside or directly in the inspector rows — e.g. fundamental $f_0$ (Hz), free and damped $T_{60}$ (s), hammer impact speed range $v_H$ (m/s), hammer mass $m_H$ (g), contact duration $T_c$ (ms at *mf*), felt stiffness $K_H$ (N/m$^p$) & exponent $p$, strike position $x_0/L$, inharmonicity $B$, unison beat rate (Hz), and bridge admittance/impedance $Y_0$ / $Z_b$ — using readable lutherie/SI units (D4).
3. **Direct physical Note & String edits (D2):** expose the physical model's real per-key and per-string parameters where editing them is meaningful and cheap (e.g. hammer mass, felt stiffness/exponent, strike position, hammer width, polarisation angle), while dimming physical-only controls with an explanation on `measured-modal` ([[adr-0010-interchangeable-model-kinds|ADR-0010]]).
4. **Optional stored geometry metadata (D3):** when a model knows exact string scaling (speaking length $L$, tension $T$, core/winding diameter $d$, linear density $\mu$ — as in [[t-096-piano-from-published-physical-measurements|T-096]]), read and display it cleanly without fabricating geometry for recording-fitted models that do not store it.
5. **Preserve stability:** keep existing CLAP parameter IDs (`1..=32`), state sections, and `.inpiano` presets compatible (D1, D5), and update hover texts and translations ([[t-080-short-labels-and-hover-descriptions|T-080]], [[t-081-localisation|T-081]], [[t-089-translate-the-remaining-editor-text|T-089]]).

## Decisions (accepted by the maintainer, 2026-12-19, as proposed)

| | Question | Options | Accepted |
| --- | --- | --- | --- |
| **D1** | Existing host/CLAP parameters | (a) **Keep existing CLAP IDs and relative ranges (`×`, `%`, `dB/oct`) for host compatibility, and display the resulting physical values live in the editor (and clarify physical meaning in hover texts); put direct physical controls in Note/String scopes or new additive parameters**; (b) Change existing CLAP parameter ranges/units to absolute physical units directly | **(a)**: preserves DAW automation and `.inpiano` presets (T-025, T-019) while giving players and builders real physical numbers everywhere in the UI |
| **D2** | New physical fields in Note & String scopes | (a) **Expose the physical model's existing key/string quantities (hammer mass $m_H$, felt $K_H$ & $p$, strike position $x_0/L$, hammer width $w/L$, plus physical readouts for $f_0$, $T_{60}$, $B$, $T_c$, beat rate, $Z_b$) on `physical`, disabled with hover text on `measured-modal`**; (b) Only annotate existing controls with physical readouts without adding new editable fields | **(a)**: the tensors already exist in `model.safetensors` and `PhysicalCoeffSet` rebuilds off the audio thread in milliseconds |
| **D3** | String geometry ($L, T, d, \mu$) on fitted models | (a) **Show only quantities actually stored or exact-derived ($f_0, T_{60}, B, M_s, m_H, K_H, p, x_0/L, v_H$); show $L, T, d, \mu$ only when optional geometry tables are present in the model file (e.g. T-096)**; (b) Heuristically back-solve $L, T, d$ from $f_0, B, M_s$ for all models | **(a)**: stays honest to the model; back-solving underdetermined geometry risks showing plausible-looking wrong numbers |
| **D4** | Display units | (a) **Acoustic/lutherie SI multiples (`Hz`, `s`/`ms`, `cents`, `dB`, `g`, `mm`, `N`, `m/s`, dimensionless $B$ and $x_0/L$)**; (b) Strict unscaled SI (`kg`, `m`, `s`) | **(a)**: `8.5 g` and `1.8 ms` read immediately; `0.0085 kg` and `0.0018 s` obscure the scale |
| **D5** | Model-kind clarity on shared controls | (a) **Where a shared control acts differently by model kind (e.g. *Brightness* & *Hammer contact* both modifying felt stiffness on `physical`), document and display the exact physical effect per loaded kind — and untangle any overlap on `physical`**; (b) Leave shared descriptions generic | **(a)**: removes the main remaining mismatch between the editor and the physical core |

## Parameter audit (2026-12-19, from the code)

Sources: `crates/piano/src/params.rs` (`DESCRIPTIONS`, `NOTE_FIELD_DESCRIPTIONS`, `STRING_FIELD_DESCRIPTIONS`), `dsp/coeffs.rs` (measured-modal), `dsp/physical/coeffs.rs` (physical), `lib.rs::shape_velocity`, `dsp/physical/hammer.rs::hammer_speed`.

**Instrument scope (CLAP ids, unchanged by D1)**

| Control | Unit | `measured-modal` | `physical` | Physical readout (D2, D4) |
| --- | --- | --- | --- | --- |
| Gain | dB | output gain | same | — (already a level) |
| String sustain | × | free decay rates ÷ s | `sigma_int` ÷ s | free $T_{60}$ of partial 1 at the selected key (s), before → after |
| A4, Tuning, Stretch, Temperament, Root, MTS-ESP | Hz / – / % | tuning | same | $f_0$ of the selected key (Hz) |
| Velocity curve, Hardest touch | % / MIDI | MIDI velocity → layer position | MIDI velocity → $v_H = v_{min}(v_{max}/v_{min})^{(v/127)^\gamma}$ | hammer speed $v_H$ at *pp* (32), *mf* (64), *ff* (112) after the curve (m/s) |
| Brightness | dB/oct | excitation tilt $b \log_2 p$ | felt stiffness $K_H \times 10^{b/4}$ | measured: unchanged; physical: $K_H$ factor and resulting $T_c$ at *mf* (ms) |
| Release | × | damped decay rates ÷ r | `sigma_damped` ÷ r | damped $T_{60}$ of partial 1 at the selected key (s) |
| Hammer contact | × | `contact_s` × c | $K_H \times c^{-(p+1)}$, which scales the contact time by c | $T_c$ at *mf* (ms) |
| Half-pedal start/end | % | pedal travel | same | — (a travel) |
| Soft pedal depth | dB | level | una corda weights + `uc_felt_scale` | — |
| Sympathetic, key-release noise, pedal noise | % | mix amounts | same | — (mix amounts, no physical quantity) |
| Quality group (ids 20–30) | various | engine cost | same | — (engine settings) |
| Room, Room level, Room engine | – / dB / – | room | same | — |

**Note scope (`NoteField`, factors or offsets on the instrument value)**

| Field | Unit | `measured-modal` | `physical` | Readout |
| --- | --- | --- | --- | --- |
| Tune | cents | all modes | all modes | $f_0$ (Hz) |
| Level | dB | excitation | `level_scale` | — |
| Brightness | dB/oct | excitation tilt | $K_H$ factor | as Instrument |
| Sustain | × | free rates | `sigma_int` | free $T_{60}$ (s) |
| Release | × | damped rates | `sigma_damped` | damped $T_{60}$ (s) |
| Hammer contact | × | `contact_s` | $K_H$ | $T_c$ at *mf* (ms) |

**String scope (`StringField`)**

| Field | Unit | `physical` (all string fields are physical-only or composed) | Readout |
| --- | --- | --- | --- |
| Detune | cents | string's modes | string $f_0$ (Hz), beat against string 1 (Hz) |
| Sustain, Release | × | per-string rates | string free/damped $T_{60}$ (s) |
| Inharmonicity | × | $B$ (fundamental fixed) | $B$ (dimensionless, e.g. `3.8e-4`) |
| Bridge coupling, Polarisation coupling | × | `bridge_gamma` | — (dimensionless model coefficient) |

Model data not yet in the editor: per key `hammer_mass_kg`, `felt_k`, `felt_p`, `felt_alpha`, `strike_pos`, `width_ratio`, `pol_angle`, `modal_mass_kg`; `[velocity]` `v_min`, `v_max`, `gamma`; `[bridge]` `y0`; curves `log10_B` (Salamander physical) and `length_m`, `tension_n`, `core_diameter_mm`, `linear_density_kg_m` (the T-096 models).

## Design (2026-12-19)

**D1 — host parameters keep their ids, ranges and sound.** No existing control changes what it does to the audio; projects and presets sound as before.

**D5 — overlap of *Brightness* and *Hammer contact* on `physical`:** both scale $K_H$ ($K_H \cdot 10^{b/4} \cdot c^{-(p+1)}$), one degree of freedom. Because D1 forbids changing their sound, they are untangled in meaning, not in DSP: *Hammer contact* is shown as what it is physically, the contact time ($T_c$ ms at *mf*); *Brightness* on `physical` is shown as the felt stiffness factor and its $T_c$ effect, and its hover text says so per loaded kind. The non-overlapping physical controls are the new Note fields below. (A change of the DSP meaning would be a new task with its own decision.)

**D2 — new Note fields, `physical` only** (ids 7–11, appended; old states and presets load unchanged, an older plugin ignores the unknown field as it does today). Stored as **factors or offsets relative to the model** like the existing fields, so a preset stays portable across models; **shown and typed as absolute physical values** of the loaded model (the row's value field reads `8.4 g`, typing `9 g` stores the factor `9 / 8.4`).

| id | Field | Stored | Neutral | Range | Shown as | Acts on |
| --- | --- | --- | --- | --- | --- | --- |
| 7 | Hammer mass | factor | 1 | 0.5–2 (log) | g | `hammer_mass` |
| 8 | Felt stiffness | factor | 1 | 0.25–4 (log) | $K_H$ in N/mm$^p$ | `felt_k` (after brightness and contact) |
| 9 | Felt exponent | offset | 0 | −1 to +1 (resulting $p$ clamped to 1.5–5) | $p$ | `felt_p`; $K_H$ is rescaled so that the force at the key's *mf* maximum compression $x_{mf}$ stays the same: $K' = K\,x_{mf}^{\,p-p'}$ |
| 10 | Strike position | factor | 1 | 0.5–2 (log; result clamped to 0.02–0.45) | $x_0/L$ (e.g. `0.122`) and `1/8.2` | `strike_pos` in the strike shape $g$ |
| 11 | Hammer width | factor | 1 | 0–3 (result ≥ 0) | $w_H/L$ | `width_ratio` in $g$ |

$x_{mf}$ is the rigid-string compression $\big((p+1)\,m_H v_{mf}^2 / (2K)\big)^{1/(p+1)}$ with $v_{mf}$ the hammer speed of velocity 64. Neutral values must keep every coefficient bit-identical (golden parity unchanged). On `measured-modal` the five rows are disabled with the hover reason *"Needs a physical model"* (same mechanism as `param_disabled_reason`), their stored values kept.

**Readouts (D2, D4): a read-only *Physical values* group** below the rows, for the selected key (Note scope) or string (String scope), computed off the audio thread from the loaded model with all settings and edits applied, recomputed when model, parameters or edits change.

- Note scope: $f_0$ (Hz), free and damped $T_{60}$ of partial 1 (s), $B$ (from `log10_B` or the stretched partials when present, else omitted), $v_H$ at *pp/mf/ff* (m/s), $T_c$ at *mf* (ms), and on `physical` $m_H$ (g), $K_H$ (N/mm$^p$), $p$, $x_0/L$, $w_H/L$, unison beat rate (Hz, largest pair). On `measured-modal`: $f_0$, $T_{60}$, $T_c$ from `contact_s` at the *mf* layer.
- String scope: string $f_0$, beat against string 1, free/damped $T_{60}$, $B$.
- Instrument scope: $v_H$ range $v_{min}$–$v_{max}$ and at *mf*; bridge admittance $Y_0$ (s/kg) and impedance $Z_b = 1/Y_0$ (kg/s) on `physical`; and the source line of *String sustain*, *Release*, *Hammer contact*, *Brightness* gets the selected key's physical result.
- $T_c$ (physical) is the rigid-string estimate $T_c = \frac{2x_{max}}{v}\,\frac{\sqrt\pi\,\Gamma(1+\frac{1}{p+1})}{\Gamma(\frac12+\frac{1}{p+1})}$, labelled "estimate"; $T_{60} = \ln(1000)/\sigma$.

**D3 — geometry:** when the model has the curves `length_m`, `tension_n`, `core_diameter_mm`, `linear_density_kg_m`, the Note readouts add $L$ (mm), $T$ (N), $d$ (mm), $\mu$ (g/m); otherwise nothing, no back-solving.

**D4 — formatting:** Hz with 2 decimals below 100 Hz else 1; s with 2 significant digits above 1 s; ms with 2 decimals; g with 1–2 decimals; $B$ in scientific notation with 2 significant digits; mm with 1 decimal; N whole; m/s with 2 significant digits.

**Texts:** every new row, readout label and hover in en, de, zh-Hans (T-080/T-081/T-089 checks); the hover texts of *Brightness* and *Hammer contact* state the effect per loaded kind (D5).

## Work packages

- **WP1 (engine, model, state):** the five `NoteField`s (`present` widened to `u16`), their composition in `PhysicalCoeffSet::build` (strike shape, hammer, felt), measured-modal ignoring them, `NOTE` state and `.inpiano` round trip, and a pure `readouts` module (`dsp/readouts.rs`) computing the values above from the loaded model, settings and edits. Tests from this page: neutral = bit-identical coefficients; each field moves exactly its quantity; $p$ edit keeps the force at $x_{mf}$; clamping; $T_c$ formula against a numerical integration of $m\ddot x = -Kx^p$; readouts for one physical, one measured and one T-096 model; old state and presets load; unknown field ignored.
- **WP2 (editor):** absolute display/entry of the new rows, disabled rows on `measured-modal`, the *Physical values* groups, Instrument source lines, translations, GUI smoke test.

## Implementation (2026-12-19)

Codex (gpt-6.2-sol) implemented both work packages from this page; Claude read both diffs and ran the gates.

- **WP1** (`5b2b40e`): `NoteField` 7–11 (`HammerMass`, `FeltStiffness`, `FeltExponent`, `StrikePosition`, `HammerWidth`), `present` widened to `u16`, `HammerParams::voiced` (`dsp/physical/model.rs`) applies them after brightness and contact; neutral values take the old code path (bit-identical coefficients, test). `dsp/readouts.rs`: per-key, per-string and instrument readouts; $T_c$ checked against RK4. The hammer speed in the readouts includes the key's *Level*, as `note_on` does.
- **WP2** (`3c57166`): absolute display and entry (`editor/inspector/physical.rs`), rows disabled on `measured-modal`, *Physical values* groups from a cache in `Piano` (control threads only, rebuilt on change), Instrument source lines and per-kind hovers, en/de/zh-Hans, remote protocol 4 (`GetPhysicalValues`). The key popup keeps the six original fields.
- **Known, for the review:** the *Felt stiffness* row's absolute $K$ ignores a simultaneous *Felt exponent* edit (the *Physical values* group is exact); a readout rebuild after a model switch runs on the web server's runtime thread.
- **Gates** on `3c57166`: fmt, clippy, nextest, bundle, clap-validator (38 passed, 0 failed), GUI smoke test green.
- **Open:** interactive check in the editor (maintainer).

## Independent review and fixes (2026-12-21)

Reviewed independently across `718b637..3c57166` by Gemini Neon (outside the Codex `gpt-6.2-sol` / Claude Opus authors). All seven confirmed findings (F1–F7) were reproduced with failing-first regression tests and fixed, then independently reviewed and rechecked by two distinct families outside Gemini — Codex (`gpt-6.2-sol`) and Claude (`opus` round 1, `sonnet` recheck):

- **F1 (missing glyph & 4-digit stiffness formatting):** `N/mmᵖ` (`U+1D56`) is absent from every bundled egui font (`Ubuntu-Light.ttf`, `Hack-Regular.ttf`, `InstrumentsKaiSC-Subset.ttf`) and rendered as tofu; switched display unit to `"N/mm^p"` (retaining `"N/mmᵖ"` as a parse alias) and `FeltStiffness` formatting to `significant(value, 3, 0)` so 4-digit treble values (`1480 N/mm^p`) omit `.00`. Added `physical_inspector_glyphs_are_present_in_default_fonts`.
- **F2 (exact *Felt stiffness* under Brightness, Contact, Hammer mass, and Felt exponent):** `ReadoutCache` now computes `felt_k_neutral_n_mm_p` (voiced $K_H$ at `FeltStiffness = 1` with current Brightness, Contact, Hammer mass, and Felt exponent) and `felt_stiffness_exponent` $= (p + 1)/(p_0 + 1)$, matching `HammerParams::voiced`'s exact closed-form power law $K_H(s) = K_H(1)\,s^{(p+1)/(p_0+1)}$ to `< 1e-12` (including clamped $p \in [1.5, 5.0]$); `Absolute::parse` inverts it and `Inspector::row` tags unedited voiced rows `INSTRUMENT`/`NOTE` instead of `MODEL` (showing raw baseline when $p = p_0$).
- **F3 (format-v11 precomputed-pulse models):** disabled live-inert Note fields (*Brightness*, *Hammer contact*, *Hammer mass*, *Felt stiffness*, *Felt exponent*) with `reason.precomputed_pulse` when not offline, keeping *Strike position* and *Hammer width* enabled (they scale `base_g`). Offline `Reference` re-enables them.
- **F4 (web runtime thread & model parse cache):** offloaded `C::GetPhysicalValues` in `crates/standalone/src/web.rs` to `tokio::task::spawn_blocking`, and cached `ParsedModel` inside `ReadoutCache` per loaded `Arc<PianoModelV8>` so slider drags reuse parsed modes instead of re-allocating all 88 keys' modes.
- **F5 (remote invalidation, loading state, popup hovers):** `RemoteApp` now tracks FIFO `GetPhysicalValues` sequence numbers (`physical_sent`/`physical_received`/`physical_valid_from`) and `connected`, refusing pre-`Hello`/disconnected requests, ignoring stale same-note in-flight replies, and invalidating immediately only on readout-affecting parameters (`affects_physical_readouts`), `PianoEditsChanged`, `set_note_edits`, and `set_string_edits`; per-kind D5 hovers now check `frame.string_counts.is_some()` (fixing `note_popup` and remote loading frames); physical models awaiting remote values display `"Loading..."` instead of `"Needs a physical model"`.
- **F6 (numerical / JSON safety, `estimated_b`, unison beats):** `t60` and `bridge_impedance_kg_s` return `Option<f64>` filtered on post-division finiteness (covering zero and subnormal `1e-310`); guarded `rigid_contact_seconds`, `measured-modal` `sustain`/`release`/`contact`, and `HammerParams::voiced` (neutral path bit-identical); added `estimated_b` / `measured_estimated_b` fallback when `log10_B` is absent; omitted `unison_beat_hz` for `< 2` strings and `beat_against_first_hz` for string 1.
- **F7 (inspector UX):** overridden physical Note fields show `NOTE` eyebrow; `Absolute::parse` rejects `<= 0` for positive fields and `< 0` for `HammerWidth`; `show_note` formats hammer fields directly; empty-state notices appear before *Physical values*.
- **Follow-up review triage (Codex `gpt-6.2-sol` + Claude `opus`/`sonnet`):**
  - Fixed: FIFO stale-reply filtering & readout-only param invalidation (Codex #1, Claude #1), `Hello` counter desync & pre-`Hello` gating (Codex recheck #1, Claude recheck #2), `FeltStiffness` `raw_base` & scope tag including neutral-override check (Claude #2, Codex recheck #2), post-division finiteness in `t60`/`bridge_impedance_kg_s` (Codex #4), `HammerWidth`-only `ZERO_MODEL_WIDTH` guard (Claude #4), shared `pulse_disabled_reason` helper (Claude #6), plus closed test gaps (clamped $p$, `1e-310`, pulse offline & `HammerWidth`, stale FIFO replies, disconnect/reconnect).
  - Recorded as accepted/by-design: v11 live readout still shows the physical solver's estimate used by offline `Reference` while live controls carry `reason.precomputed_pulse` (Codex #2); pre-existing `CoeffSet` boundary below `1e-6` is unreachable from clamped UI/state/presets (Codex #3); remote drag freeze under sub-RTT continuous drag settles as soon as drag pauses (Claude recheck #1).
- **Final gates:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, full workspace `cargo nextest run`, `cargo xtask bundle --release`, `clap-validator` (38 passed, 0 failed), `vst3-validator` (47 passed, 0 failed), and `scripts/gui-smoke-test.sh` (plugin editor + standalone window) all green.

## Done when

- Parameter audit table recorded on this page covering all Instrument, Note, and String controls across `physical` and `measured-modal`.
- Editor displays physical units/readouts for every relevant control (and any newly approved physical Note/String edits round-trip through `NOTE`/`STRG` state and `.inpiano` presets with full backward compatibility).
- Hover descriptions and translations (en, de, zh) updated and passing T-080/T-081/T-089 checks; all Rust, `clap-validator`, and X11 GUI smoke gates green.
