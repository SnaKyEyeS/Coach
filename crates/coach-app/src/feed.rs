//! Where the ride screen gets its data.

use std::time::Duration;

use coach_session::{RideCommand, RideSnapshot};

/// A ride to show and to command. Implemented by the [simulated
/// ride](crate::sim::Simulator) today, and by a real session later.
pub trait RideFeed {
    /// Lets `elapsed` of wall-clock time pass.
    fn advance(&mut self, elapsed: Duration);
    /// Applies a rider command.
    fn command(&mut self, command: RideCommand);
    /// The state to show.
    fn snapshot(&self) -> RideSnapshot;
}
