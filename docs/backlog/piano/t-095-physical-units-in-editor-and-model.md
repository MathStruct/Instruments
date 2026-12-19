---
title: "T-095 — Relate editor and piano parameters as closely as possible to physical quantities"
---
# T-095 — Relate editor and piano parameters as closely as possible to physical quantities

**Status:** in progress (D1–D5 accepted 2026-12-19) · **Area:** rust, piano, plugin, gui, docs · **Depends on:** [[t-068-editor-string-scope|T-068]] (done), [[t-080-short-labels-and-hover-descriptions|T-080]] (done), [[t-089-translate-the-remaining-editor-text|T-089]] (done); complements [[t-096-piano-from-published-physical-measurements|T-096]]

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

## Done when

- Parameter audit table recorded on this page covering all Instrument, Note, and String controls across `physical` and `measured-modal`.
- Editor displays physical units/readouts for every relevant control (and any newly approved physical Note/String edits round-trip through `NOTE`/`STRG` state and `.inpiano` presets with full backward compatibility).
- Hover descriptions and translations (en, de, zh) updated and passing T-080/T-081/T-089 checks; all Rust, `clap-validator`, and X11 GUI smoke gates green.
