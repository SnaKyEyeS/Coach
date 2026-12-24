//! How far a workout gets on a road: ridden beforehand by the same virtual bicycle that is
//! ridden afterwards.

use std::sync::Arc;
use std::time::Duration;

use coach_core::course::{AfterTheEnd, Course};
use coach_core::physics::{RidingParameters, VirtualBike};
use coach_core::units::{GradePercent, Metres, Watts};
use serde::{Deserialize, Serialize};

use crate::view::format::distance;

/// Stretch of road over which the gradient is averaged, as in the ride.
const SMOOTHING: Metres = Metres(20.0);
/// What is assumed of a step that asks for nothing, as a share of the FTP.
pub(super) const UNASKED: f64 = 0.6;

/// How far the workout that is chosen gets on a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reach {
    /// Metres, about.
    pub distance_m: f64,
    /// The same in laps; none on a road that does not begin again.
    pub laps: Option<f64>,
    /// It gets to the end of the route.
    pub is_whole: bool,
    /// It in words: "This workout gets about 1.9 laps far, 21 km".
    pub text: String,
}

/// The power of a workout second by second, and the bicycle it moves.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pace {
    pub(super) watts: Arc<[f64]>,
    pub(super) riding: RidingParameters,
}

impl Pace {
    /// How far it gets; on a flat road without a course.
    pub(super) fn reach(&self, course: Option<&Course>) -> Reach {
        let mut bike = VirtualBike::new(self.riding);
        let mut is_whole = false;
        for &watts in self.watts.iter() {
            let gradient = match course {
                Some(course) if course.is_over_at(bike.distance()) => {
                    is_whole = true;
                    break;
                }
                Some(course) => course.gradient_at(bike.distance(), SMOOTHING),
                None => GradePercent(0.0),
            };
            bike.advance(Watts::rounded(watts), gradient, Duration::from_secs(1));
        }
        let ridden = bike.distance().0;
        let length = course.map(|course| course.length().0);
        let repeats = course.is_some_and(|course| course.after_the_end() != AfterTheEnd::Over);
        let laps = length.filter(|_| repeats).map(|length| ridden / length);
        let distance_m = length.filter(|_| is_whole).unwrap_or(ridden);
        let km = distance(distance_m);
        Reach {
            distance_m,
            laps,
            is_whole,
            text: match (laps, length) {
                (Some(laps), _) => format!("This workout gets about {laps:.1} laps far, {km}"),
                (None, Some(_)) if is_whole => {
                    format!("This workout is long enough for the whole route, {km}")
                }
                (None, Some(length)) => {
                    format!("This workout gets about {km} of {} far", distance(length))
                }
                (None, None) => format!("This workout gets about {km} far"),
            },
        }
    }
}
