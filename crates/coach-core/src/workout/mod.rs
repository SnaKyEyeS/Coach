//! Workouts: what the rider is asked to do.
//!
//! A [`Workout`] is a tree of steps and repeats, written relative to the rider's
//! FTP. That is the form it is edited and kept in, as [JSON](json).
//! [`Workout::resolve`] turns it into a [`ResolvedWorkout`]: repeats laid out,
//! in watts, once and explicitly, checking it against [`Limits`] on the way.
//! The engine only accepts a resolved workout, so nothing unchecked can be
//! ridden.

pub mod draft;
pub mod intervals_icu;
pub mod json;
mod model;
mod resolve;

pub use model::{CadenceTarget, Node, PowerUnit, Repeat, RepeatPosition, Step, Target, Workout};
pub use resolve::{Limits, ResolvedTarget, ResolvedWorkout, StepError, WorkoutError};
