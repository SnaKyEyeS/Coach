//! What a race takes from the choices before a ride: its road and its rider. Its laps, its
//! other riders and their attacks are in [`race_setup`](crate::race_setup).

use coach_core::course::{Course, CourseError};
use coach_core::physics::{DEFAULT_RIDER_MASS, RidingParameters};
use coach_core::units::{GradePercent, Metres, Watts};

use super::{Place, RideChoice, course_of, riding};
use crate::app::{Core, lock};
use crate::course::{self, Loaded};
use crate::error::Result;
use crate::worlds;

/// How steep a road may be that is raced on, over 100 m up or down and in percent; `None` for
/// any road. The trainer is not yet led gently enough into a climb and out of a descent at the
/// speeds of a race. This is the only place that says so: with `None` here hills are raced on
/// like any other road.
const MOST_STEEP: Option<f64> = Some(1.0);
/// The road over which that is looked at, and how often, in metres.
const STEEP_OVER_M: f64 = 100.0;
const LOOK_EVERY_M: f64 = 25.0;

/// Why a race cannot be ridden on this road for now, in a sentence; none if it can.
pub(crate) fn refused_road(course: &Course) -> Option<String> {
    let most = MOST_STEEP?;
    let count = (course.length().0 / LOOK_EVERY_M).ceil() as u32;
    let steepest = (0..=count)
        .map(|index| Metres(f64::from(index) * LOOK_EVERY_M))
        .map(|at| course.gradient_at(at, Metres(STEEP_OVER_M)).0)
        .map(|percent| f64::from(percent).abs())
        .fold(0.0, f64::max);
    (steepest > most).then(|| {
        format!(
            "Races are ridden on level roads for now: this one has up to {steepest:.1} %. The \
             flat road will do."
        )
    })
}

/// The length of a lap on the flat road, which has neither a start nor an end of its own, in
/// metres.
const FLAT_LAP: Metres = Metres(5000.0);
/// What it is called.
const FLAT_ROAD: &str = "Flat road";

/// Where a race goes, and who rides it.
pub(crate) struct Ground {
    /// The road, or why the one that is chosen cannot be ridden, in a sentence.
    pub(crate) road: std::result::Result<Loaded, String>,
    /// The rider's FTP, if he has one.
    pub(crate) ftp: Option<Watts>,
    /// His body mass in kg, if he has said it.
    pub(crate) mass_kg: Option<f64>,
    /// He on his bicycle.
    pub(crate) riding: RidingParameters,
}

impl Ground {
    /// The body mass that is ridden with, in kg: a usual one if he has not said it, as in any
    /// ride.
    pub(crate) fn mass_kg(&self) -> f64 {
        self.mass_kg.unwrap_or(DEFAULT_RIDER_MASS)
    }
}

impl RideChoice {
    /// Whether it is a race.
    pub(super) fn is_race(&self) -> bool {
        matches!(self, Self::Race)
    }
}

/// A lap of the flat road.
pub(super) fn flat_lap() -> std::result::Result<Loaded, CourseError> {
    let course = Course::from_gradients(&[(FLAT_LAP, GradePercent(0.0))])?.repeating();
    let view = course::view(FLAT_ROAD.to_owned(), &course);
    Ok(Loaded::new(course, view))
}

/// The road of the place that is chosen; none for the flat one, and for a world that the app
/// does not know.
fn road(core: &Core, place: &Place) -> Result<Option<Loaded>> {
    Ok(match place {
        Place::Numbers => None,
        Place::World(world) => worlds::road_of(core, world),
        Place::Course(course) => Some(course_of(core, course)?),
    })
}

/// Where the race that is chosen goes, and who rides it; none if no race is chosen.
pub(crate) fn ground(core: &Core) -> Result<Option<Ground>> {
    let (place, overrides) = {
        let prepared = lock(&core.prepared);
        if !prepared.choice.as_ref().is_some_and(RideChoice::is_race) {
            return Ok(None);
        }
        (prepared.place.clone(), prepared.overrides.clone())
    };
    let rider = core.store.read(|reader| Ok(core.rider(reader)))??;
    let today = rider.profile.on(rider.today);
    let mass = overrides.weight_kg.map(f64::from).or(today.weight_kg);
    let road = match road(core, &place) {
        Ok(Some(course)) => Ok(course),
        Ok(None) => flat_lap().map_err(|error| format!("There is no road: {error}.")),
        Err(error) => Err(error.to_string()),
    };
    Ok(Some(Ground {
        road,
        ftp: overrides.ftp_w.map(Watts).or_else(|| today.ftp_indoors()),
        mass_kg: mass,
        riding: riding(core, mass)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(road: &[(f64, f32)]) -> std::result::Result<Option<String>, CourseError> {
        let road = road.iter().map(|(m, g)| (Metres(*m), GradePercent(*g)));
        let course = Course::from_gradients(&road.collect::<Vec<_>>())?;
        Ok(refused_road(&course.repeating()))
    }

    #[test]
    fn a_level_road_is_raced_on_and_no_other() -> std::result::Result<(), CourseError> {
        assert_eq!(refused_road(&flat_lap()?.course), None);
        assert_eq!(told(&[(2000.0, 0.9), (2000.0, -0.9)])?, None);
        // A hump that is shorter than what is looked at is none.
        assert_eq!(told(&[(1000.0, 0.0), (10.0, 4.0), (1000.0, 0.0)])?, None);
        let sentence = "Races are ridden on level roads for now: this one has up to 3.0 %. The \
                        flat road will do.";
        // Up or down.
        for road in [
            [(1000.0, 0.0), (200.0, 3.0), (3000.0, -0.2)],
            [(1000.0, 0.0), (200.0, -3.0), (3000.0, 0.2)],
        ] {
            assert_eq!(told(&road)?.as_deref(), Some(sentence));
        }
        Ok(())
    }
}
