//! Races against simulated riders, "bots", with drafting.
//!
//! - [`plan`]: a race as it is written down.
//! - [`resolve`]: the same in plain numbers, for one rider on one course.
//! - [`reserve`]: how long a rider can go above what he can hold for long.
//! - [`shelter`]: how much of the air a rider feels among others.

mod curve;
pub mod plan;
pub mod reserve;
pub mod resolve;
pub mod shelter;
