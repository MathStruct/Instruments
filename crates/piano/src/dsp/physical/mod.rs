//! The physical piano engine of format v8 (T-058 / T-067, the phantom modes T-060): coupled
//! modal strings with a nonlinear hammer and a passive modal soundboard, the same discrete
//! equations as the Julia reference `InstrumentsTraining.PhysicalPiano` (see the module docs of
//! the individual files).
//!
//! The strings and the coupled board modes advance under the trapezoidal prewarped one-pole
//! scheme of `PhysicalPiano.coeff!` (exact at the midpoint, unconditionally passive), coupled
//! each sample through the bridge admittance `Y = Y_0 + Σ μ² √(1+θ²) c`. The hammer is a
//! Chaigne–Askenfelt felt with Hunt–Crossley hysteresis, solved per sample by the reference's
//! safeguarded Newton iteration (`hammer.rs`), simultaneously with the bridge through up to
//! three sweeps over the keys in contact. Per key, damping blends the intrinsic and damped
//! rates through the sustain pedal's half-pedal zone, exactly as `PhysicalPiano.refresh!`.
//! The bass strings' longitudinal (phantom) modes are driven quadratically by the transverse
//! slope and radiate through the direct and feed-forward paths only.
//!
//! Everything the audio thread touches is preallocated in `prepare`; the coefficient set is
//! rebuilt off-thread by the [`Worker`](super::exchange::Worker) and swapped wait-free in
//! [`PianoEngine::begin_block`](super::engine::PianoEngine::begin_block).

mod board;
pub(super) mod coeffs;
mod engine;
pub(super) mod hammer;
mod kernel;
mod model;
mod tasks;

pub(in crate::dsp) use board::BoardResponse;
pub use board::feed_forward_board_ir;
pub use coeffs::PhysicalCoeffSet;
pub use engine::PhysicalEngine;
pub(super) use model::rigid_compression;
pub use model::{
    HammerParams, HammerPulses, PhantomMode, PhantomModelData, PhantomParity, PhysicalKeyModel,
    PhysicalMode, PhysicalModelData, SoundboardData, VelocitySpec,
};
