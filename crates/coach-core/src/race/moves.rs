//! Bicycles do not go through one another: who may go aside, and how far each may go along.
//!
//! It is what makes sure of it, and not what riders ride by: they keep their distance
//! themselves ([`drive`](super::drive)), and are held up here only when that failed.
//!
//! A step is looked at in two halves. First those who want to go aside do so, one after
//! another, if nobody is there; then all go along, the foremost first, and nobody further
//! than up to the one ahead of him. So bicycles that were apart before are so after it.

use super::lane::Lane;
use super::shelter::{BICYCLE_LENGTH, Place};
use super::sight::APART;

/// Fastest way aside, in m/s.
const FASTEST_ASIDE: f64 = 0.8;
/// ... which it takes some speed along the road for. A bicycle does not go sideways, but
/// who stands behind somebody who does not go on can step around him.
const ASIDE_STANDING: f64 = 0.2;
const ASIDE_PER_SPEED: f64 = 0.1;
/// So much air is left ahead and behind when going aside, in metres.
const AIR: f64 = 0.05;

/// How fast one goes aside at this speed along the road, both in m/s.
pub(super) fn speed_aside(speed: f64) -> f64 {
    FASTEST_ASIDE.min(ASIDE_STANDING + ASIDE_PER_SPEED * speed)
}

/// The line of a rider on this lane after `seconds`, on his way to the one he wants.
pub(super) fn aside(lane: Lane, from_m: f64, wanted_m: f64, speed: f64, seconds: f64) -> f64 {
    let most = speed_aside(speed) * seconds;
    let wanted = if wanted_m.is_finite() {
        wanted_m
    } else {
        from_m
    };
    lane.within(from_m + (lane.within(wanted) - from_m).clamp(-most, most))
}

/// Whether a bicycle may go from its place to this line: nobody is there, or it moves away
/// from him.
pub(super) fn is_free(from: Place, line_m: f64, others: impl Iterator<Item = Place>) -> bool {
    !others.into_iter().any(|other| {
        let after = (line_m - other.aside_m).abs();
        (from.along_m - other.along_m).abs() < BICYCLE_LENGTH + AIR
            && after < APART
            && after < (from.aside_m - other.aside_m).abs()
    })
}

/// How far a bicycle may go at most: up to the nearest of those who were ahead of it.
/// `others` are their places before this step, but on the lines they have now, and how far
/// they have come in it.
pub(super) fn furthest(from: Place, others: impl Iterator<Item = (Place, f64)>) -> f64 {
    others
        .filter(|(before, _)| {
            before.along_m > from.along_m && (before.aside_m - from.aside_m).abs() < APART
        })
        .map(|(_, after_m)| after_m - BICYCLE_LENGTH)
        .fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn place(along_m: f64, aside_m: f64) -> Place {
        Place { along_m, aside_m }
    }

    #[test]
    fn aside_step_by_step_and_never_off_the_road() {
        let lane = Lane::of(6.0);
        assert!((aside(lane, 0.0, 2.0, 10.0, 0.1) - 0.08).abs() < 1e-12);
        assert!((aside(lane, 0.0, -2.0, 2.0, 0.1) + 0.04).abs() < 1e-12);
        assert!((aside(lane, 1.0, 2.0, 0.0, 0.1) - 1.02).abs() < 1e-12);
        assert_eq!(aside(lane, 2.5, 9.0, 10.0, 0.1), 2.5);
        assert_eq!(aside(lane, 1.0, f64::NAN, 10.0, 0.1), 1.0);
    }

    #[test]
    fn nobody_goes_into_another() {
        let from = place(100.0, 0.0);
        let free = |line, other| is_free(from, line, [other].into_iter());
        assert!(!free(0.1, place(100.5, 0.55)));
        // Far enough ahead, or aside.
        assert!(free(0.1, place(101.8, 0.55)));
        assert!(free(0.1, place(100.5, 0.7)));
        // Away from him.
        assert!(free(-0.1, place(100.5, 0.4)));
    }

    #[test]
    fn nobody_goes_past_one_ahead_in_his_line() {
        let from = place(100.0, 0.0);
        let others = [
            (place(110.0, 0.4), 111.0),
            (place(105.0, -0.6), 105.1),
            (place(98.0, 0.0), 99.0),
        ];
        assert_eq!(furthest(from, others.into_iter()), 111.0 - BICYCLE_LENGTH);
        assert_eq!(furthest(from, [].into_iter()), f64::INFINITY);
    }
}
