//! What a race takes from the choices before a ride: its road and its rider. Its laps, its
//! other riders and their attacks are in [`race_setup`](crate::race_setup).

use std::sync::Arc;

use coach_core::course::{Course, CourseError};
use coach_core::physics::{DEFAULT_RIDER_MASS, RidingParameters};
use coach_core::units::{GradePercent, Metres, Watts};

use super::{Place, RideChoice, course_of, riding};
use crate::app::{Core, lock};
use crate::error::Result;
use crate::worlds;

/// Why no race can be ridden, whatever is chosen; none once the ride knows them. This is the
/// only place that says so: with `None` here the start of a race and the way to its page are
/// offered like any other.
pub(super) const NOT_YET: Option<&str> =
    Some("Races cannot be ridden yet: so far they can only be prepared.");

/// The length of a lap on the flat road, which has neither a start nor an end of its own, in
/// metres.
const FLAT_LAP: Metres = Metres(5000.0);

/// Where a race goes, and who rides it.
pub(crate) struct Ground {
    /// The road, or why the one that is chosen cannot be ridden, in a sentence.
    pub(crate) road: std::result::Result<Arc<Course>, String>,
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

fn flat_lap() -> std::result::Result<Course, CourseError> {
    Course::from_gradients(&[(FLAT_LAP, GradePercent(0.0))]).map(Course::repeating)
}

/// The road of the place that is chosen; none for the flat one, and for a world that the app
/// does not know.
fn road(core: &Core, place: &Place) -> Result<Option<Arc<Course>>> {
    let loaded = match place {
        Place::Numbers => None,
        Place::World(world) => worlds::road_of(core, world),
        Place::Course(course) => Some(course_of(core, course)?),
    };
    Ok(loaded.map(|loaded| loaded.course))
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
        Ok(None) => flat_lap()
            .map(Arc::new)
            .map_err(|error| format!("There is no road: {error}.")),
        Err(error) => Err(format!("The course cannot be read: {error}.")),
    };
    Ok(Some(Ground {
        road,
        ftp: overrides.ftp_w.map(Watts).or_else(|| today.ftp_indoors()),
        mass_kg: mass,
        riding: riding(core, mass)?,
    }))
}
