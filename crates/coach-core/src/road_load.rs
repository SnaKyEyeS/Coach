//! What the road asks of the rider here: how steep it is, and how much of the air the riders
//! around him keep off.
//!
//! The two are not one. A slope weighs the same at any speed; a shelter is a share of the air
//! drag, which goes with the square of the speed. Told as a slope it would be right at one
//! speed only.

use crate::physics::{RidingParameters, air_left, within_limits};
use crate::units::GradePercent;

/// The load of the road at one place.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadLoad {
    /// The gradient.
    pub gradient: GradePercent,
    /// Within its limits, and a number.
    shelter: f64,
}

impl RoadLoad {
    /// This gradient behind this shelter: the share of the air drag that others save the
    /// rider, 0 alone, 0.35 close behind a wheel. One out of range is put within it, and what
    /// is not a number is none.
    #[must_use]
    pub fn new(gradient: GradePercent, shelter: f64) -> Self {
        Self {
            gradient,
            shelter: within_limits(shelter),
        }
    }

    /// The road of a rider on his own.
    #[must_use]
    pub fn alone(gradient: GradePercent) -> Self {
        Self::new(gradient, 0.0)
    }

    /// The shelter, from [`LEAST_SHELTER`](crate::physics::LEAST_SHELTER) to
    /// [`MOST_SHELTER`](crate::physics::MOST_SHELTER).
    #[must_use]
    pub fn shelter(&self) -> f64 {
        self.shelter
    }

    /// Rider and bicycle as the air finds them behind it.
    #[must_use]
    pub fn sheltered(&self, riding: &RidingParameters) -> RidingParameters {
        RidingParameters {
            drag_area: riding.drag_area * air_left(self.shelter),
            ..*riding
        }
    }
}

/// A shelter that changes with the time ridden, to be played without a race.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayedShelter {
    /// Seconds and the shelter then, in the order of time.
    points: Vec<(f64, f64)>,
}

impl PlayedShelter {
    /// One that goes in straight lines from point to point: seconds and the shelter then. Before
    /// the first and after the last it stays. Points that are no numbers are left out.
    #[must_use]
    pub fn new(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        let mut points: Vec<_> = points
            .into_iter()
            .filter(|(at, shelter)| at.is_finite() && shelter.is_finite())
            .collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { points }
    }

    /// Its points.
    #[must_use]
    pub fn points(&self) -> &[(f64, f64)] {
        &self.points
    }

    /// The shelter after so many seconds; 0 if there is nothing to play.
    #[must_use]
    pub fn at(&self, seconds: f64) -> f64 {
        let after = self.points.partition_point(|&(at, _)| at <= seconds);
        let before = after
            .checked_sub(1)
            .and_then(|before| self.points.get(before));
        match (before, self.points.get(after)) {
            (Some(&(from, was)), Some(&(to, is))) => {
                was + (is - was) * (seconds - from) / (to - from)
            }
            (Some(&(_, shelter)), None) | (None, Some(&(_, shelter))) => shelter,
            (None, None) => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two ways a shelter goes: into the speed, and into what a trainer is told. On both it
    /// is taken off once, and the same.
    #[test]
    fn the_speed_and_the_trainer_feel_the_same_shelter_once() {
        use crate::physics::{LEAST_SHELTER, MOST_SHELTER};
        let riding = RidingParameters::default();
        for shelter in [LEAST_SHELTER, 0.0, 0.2, 0.35, 0.65, MOST_SHELTER] {
            for gradient in [-3.0, 0.0, 6.0].map(GradePercent) {
                let told = RoadLoad::new(gradient, shelter).sheltered(&riding);
                assert!((told.drag_area - riding.drag_area * (1.0 - shelter)).abs() < 1e-12);
                let trainer = told.power_at(11.0, gradient, 0.0, 0.0);
                let speed = riding.power_at(11.0, gradient, shelter, 0.0);
                assert!((trainer - speed).abs() < 1e-9, "{shelter} {gradient:?}");
            }
        }
    }

    #[test]
    fn a_shelter_is_the_share_of_the_drag_that_is_saved() {
        let riding = RidingParameters::default();
        let left = |shelter| {
            let load = RoadLoad::new(GradePercent(3.0), shelter);
            load.sheltered(&riding).drag_area / riding.drag_area
        };
        for (shelter, expected) in [(0.35, 0.65), (-0.07, 1.07), (1.0, 0.0), (-3.0, 1.07)] {
            assert!((left(shelter) - expected).abs() < 1e-12, "{shelter}");
        }
        // Alone it is the very same, to the last bit.
        for shelter in [0.0, f64::NAN] {
            assert_eq!(left(shelter).to_bits(), 1.0_f64.to_bits());
        }
    }

    #[test]
    fn a_shelter_is_played_from_point_to_point() {
        let played = PlayedShelter::new([(10.0, 0.3), (0.0, 0.1), (11.0, 0.0), (f64::NAN, 1.0)]);
        for (at, expected) in [
            (-1.0, 0.1),
            (5.0, 0.2),
            (10.5, 0.15),
            (11.0, 0.0),
            (99.0, 0.0),
        ] {
            assert!((played.at(at) - expected).abs() < 1e-12, "{at}");
        }
        assert_eq!(PlayedShelter::default().at(5.0).to_bits(), 0);
    }
}
