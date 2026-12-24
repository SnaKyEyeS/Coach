//! What the workout asks of the controller.

use crate::engine::{Engine, Setpoint};
use crate::units::Watts;
use crate::workout::CadenceTarget;

/// What the workout asks for at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Demand {
    /// The target.
    pub target: Watts,
    /// Changes with every workout step
    /// ([`Snapshot::segment`](crate::engine::Snapshot::segment)). Only then may
    /// the command jump freely.
    pub segment: u32,
    /// Cadence planned for the step. Work planned at low cadence must not be
    /// taken for a rider in trouble.
    pub cadence: Option<CadenceTarget>,
    /// The most the workout was allowed to ask for
    /// ([`ResolvedWorkout::max_power`](crate::workout::ResolvedWorkout::max_power)).
    /// No correction takes the command above it.
    pub max_power: Watts,
}

impl Demand {
    /// What `engine` asks for now; `None` during a free ride, a pause, and
    /// before and after the ride.
    #[must_use]
    pub fn from_engine(engine: &Engine) -> Option<Self> {
        let snapshot = engine.snapshot();
        let Some(Setpoint::Power(target)) = snapshot.setpoint else {
            return None;
        };
        let workout = engine.workout()?;
        Some(Self {
            target,
            segment: snapshot.segment,
            cadence: workout.steps()[snapshot.step?].cadence,
            max_power: workout.max_power(),
        })
    }
}
