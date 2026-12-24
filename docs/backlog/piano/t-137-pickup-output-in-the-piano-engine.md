---
title: "T-137 — A pickup output in the physical piano engine and its model file"
---
# T-137 — A pickup output in the physical piano engine and its model file

**Status:** open (proposed) · **Scope:** rust, dsp, julia, piano · **Depends on:** [[t-136-electric-grand-reference-model|T-136]]; coordinate with [[t-126-bridge-and-radiation-per-key|T-126]] and [[t-129-exact-block-wise-bridge|T-129]]

**Read for that:** [[piano-model-file|Piano model file]], [[t-067-rust-physical-engine|T-067]], [[t-129-exact-block-wise-bridge|T-129]], [[plugin-formats|Plugin formats]] (audio-thread rules), [[adr-0010-interchangeable-model-kinds|ADR-0010]].

**What:** The physical engine always ends in a soundboard with microphones. Let the model file choose the output instead: *soundboard* as today, or *pickup* with weights per key and partial and a short linear filter. Work out first whether this needs a new format version or an optional block, so that every existing model loads and sounds as before. Without the soundboard's modes the engine should get cheaper; measure it.

**Done when:** Golden parity with T-136 for single notes, chords and pedal; existing models render bit-identically; an old reader refuses the new file with a clear message; no allocation on the audio thread; output independent of block size; block time on the desktop and the Raspberry Pi 3, or the latter marked as not measured.
