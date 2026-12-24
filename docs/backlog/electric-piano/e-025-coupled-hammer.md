---
title: "E-025 — A coupled hammer for repeated notes"
---
# E-025 — A coupled hammer for repeated notes

**Status:** open (proposed) · **Scope:** julia, rust, dsp, epiano · **Depends on:** [[e-011-bar-pickup-engine|E-011]], [[e-016-fit-the-rhodes|E-016]], [[e-017-fit-the-wurlitzer|E-017]]

**Read for that:** [[electric-piano-03-the-hammer-and-the-strike|Electric piano 03]], [[t-091-precomputed-hammer-pulses|T-091]], [[t-067-rust-physical-engine|T-067]].

**What:** Fixed pulses ignore that a tine or reed is still moving when it is struck again. First measure how far they are off on recorded repeated notes. If it is audible, solve hammer mass, contact law and bar modes together during contact, in Julia and then in Rust. The Clavinet is not concerned: its tip is part of the string model.

**Done when:** The error of pulses against coupled contact on repeated notes is reported. If built: stable for every key, velocity and rate; golden vectors; cost per strike measured. If not: the reason is recorded.
