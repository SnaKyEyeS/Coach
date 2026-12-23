//! The simulated bicycle: how fast and how far the rider's power goes, on the
//! course or on a flat road.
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

/// Where the rider is on the course.
#[derive(Debug, Clone)]
pub(super) struct Road {
    /// None is a flat road: speed and distance, but no place on a course.
    course: Option<Arc<Course>>,
    bike: VirtualBike,
    /// Ride time up to which the bicycle has moved.
    timer: Duration,
}

impl Road {
    pub(super) fn new(course: Option<Arc<Course>>, parameters: RidingParameters) -> Self {
        Self {
            course,
            bike: VirtualBike::new(parameters),
            timer: Duration::ZERO,
        }
    }

    /// Rides on at `power` until the ride time is `timer`.
    pub(super) fn advance(&mut self, power: Watts, timer: Duration) {
        let passed = timer.saturating_sub(self.timer);
        self.timer = timer;
        self.bike.advance(power, self.gradient(), passed);
    }

    fn gradient(&self) -> GradePercent {
        self.course.as_ref().map_or(GradePercent(0.0), |course| {
            course.gradient_at(self.bike.distance(), SMOOTHING)
        })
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
            altitude: course.altitude_at(self.bike.distance()),
            gradient: self.gradient(),
        })
    }

    pub(super) fn record(&self) -> Body {
        let distance = self.bike.distance();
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
            gradient_pct: self.gradient().0,
            lat: position.map(|p| p.latitude),
            lon: position.map(|p| p.longitude),
            speed_mps: Some(self.speed().0),
        })
    }
}
