//! Workouts: what the rider is asked to do.
//!
//! A [`Workout`] is written relative to the rider's FTP, with repeats already
//! expanded. [`Workout::resolve`] turns it into a [`ResolvedWorkout`] in
//! watts, once and explicitly, checking it against [`Limits`] on the way. The
//! engine only accepts a resolved workout, so nothing unchecked can be ridden.

pub mod intervals_icu;
pub mod library;
mod model;
mod resolve;

pub use model::{CadenceTarget, PowerUnit, RepeatPosition, Step, Target, Workout};
pub use resolve::{Limits, ResolvedTarget, ResolvedWorkout, WorkoutError};
