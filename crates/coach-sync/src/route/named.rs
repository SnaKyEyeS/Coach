//! Where along a road a named place lies.

use coach_core::course::{Course, LatLon};

/// A place further from the road than this is not on it: a waypoint is often put beside the
/// road, at a door or at a view, and seldom with more care than this.
const FURTHEST_M: f64 = 100.0;
/// A road that comes by again is there when it is about as near, to this.
const AS_NEAR_M: f64 = 10.0;
/// Metres of a degree of latitude, on average.
const DEGREE_M: f64 = 111_195.0;

/// How far along the road the place is, in metres: at the nearest point, and the first time
/// if the road comes by more than once. If it is not on the road, how far off it is.
pub(super) fn along(course: &Course, place: LatLon) -> Result<f64, String> {
    // Flat is good enough next to the road, and what is far off is far off.
    let narrow = place.latitude.to_radians().cos();
    let away = |at: LatLon| {
        let east = (at.longitude - place.longitude) * narrow;
        (at.latitude - place.latitude).hypot(east) * DEGREE_M
    };
    let points: Vec<(f64, f64)> = course
        .points()
        .iter()
        .filter_map(|point| Some((point.distance.0, away(point.position?))))
        .collect();
    let nearest = points
        .iter()
        .map(|(_, away)| *away)
        .fold(f64::MAX, f64::min);
    if nearest > FURTHEST_M {
        return Err(format!("it is {nearest:.0} m from the road"));
    }
    let first_time = points
        .iter()
        .skip_while(|(_, away)| *away > nearest + AS_NEAR_M)
        .take_while(|(_, away)| *away <= nearest + AS_NEAR_M);
    let there = first_time.min_by(|(_, a), (_, b)| a.total_cmp(b));
    Ok(there.map_or(0.0, |(distance, _)| *distance))
}
