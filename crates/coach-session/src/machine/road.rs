//! Where the rider is: how fast and how far his power takes him, on the course or on a road
//! without places, by himself or in a race.
//!
//! Never the trainer's own speed. That is the speed of a flywheel in whatever
//! gear: a trainer with one cog read 40 km/h at 120 W.
//!
//! There is one simulated bicycle. By himself it is this module's; in a race it is the
//! race's, and nothing here moves him.
//!
//! Two lengths are not the same in a race, where the riders line up along the course: his
//! *place*, in metres from the beginning of the course, decides gradient, altitude, position
//! and lap; the *distance* is what he has ridden from his own start.

mod racing;

use std::sync::Arc;
use std::time::Duration;

use coach_core::course::Course;
use coach_core::physics::{RidingParameters, VirtualBike};
use coach_core::road_load::{PlayedShelter, RoadLoad};
use coach_core::units::{GradePercent, Metres, MetresPerSecond, Watts};
use coach_record::journal::{Body, PositionRecord, RaceRecord, TravelRecord};

use super::SetupError;
use crate::mode::PositionSource;
use crate::snapshot::{CourseProgress, RaceStage, RaceStatus};
use racing::Racing;

/// Stretch of road over which the gradient is averaged.
const SMOOTHING: Metres = Metres(20.0);

/// The road of a ride, and the rider on it.
#[derive(Debug, Clone)]
pub(super) struct Road {
    /// Without one there are speed and distance, but no place.
    course: Option<Arc<Course>>,
    rider: Rider,
    /// Ride time up to which he has moved.
    timer: Duration,
}

/// Who moves the rider.
#[derive(Debug, Clone)]
enum Rider {
    Alone(Alone),
    Racing(Box<Racing>),
}

/// The rider by himself.
#[derive(Debug, Clone)]
struct Alone {
    parameters: RidingParameters,
    bike: VirtualBike,
    /// Where there are no others to give one.
    shelter: PlayedShelter,
}

/// What was ridden before a ride was interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Before {
    pub(super) distance: f64,
    pub(super) climbed: f64,
    pub(super) speed: f32,
}

/// What a journal says of a race is not what comes out when it is ridden again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Differs;

impl Road {
    /// None if the ride goes nowhere.
    ///
    /// # Errors
    /// [`SetupError::Race`] if the race cannot be ridden on its course.
    pub(super) fn new(
        position: &PositionSource,
        parameters: RidingParameters,
        shelter: PlayedShelter,
    ) -> Result<Option<Self>, SetupError> {
        let alone = |course| {
            let rider = Rider::Alone(Alone {
                parameters,
                bike: VirtualBike::new(parameters),
                shelter,
            });
            (course, rider)
        };
        let (course, rider) = match position {
            PositionSource::None => return Ok(None),
            PositionSource::Road => alone(None),
            PositionSource::Course(course) => alone(Some(Arc::clone(course))),
            PositionSource::Race(race) => {
                let racing = Racing::new(race, parameters).ok_or(SetupError::Race)?;
                (
                    Some(Arc::clone(&race.course)),
                    Rider::Racing(Box::new(racing)),
                )
            }
        };
        Ok(Some(Self {
            course,
            rider,
            timer: Duration::ZERO,
        }))
    }

    fn racing(&self) -> Option<&Racing> {
        match &self.rider {
            Rider::Alone(_) => None,
            Rider::Racing(racing) => Some(racing),
        }
    }

    fn racing_mut(&mut self) -> Option<&mut Racing> {
        match &mut self.rider {
            Rider::Alone(_) => None,
            Rider::Racing(racing) => Some(racing),
        }
    }

    /// Goes on from where a ride had come, as after a pause. A race cannot be taken up so: it
    /// is [ridden again](Self::ride_again).
    pub(super) fn restore(&mut self, before: Before, timer: Duration) {
        if let Rider::Alone(alone) = &mut self.rider {
            alone.bike = VirtualBike::moving(
                alone.parameters,
                MetresPerSecond(before.speed),
                Metres(before.distance),
                Metres(before.climbed),
            );
            self.timer = timer;
        }
    }

    /// Rides on at `power` until the ride time is `timer`. `slope` is the
    /// gradient where there is no course.
    pub(super) fn advance(&mut self, power: Watts, slope: GradePercent, timer: Duration) {
        let (from, passed) = (self.timer, timer.saturating_sub(self.timer));
        let gradient = self.gradient().unwrap_or(slope);
        self.timer = timer;
        match &mut self.rider {
            Rider::Alone(alone) => alone.bike.advance(power, gradient, passed),
            Rider::Racing(racing) => racing.advance(power, from, passed),
        }
    }

    /// Gradient of the course here; level past its end.
    pub(super) fn gradient(&self) -> Option<GradePercent> {
        let course = self.course.as_ref()?;
        Some(match &self.rider {
            Rider::Racing(racing) => racing.human().gradient,
            Rider::Alone(_) if self.is_over() => GradePercent(0.0),
            Rider::Alone(_) => course.gradient_at(self.place(), SMOOTHING),
        })
    }

    /// What it asks of the rider here: all that the resistance is made from.
    ///
    /// The shelter as it is, and the gradient without it: that a part of the air is kept off is
    /// reckoned in [`RoadLoad`], once. What a race does to hold him on a wheel is not in it.
    pub(super) fn load(&self) -> RoadLoad {
        let shelter = match &self.rider {
            Rider::Alone(alone) => alone.shelter.at(self.timer.as_secs_f64()),
            Rider::Racing(racing) => racing.human().shelter,
        };
        RoadLoad::new(self.gradient().unwrap_or_default(), shelter)
    }

    /// Whether the end of the course has been reached. One that repeats has none.
    pub(super) fn is_over(&self) -> bool {
        self.course
            .as_ref()
            .is_some_and(|course| course.is_over_at(self.place()))
    }

    /// Whether it goes along a course, and not just on.
    pub(super) fn is_course(&self) -> bool {
        self.course.is_some()
    }

    /// Whether others ride with him.
    pub(super) fn is_race(&self) -> bool {
        self.racing().is_some()
    }

    /// How far the race is.
    pub(super) fn race_stage(&self) -> Option<RaceStage> {
        self.racing().map(|racing| racing.status().stage)
    }

    pub(super) fn speed(&self) -> MetresPerSecond {
        match &self.rider {
            Rider::Alone(alone) => alone.bike.speed(),
            Rider::Racing(racing) => racing.human().speed,
        }
    }

    /// What he has ridden.
    pub(super) fn distance(&self) -> Metres {
        match &self.rider {
            Rider::Alone(alone) => alone.bike.distance(),
            Rider::Racing(racing) => Metres(racing.human().ridden_m),
        }
    }

    /// Where he is on the course, in metres from its beginning, every lap counted.
    fn place(&self) -> Metres {
        match &self.rider {
            Rider::Alone(alone) => alone.bike.distance(),
            Rider::Racing(racing) => Metres(racing.human().along_m),
        }
    }

    fn climbed(&self) -> Metres {
        match &self.rider {
            Rider::Alone(alone) => alone.bike.climbed(),
            Rider::Racing(racing) => racing.human().climbed,
        }
    }

    pub(super) fn progress(&self) -> Option<CourseProgress> {
        let course = self.course.as_ref()?;
        let (lap, distance_in_lap) = course.lap_at(self.place());
        Some(CourseProgress {
            climbed: self.climbed(),
            altitude: course.altitude_at(self.place()),
            gradient: self.gradient()?,
            lap,
            distance_in_lap,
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
        let place = self.place();
        let position = course.position_at(place);
        Body::Position(PositionRecord {
            distance_m: distance.0,
            altitude_m: course.altitude_at(place).0,
            gradient_pct: self.gradient().unwrap_or_default().0,
            lat: position.map(|p| p.latitude),
            lon: position.map(|p| p.longitude),
            speed_mps: Some(self.speed().0),
        })
    }

    // ---- The race ----------------------------------------------------------------------

    /// The race as it stands.
    pub(super) fn race_status(&self) -> Option<Arc<RaceStatus>> {
        self.racing().map(Racing::status)
    }

    /// The race for the head of the journal. It is what it was at the start at any time.
    pub(super) fn race_record(&self) -> Option<RaceRecord> {
        self.racing().map(Racing::record)
    }

    /// What there is for the journal about the race since the last call.
    pub(super) fn take_race_records(&mut self) -> Vec<Body> {
        self.racing_mut()
            .map_or_else(Vec::new, Racing::take_records)
    }

    /// The person among the others, for the journal once a second.
    pub(super) fn race_place(&self) -> Option<Body> {
        self.racing().map(Racing::place_record)
    }

    /// The ride is over: the race stays as it is.
    pub(super) fn end_race(&mut self) {
        if let Some(racing) = self.racing_mut() {
            racing.end();
        }
    }

    /// Rides a race again, up to this ride time, as the journal has told so far.
    pub(super) fn ride_again(&mut self, timer: Duration) {
        let passed = timer.saturating_sub(self.timer);
        self.timer = self.timer.max(timer);
        if let Some(racing) = self.racing_mut() {
            racing.ride_again(passed);
        }
    }

    /// Takes what a journal says of a race that is ridden again. `timer` is the ride time of
    /// the entry.
    ///
    /// # Errors
    /// [`Differs`] if that is not what comes out.
    pub(super) fn take_from_journal(
        &mut self,
        body: &Body,
        timer: Duration,
    ) -> Result<(), Differs> {
        if !self.is_race() {
            return Ok(());
        }
        match body {
            &Body::RacePower { from_ms, w } => {
                let from = Duration::from_millis(from_ms);
                if from < self.timer || from > timer {
                    return Err(Differs);
                }
                self.ride_again(from);
                if let Some(racing) = self.racing_mut() {
                    racing.is_given(Watts(w));
                }
            }
            Body::RaceEvent(event) => {
                self.ride_again(timer);
                let is_known = |racing: &mut Racing| racing.has_told(event);
                if !self.racing_mut().is_some_and(is_known) {
                    return Err(Differs);
                }
            }
            Body::Position(position) => {
                self.ride_again(timer);
                // To the last bit: a race that is a little different is soon another one.
                if self.distance().0.to_bits() != position.distance_m.to_bits() {
                    return Err(Differs);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
