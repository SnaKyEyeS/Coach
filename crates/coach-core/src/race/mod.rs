//! Races against simulated riders, "bots", with drafting.
//!
//! - [`reserve`]: how long a rider can go above what he can hold for long.
//! - [`shelter`]: how much of the air a rider feels among others.

mod curve;
pub mod reserve;
pub mod shelter;
