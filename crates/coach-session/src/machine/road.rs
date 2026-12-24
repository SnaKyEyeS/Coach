//! The simulated bicycle: how fast and how far the rider's power goes, on the
//! course or on a road without places.
//!
//! Never the trainer's own speed. That is the speed of a flywheel in whatever
//! gear: a trainer with one cog read 40 km/h at 120 W.

use std::sync::Arc;
use std::time::Duration;

use coach_core::course::Course;
use coach_core::physics::{RidingParameters, VirtualBike};
use coach_core::units::{GradePercent, Metres, MetresPerSecond, Watts};
use coach_record::journal::{Body, PositionRecord, TravelRecord};

use crate::snapshot::CourseProgress;

/// Stretch of road over which the gradient is averaged.
const SMOOTHING: Metres = Metres(20.0);

/// How far ahead automatic shifting looks.
const AHEAD_SECONDS: f64 = 5.0;

/// Where the rider is.
#[derive(Debug, Clone)]
pub(super) struct Road {
    /// Without one there are speed and distance, but no place.
    course: Option<Arc<Course>>,
    parameters: RidingParameters,
    bike: VirtualBike,
    /// Ride time up to which the bicycle has moved.
    timer: Duration,
}

/// What was ridden before a ride was interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Before {
    pub(super) distance: f64,
    pub(super) climbed: f64,
    pub(super) speed: f32,
}

impl Road {
    pub(super) fn new(course: Option<Arc<Course>>, parameters: RidingParameters) -> Self {
        Self {
            course,
            parameters,
            bike: VirtualBike::new(parameters),
            timer: Duration::ZERO,
        }
    }

    /// Goes on from where a ride had come, as after a pause.
    pub(super) fn restore(&mut self, before: Before, timer: Duration) {
        self.bike = VirtualBike::moving(
            self.parameters,
            MetresPerSecond(before.speed),
            Metres(before.distance),
            Metres(before.climbed),
        );
        self.timer = timer;
    }

    /// Rides on at `power` until the ride time is `timer`. `slope` is the
    /// gradient where there is no course.
    pub(super) fn advance(&mut self, power: Watts, slope: GradePercent, timer: Duration) {
        let passed = timer.saturating_sub(self.timer);
        self.timer = timer;
        let gradient = self.gradient().unwrap_or(slope);
        self.bike.advance(power, gradient, passed);
    }

    /// Gradient of the course here; level past its end.
    pub(super) fn gradient(&self) -> Option<GradePercent> {
        let course = self.course.as_ref()?;
        Some(if self.is_over() {
            GradePercent(0.0)
        } else {
            course.gradient_at(self.distance(), SMOOTHING)
        })
    }

    /// Gradient of the course where the rider will be in some seconds.
    pub(super) fn ahead(&self) -> Option<GradePercent> {
        let course = self.course.as_ref()?;
        let further = Metres(self.distance().0 + f64::from(self.speed().0) * AHEAD_SECONDS);
        Some(if course.is_over_at(further) {
            GradePercent(0.0)
        } else {
            course.gradient_at(further, SMOOTHING)
        })
    }

    /// Whether the end of the course has been reached. One that repeats has none.
    pub(super) fn is_over(&self) -> bool {
        self.course
            .as_ref()
            .is_some_and(|course| course.is_over_at(self.distance()))
    }

    /// Whether it goes along a course, and not just on.
    pub(super) fn is_course(&self) -> bool {
        self.course.is_some()
    }

    pub(super) fn speed(&self) -> MetresPerSecond {
        self.bike.speed()
    }

    pub(super) fn distance(&self) -> Metres {
        self.bike.distance()
    }

    pub(super) fn progress(&self) -> Option<CourseProgress> {
        let course = self.course.as_ref()?;
        Some(CourseProgress {
            climbed: self.bike.climbed(),
            altitude: course.altitude_at(self.distance()),
            gradient: self.gradient()?,
            lap: course.lap_at(self.distance()).0,
            distance_in_lap: course.lap_at(self.distance()).1,
        })
    }

    pub(super) fn record(&self) -> Body {
        let distance = self.distance();
        let Some(course) = &self.course else {
            return Body::Travel(TravelRecord {
                distance_m: distance.0,
                speed_mps: self.speed().0,
            });
        };
        let position = course.position_at(distance);
        Body::Position(PositionRecord {
            distance_m: distance.0,
            altitude_m: course.altitude_at(distance).0,
            gradient_pct: self.gradient().unwrap_or_default().0,
            lat: position.map(|p| p.latitude),
            lon: position.map(|p| p.longitude),
            speed_mps: Some(self.speed().0),
        })
    }
}
