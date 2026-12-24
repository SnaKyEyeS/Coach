//! What kind of ride it is: what makes it hard, and where it goes. Two choices
//! that have nothing to do with each other, given as data.

use std::sync::Arc;
use std::time::Duration;

use coach_core::course::Course;
use coach_core::units::{GradePercent, Watts};
use coach_core::workout::{Limits, ResolvedWorkout, Step, Target, Workout, WorkoutError};
use coach_devices::control::ResistanceLevel;
use coach_record::journal::{ModeRecord, ResistanceKind};

/// Longest ride without a workout, also the longest that the journal's replay
/// believes.
const LONGEST: Duration = Duration::from_secs(48 * 3600);

/// The slope of a ride that is nothing in particular: a flat road.
pub const FREE_RIDE_SLOPE: GradePercent = GradePercent(0.0);

/// What decides what the trainer is asked to do.
#[derive(Debug, Clone, PartialEq)]
pub enum ResistanceSource {
    /// The power targets of a workout (ERG).
    Workout(ResolvedWorkout),
    /// A road of one gradient, which the rider can change.
    Slope(GradePercent),
    /// The gradient of the course at the rider's place. Takes
    /// [`PositionSource::Course`].
    Course,
    /// A fixed level of the brake, which the rider can change.
    Level(ResistanceLevel),
    /// Nothing: no trainer is commanded, even if there is one.
    None,
}

/// What decides where the rider is. Speed always comes from the rider's power,
/// never from the trainer.
#[derive(Debug, Clone, PartialEq)]
pub enum PositionSource {
    /// Nowhere: neither speed nor distance.
    None,
    /// On a road without places. Flat, unless the resistance is a
    /// [slope](ResistanceSource::Slope): then as steep as that.
    Road,
    /// On a course, whose gradient decides the speed at a given power, also in a
    /// workout whose targets ignore it.
    Course(Arc<Course>),
}

/// A kind of ride.
#[derive(Debug, Clone, PartialEq)]
pub struct RideMode {
    /// What makes it hard.
    pub resistance: ResistanceSource,
    /// Where it goes.
    pub position: PositionSource,
}

impl RideMode {
    /// A workout in ERG mode on a flat road.
    #[must_use]
    pub fn workout(workout: ResolvedWorkout) -> Self {
        Self::on_the_road(ResistanceSource::Workout(workout))
    }

    /// A road of one gradient, for as long as the rider likes.
    #[must_use]
    pub fn slope(gradient: GradePercent) -> Self {
        Self::on_the_road(ResistanceSource::Slope(gradient))
    }

    /// No plan and no course: a road that starts at [`FREE_RIDE_SLOPE`].
    #[must_use]
    pub fn free() -> Self {
        Self::slope(FREE_RIDE_SLOPE)
    }

    /// A fixed brake, for as long as the rider likes.
    #[must_use]
    pub fn level(level: ResistanceLevel) -> Self {
        Self::on_the_road(ResistanceSource::Level(level))
    }

    /// A course whose gradient is felt.
    #[must_use]
    pub fn route(course: Arc<Course>) -> Self {
        Self {
            resistance: ResistanceSource::Course,
            position: PositionSource::Course(course),
        }
    }

    /// The same along a course.
    #[must_use]
    pub fn along(self, course: Arc<Course>) -> Self {
        Self {
            position: PositionSource::Course(course),
            ..self
        }
    }

    fn on_the_road(resistance: ResistanceSource) -> Self {
        Self {
            resistance,
            position: PositionSource::Road,
        }
    }

    /// The course, if there is one.
    #[must_use]
    pub fn course(&self) -> Option<&Arc<Course>> {
        match &self.position {
            PositionSource::Course(course) => Some(course),
            PositionSource::None | PositionSource::Road => None,
        }
    }

    /// For the head of the journal.
    pub(crate) fn record(&self) -> ModeRecord {
        ModeRecord {
            resistance: match self.resistance {
                ResistanceSource::Workout(_) => ResistanceKind::Workout,
                ResistanceSource::Slope(_) => ResistanceKind::Slope,
                ResistanceSource::Course => ResistanceKind::Course,
                ResistanceSource::Level(_) => ResistanceKind::Level,
                ResistanceSource::None => ResistanceKind::None,
            },
            course_m: self.course().map(|course| course.length().0),
        }
    }
}

/// What keeps the time of a ride without a workout: one step without a target
/// and practically without an end. It has the timer, the pauses and the laps of
/// every other ride.
pub(crate) fn open_ended(ftp: Watts) -> Result<ResolvedWorkout, WorkoutError> {
    let limits = Limits {
        max_step: LONGEST,
        max_total: LONGEST,
        ..Limits::default()
    };
    Workout::new("Free ride")
        .step(Step::new(LONGEST, Target::FreeRide))
        .resolve(ftp, &limits)
}
