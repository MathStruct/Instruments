---
title: "T-065 — The attack's noise rises with the hammer contact, so notes stop clicking again"
---
# T-065 — The attack's noise rises with the hammer contact, so notes stop clicking again

**Status:** done (2026-12-07) · **Area:** julia, rust, piano · **Depends on:** T-042, T-063

**Read for that:** [[t-042-hammer-contact-onset|T-042]], [[t-063-parametric-attack|T-063]] (*Design*), [[piano-model-file|Piano model file]] (*Attack*).

**Why:** the maintainer's listening to the demo renders on `listening` (rendered from 505167b): every note starts with a click again, as before T-042. Cause: T-063's attack voice played each band at its first envelope point (t = 0) from the strike's own sample, while the modes rise over the hammer contact (1–5 ms, T-042). For the first millisecond the note was broadband noise with no tone under it. `notes_start_without_a_click` did not see it because T-063 had moved it to a model without the attack.

**What:** a voice's band power is multiplied by $C(n/L)^2$, with $n$ the samples since its strike (0 at the note-on's sample) and $L$ the key's contact length in samples, the same as the modes' (the editor's contact factor included; $L \le 0$: no gate). So the voice's amplitude is $C(n/L)$ times what it was, and from the contact's end on it is unchanged. $C$ is T-042's Hann rise. A re-strike restarts the voice with the new strike's contact. The model's tables are unchanged; only the definition of the attack (format v5, *Attack*) and the golden vectors change.

**Done when:** Rust engine and Julia reference both gate the attack, with tests from this requirement; the golden vectors are rendered again as a new model directory; all gates are green; demos are refreshed; the maintainer hears no click.

## Outcome (2026-12-07)

- **Engine:** `AttackBank::start(k, len)` takes the key's contact length; `process` multiplies each voice's interpolated power by $C(n/L)^2$ while $n < L$ (`crates/dsp/src/piano/attack.rs`). `PianoEngine::note_on` passes the same `len` the modes get.
- **Reference:** `AttackState.L`, `attack_gate(n, L)` in `attack_span!`, set from `ks.L` at the note-on (`training/src/ReferencePiano.jl`).
- **Model `salamander-c5/2026-12-07-r4`:** r3's `model.safetensors` byte for byte, the manifest's `fit.tasks` + T-065, golden output rendered again (`training/scripts/t065_attack_onset.jl`; it reads r3, which must be restored from 505167b to run it again). Against r3's golden output only samples within 204 samples after a note-on differ by more than 5e-5 of the peak (r3 read back renders itself to 2.6e-5, from its F32 tables). `2026-12-07-r3` is deleted; the plugin, presets (the MAESTRO preset included, its parameters unchanged), examples and tests name r4.

**Measured** (left channel, velocity 0.6, RMS over the first millisecond after the note-on, relative to the modes' peak; the modes do not change):

| key | attack before | attack after | modes |
| --- | --- | --- | --- |
| A0 | −45.1 dB | −70.8 dB | −51.6 dB |
| C3 | −37.1 dB | −53.1 dB | −41.5 dB |
| C4 | −24.0 dB | −35.2 dB | −20.2 dB |
| A4 | −22.6 dB | −32.3 dB | −30.3 dB |
| C6 | −15.3 dB | −20.9 dB | −13.7 dB |
| C7 | −5.2 dB | −9.9 dB | −10.2 dB |

**Tests:**
- `a_voice_rises_with_the_hammer_contact` (attack.rs): a voice with contact $L$ is $C(n/L)$ times the voice without contact, to 1e-6; it is silent at the strike's sample and equal from the contact's end on.
- `notes_start_without_a_click` (crates/dsp/tests/piano.rs) now renders the full engine as well. The first sample with the attack must be exactly 0, and over the contact's first quarter the attack must stay within 0.2 of its level over the next contact length (`MAX_EARLY_ATTACK`). Before the fix it failed at A0, velocity 0.3: first sample 2.05e-5.
- `attack_follows_the_edited_contact_length` (engine tests): with contact factor 2 the attack's voice gets the edited length.
- In the Julia T-063 testset: the gated voice is $C(n/L)$ times the ungated one, and a re-strike of the sounding key at another velocity rises over its own contact.
- The last two tests were added after the review. Each fails when the defect it guards is put back.

**Review:** Codex (read-only), four points.
1. The editor's contact factor was not tested on the attack. Right: test added.
2. A re-strike with another contact length was not tested in Julia. Right: test added; the golden vectors re-strike key 72 at two velocities, which covers Rust.
3. The script needs the deleted r3. Already documented in its header; no change.
4. The vault still named r3. Right: fixed with this page.

**Open (seen while measuring, not part of this task):** at C8 the attack at velocity 0.3 (MIDI 38) is louder than at 0.6. Between 10 and 20 ms it is about 15 dB above the modes' peak. The attack's soft rows at the top key look wrong; check `attack.power_db` there (T-063's fit, T-064's v1/v2 rows).

**Gates:** fmt, clippy, `cargo nextest run` 272 passed, Julia 2878 passed, bundle + clap-validator 38 passed / 0 failed; demos re-rendered.
