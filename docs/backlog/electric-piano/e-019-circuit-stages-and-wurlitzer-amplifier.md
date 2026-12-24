---
title: "E-019 — Shared circuit stages, and the Wurlitzer's preamp, tremolo, amplifier and speakers"
---
# E-019 — Shared circuit stages, and the Wurlitzer's preamp, tremolo, amplifier and speakers

**Status:** open (proposed) · **Scope:** julia, rust, dsp, epiano · **Depends on:** [[e-001-check-the-series-figures|E-001]], [[e-011-bar-pickup-engine|E-011]]

**Read for that:** [[electric-piano-20-circuits-and-component-values|Electric piano 20]] (component values), [[electric-piano-08-preamp-amplifier-and-speaker|Electric piano 08]], [[electric-piano-09-tremolo-and-stereo-vibrato|Electric piano 09]], [[hammond-organ-08-preamp-expression-and-overdrive|Hammond organ 08]], [[t-017-partitioned-convolution|T-017]].

**What:** Build the reusable stages in `crates/dsp`, for the Hammond too: linear networks from component values, a Wiener–Hammerstein stage with ADAA or oversampling, a speaker response through `crates/convolution`. Then the 200A chain with them: preamp, optical tremolo (its lag to be measured, asymmetric by assumption), power amplifier, speakers. The line output bypasses the last two. The Julia reference gets the same chain.

Aliasing in the nonlinear stages is measured. Speaker responses must be free to ship, or are modelled from published speaker data and marked as estimates.

**Done when:** Golden vectors per stage; networks match the schematic's frequency response at 44.1, 48 and 96 kHz; the chain off is bit-identical to the DI; added latency is zero or reported; behavioural stages compared with measurements, or marked as estimates where there are none.
