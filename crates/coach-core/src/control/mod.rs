//! Turning the workout's target into what the trainer is told.
//!
//! The rider trusts the pedals; the trainer regulates on a measurement of its
//! own, and need not even report that. [`PowerMatch`] learns how the pedals
//! answer to what the trainer is told, and tells it what makes the pedals read
//! the target.
//!
//! `sim` holds a trainer, pedals and a rider to try it on (tests, and the
//! `test-sim` feature).

mod calibration;
mod campaign;
mod command_log;
mod config;
mod demand;
mod power_match;
mod response;
#[cfg(test)]
mod session_tests;
#[cfg(any(test, feature = "test-sim"))]
pub mod sim;
mod window;

pub use calibration::Calibration;
pub use config::{ConfigError, PowerMatchConfig};
pub use demand::Demand;
pub use power_match::{
    Command, Decision, Diagnostics, FreezeReason, MatchState, Matching, PowerMatch,
};
