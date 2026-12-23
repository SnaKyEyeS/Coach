//! The workout and the road of the simulated ride.

use std::sync::Arc;
use std::time::Duration;

use coach_core::course::{Course, CourseError};
use coach_core::units::{GradePercent, Metres};
use coach_core::workout::{Step, Target, Workout};

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

/// 60 minutes of sweet spot: warm-up ramp, three 10-minute intervals at 90 %
/// with 5-minute recoveries, cool-down.
#[must_use]
pub fn sweet_spot() -> Workout {
    let interval = |number: u32| {
        Step::new(minutes(10), Target::percent(90.0)).with_cue(format!("Interval {number} of 3"))
    };
    let recovery = || Step::new(minutes(5), Target::percent(55.0)).with_cue("Recovery");
    Workout::new("Sweet spot 3 × 10")
        .step(Step::new(minutes(10), Target::percent_ramp(45.0, 70.0)).with_cue("Warm-up"))
        .step(interval(1))
        .step(recovery())
        .step(interval(2))
        .step(recovery())
        .step(interval(3))
        .step(Step::new(minutes(10), Target::percent_ramp(60.0, 40.0)).with_cue("Cool-down"))
}

/// A gently rolling road, longer than the workout.
///
/// # Errors
/// Never: the stretches are valid.
pub fn rolling_road() -> Result<Arc<Course>, CourseError> {
    let wave = [
        (Metres(1500.0), GradePercent(1.8)),
        (Metres(500.0), GradePercent(0.0)),
        (Metres(1500.0), GradePercent(-1.2)),
    ];
    Course::from_gradients(&wave.repeat(20)).map(Arc::new)
}
