//! How a ride behaves.

use std::sync::Arc;
use std::time::Duration;

use coach_core::control::PowerMatchConfig;
use coach_core::course::Course;
use coach_core::engine::EngineConfig;
use coach_core::physics::RidingParameters;

/// Behaviour of a ride that a user may want to change.
#[derive(Debug, Clone, PartialEq)]
pub struct RideConfig {
    /// The workout engine.
    pub engine: EngineConfig,
    /// The power-match controller. Its command range is narrowed to what the
    /// trainer accepts.
    pub power_match: PowerMatchConfig,
    /// Whether the trainer is corrected so that the power reference reads the
    /// target. Default yes; can be changed while riding.
    pub matching: bool,
    /// Whether pedalling starts the workout. Default yes.
    pub auto_start: bool,
    /// How long the rider must have been seen not pedalling before the timer
    /// stops; `None` never stops it. Default 2 s, on top of the 3 s sensors take
    /// to notice.
    pub auto_pause: Option<Duration>,
    /// How long the workout goes on without the trainer before it waits for it.
    /// Default 10 s: a reconnection usually takes less.
    pub trainer_grace: Duration,
    /// A power meter silent for this long is lost. Default 5 s.
    pub stale_after: Duration,
    /// How much history snapshots carry. Default 10 min.
    pub history: Duration,
    /// The course ridden, if any. It gives position and climbing; the workout
    /// still decides the resistance. Without one the road is flat.
    pub course: Option<Arc<Course>>,
    /// The simulated bicycle, which gives speed and distance.
    pub riding: RidingParameters,
    /// Body mass of the rider in kg, for the simulated bicycle and the journal.
    /// Unknown, the journal says nothing and `riding` is taken as it is.
    pub weight_kg: Option<f32>,
}

impl Default for RideConfig {
    fn default() -> Self {
        Self {
            engine: EngineConfig::default(),
            power_match: PowerMatchConfig::default(),
            matching: true,
            auto_start: true,
            auto_pause: Some(Duration::from_secs(2)),
            trainer_grace: Duration::from_secs(10),
            stale_after: Duration::from_secs(5),
            history: Duration::from_secs(600),
            course: None,
            riding: RidingParameters::default(),
            weight_kg: None,
        }
    }
}
