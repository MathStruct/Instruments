//! The organ's sound: pipes, wind, swell box, room, and the engine that joins them.
//!
//! Units are SI: pressure in Pa, the pipes' output in Pa at 1 m. Nothing here allocates, locks
//! or does I/O while rendering.

mod engine;
mod flue;
mod lanes;
mod reed;
mod room;
mod swell;
mod wind;

pub use engine::{PipeOrganEngine, Settings};
#[doc(hidden)]
pub use flue::FlueGroup;
#[doc(hidden)]
pub use lanes::{Bus, CHUNK, LANES, Mix};
#[doc(hidden)]
pub use reed::ReedGroup;
