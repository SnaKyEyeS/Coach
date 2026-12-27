//! The lead car of a neutral [`roll_out`](super::roll_out), as a body on the road.
//!
//! **Before the flag** its rear is the line that nobody crosses: one rides right behind it, as near as
//! behind a wheel. Its pace is not made here, for it goes by the field. Nobody runs into it: who rides
//! behind it keeps off it as off a wheel, it brakes no harder than they can ([`roll_out`](super::roll_out)),
//! and beyond its rear nobody gets in any case.
//!
//! **At the flag** it drives off, smoothly and by its mirror: from the first moment on it is faster than
//! the fastest rider, by nothing at first and by more and more ([`Leaving::faster_by`]). So the gap
//! opens in the same time behind it whatever anybody gives, and nobody is towed away by it. When it is
//! [`GONE_M`] ahead of everybody it is out of the race.
//!
//! **Its shelter** is in [`shelter`](super::shelter), as a share of the air for the gap to its rear. So
//! it goes as the gap grows, and there is no moment in which it is taken away. How soon it is gone is
//! made by how the car drives off, and by nothing else.
//!
//! It drives in the middle of the road, and is no obstacle to anybody.

use serde::{Deserialize, Serialize};

use super::race::STEP_S;
use super::shelter::Place;
use super::sight::Seen;

/// How long it is, in metres: an estate car, as races have them. A round number.
pub const LENGTH_M: f64 = 4.7;
/// Where it drives, from the middle of the road, in metres.
pub(super) const ASIDE_M: f64 = 0.0;

/// How fast the gap behind it comes to open, in m/s every second ...
const OPENING: f64 = 1.5;
/// ... after so many seconds in which it comes to that evenly: nobody floors it in front of a field.
/// Both are judgement. The gap is 1 m after two seconds, 7 m after four, 19 m after six.
const SMOOTHLY_S: f64 = 2.0;
/// It gets no faster than this by itself, in m/s: 80 km/h ...
const FASTEST: f64 = 80.0 / 3.6;
/// ... but faster than the fastest rider by so much, in m/s, down whatever hill.
const FASTER_AT_LEAST: f64 = 5.0;
/// What it can gain, in m/s every second: a common car's full throttle.
const FULL_THROTTLE: f64 = 5.0;
/// So far ahead of the foremost rider it is out of the race, in metres. It has sheltered nobody since a
/// hundred, and is to be out of sight: 1.5 m of car are three or four points high there on a usual
/// screen (reckoned for a view of 50° on 1080 lines, not looked at).
pub(super) const GONE_M: f64 = 500.0;

/// It on its way out of the race.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Leaving {
    /// Where its rear is, in metres from the beginning of the course, every lap counted.
    rear_m: f64,
    speed: f64,
    /// For how long it has been, in seconds.
    since_s: f64,
}

impl Leaving {
    /// As the flag drops: from where it is, and with its speed.
    pub(super) fn from(rear_m: f64, speed: f64) -> Self {
        Self {
            rear_m,
            speed,
            since_s: 0.0,
        }
    }

    pub(super) fn rear_m(&self) -> f64 {
        self.rear_m
    }

    pub(super) fn speed(&self) -> f64 {
        self.speed
    }

    /// By how much it is faster than the fastest rider so many seconds after the flag, in m/s.
    fn faster_by(since_s: f64) -> f64 {
        let smoothly = since_s.min(SMOOTHLY_S);
        OPENING * (smoothly * smoothly / (2.0 * SMOOTHLY_S) + (since_s - smoothly))
    }

    /// A step further, ahead of these riders. None once it is gone.
    pub(super) fn drive_on(self, riders: &[Seen]) -> Option<Self> {
        // As they will be after this step, for one who speeds up.
        let speed = |seen: &Seen| seen.speed + seen.gaining.max(0.0) * STEP_S;
        let place = |seen: &Seen| seen.place.along_m + speed(seen) * STEP_S;
        let fastest = riders.iter().map(speed).fold(0.0, f64::max);
        let foremost_m = riders.iter().map(place).fold(f64::NEG_INFINITY, f64::max);
        let since_s = self.since_s + STEP_S;
        let faster_by = Self::faster_by(since_s).min(FASTER_AT_LEAST.max(FASTEST - fastest));
        let speed = (fastest + faster_by)
            .min(self.speed + FULL_THROTTLE * STEP_S)
            .max(self.speed);
        let rear_m = self.rear_m + f64::midpoint(self.speed, speed) * STEP_S;
        // Who gives a thousand watts and more at a walking pace gains more than any car, for a simulated
        // bicycle has no wheel that slips: nobody is in it all the same.
        let rear_m = rear_m.max(foremost_m);
        (rear_m - foremost_m < GONE_M).then_some(Self {
            rear_m,
            speed,
            since_s,
        })
    }

    /// Whether it may be so, if it left there: as it is read from a file.
    pub(super) fn is_sound(&self, from_m: f64) -> bool {
        // More than any road, any car and any race.
        const FURTHEST: f64 = 1e8;
        const FASTEST: f64 = 1000.0;
        const LONGEST: f64 = 1e8;
        (from_m..=FURTHEST).contains(&self.rear_m)
            && (0.0..=FASTEST).contains(&self.speed)
            && (0.0..=LONGEST).contains(&self.since_s)
    }
}

/// The rear of the car as a place, for the shelter that it gives.
pub(super) fn rear(rear_m: f64) -> Place {
    Place {
        along_m: rear_m,
        aside_m: ASIDE_M,
    }
}
