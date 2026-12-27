//! Races against simulated riders, "bots", with drafting.
//!
//! What a race is made of:
//! - [`plan`]: a race as it is written down.
//! - [`presets`]: races made from two words, how strong the others are and how lively it is.
//! - [`laps`]: the course as often as it is ridden, and where on it an attack may start.
//! - [`room`]: room for the attacks of one rider, so that no two overlap.
//! - [`resolve`]: a race in plain numbers, for one rider on one course.
//! - [`estimate`]: about how long it takes him.
//! - `roll_out`: the neutral metres before it, behind a [`lead_car`]; [`pace`]: how he is to its pace.
//! - [`race`]: the race while it is ridden, and [`events`] and [`result`] of it.
//!
//! What it rests on:
//! - [`shelter`]: how much of the air drag the others save a rider.
//! - [`reserve`] and [`legs`]: how long a rider can go hard.
//! - [`style`]: what makes a climber or a sprinter, as a table of numbers.
//! - [`hold`]: how the person on the trainer is kept on a wheel.

mod bot;
mod burst;
mod chance;
mod curve;
mod drive;
pub mod estimate;
pub mod events;
mod gaps;
mod groups;
pub mod hold;
pub mod lane;
pub mod laps;
pub mod lead_car;
pub mod legs;
mod moves;
pub mod pace;
pub mod plan;
pub mod presets;
// A module and its main type have the same name here as everywhere.
#[allow(clippy::module_inception)]
pub mod race;
pub mod reserve;
pub mod resolve;
pub mod result;
mod road;
mod roll_out;
pub mod room;
pub mod shelter;
mod sight;
pub mod style;
