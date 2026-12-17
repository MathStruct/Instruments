//! Spike T-011 (P-004): can the modal strings of the piano run in real time, and with which
//! precision and SIMD option? Not shipped; see `docs/backlog/piano/t-011-*.md` for the results.
//!
//! - [`precision`]: frequency and decay error of one resonator (complex one-pole vs two-pole,
//!   `f32` vs `f64`).
//! - [`bank`]: a bank of complex one-poles in structure-of-arrays layout, and its kernels
//!   (plain loops, `wide`, `pulp`).
//! - [`piano`]: synthetic partial tables and the quality levels of Piano 14.
//! - [`engine`]: 88 key states rendered block by block (the real-time scenarios).
//! - [`ftz`]: flush-to-zero / denormals-are-zero for the audio thread.

pub mod bank;
pub mod engine;
pub mod ftz;
pub mod piano;
pub mod precision;
pub mod t079_fdn;
