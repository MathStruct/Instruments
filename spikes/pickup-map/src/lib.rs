//! Spike E-006: the electric pianos' nonlinear pickup map, one per key. Not shipped; results in
//! `docs/backlog/electric-piano/e-006-spike-pickup-map.md`.
//!
//! - [`maps`]: three bell families, plain and with first-order antiderivative anti-aliasing
//!   (ADAA) in forms without a small-difference fallback.
//! - [`spectrum`]: how much of the output is alias, against a 64 times oversampled reference.
//! - [`bank`]: the maps vectorised across keys.

pub mod bank;
pub mod maps;
pub mod spectrum;
