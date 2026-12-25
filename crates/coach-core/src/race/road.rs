//! The road of a race: the laps of a course up to the finish, and how it lies across.

use super::curve::{Curve, value_at};
use super::plan::MOST_BOTS;
use super::shelter::BICYCLE_LENGTH;
use crate::course::{AfterTheEnd, Course};
use crate::physics::RidingParameters;
use crate::units::{GradePercent, Metres};

/// How far from the middle of the road one may ride, in metres: a road of 6 m, and half a
/// metre left on either side.
pub(super) const EDGE: f64 = 2.5;
/// The two lines that a bunch rides in, by their distance from the middle, in metres.
pub(super) const FILE: f64 = 0.5;
/// So many riders are led by one; in a larger group two ride at the front, side by side.
const LED_BY_ONE: usize = 6;
/// From this gradient on, in percent, a road is a climb.
pub(super) const CLIMB: f32 = 3.0;

/// The gradient that a rider feels is the mean over so much road, as in a ride without
/// others.
pub(super) const SMOOTHING: Metres = Metres(20.0);
/// How finely the climbing that is left is known, in metres.
const SAMPLE: f64 = 100.0;

/// How the power is best spread, by gradient in percent: more where one is slow, less where
/// speed comes by itself. Judgement.
const BY_GRADIENT: Curve = &[
    (-6.0, 0.2),
    (-3.0, 0.6),
    (-1.0, 0.92),
    (0.0, 1.0),
    (3.0, 1.05),
    (8.0, 1.08),
];

/// What can be held up to an hour, as a multiple of FTP, by the time in seconds.
const HELD: Curve = &[(1200.0, 1.04), (3600.0, 1.0)];
/// How fast it falls beyond an hour: with the time to minus this. Judgement: over 38 studies
/// of all kinds of people, mostly on shorter efforts, it is 0.157 (Olds 1998, doi
/// 10.1007/s004210050365), and trained riders are usually given about 0.07 (from memory,
/// not checked). It is how a rider plans his tempo at the start of so long a race. What the work
/// does to his legs meanwhile is not in it, but in [`reserve`](super::reserve).
const FADING: f64 = 0.10;

/// In how many lines a group of so many rides.
pub(super) fn files(riders: usize) -> usize {
    if riders > LED_BY_ONE { 2 } else { 1 }
}

/// Between two rows at the start, from front wheel to front wheel, in metres.
pub(super) const ROWS: f64 = BICYCLE_LENGTH + 0.7;

/// How far so many riders are lined up at the start, from the last row to the first, in metres.
pub(super) fn line_up_m(riders: usize) -> f64 {
    let rows = riders.max(1).div_ceil(files(riders));
    ROWS * (rows - 1) as f64
}

/// The same for the largest field.
pub(super) fn longest_line_up() -> f64 {
    line_up_m(MOST_BOTS as usize + 1)
}

/// The road of a race.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Road {
    course: Course,
    finish_m: f64,
    /// Metres climbed since the start of a lap, every [`SAMPLE`] metres and at its end.
    climbed: Vec<f64>,
}

impl Road {
    pub(super) fn new(course: Course, finish_m: f64) -> Self {
        let lap = course.length().0;
        let mut climbed = vec![0.0];
        let (mut sum, mut from) = (0.0, 0.0);
        while from < lap {
            let to = (from + SAMPLE).min(lap);
            // The end itself, and not the start of the next lap.
            let rise = course.altitude_at(Metres(to - 1e-6)).0 - course.altitude_at(Metres(from)).0;
            sum += rise.max(0.0);
            climbed.push(sum);
            from = to;
        }
        Self {
            course,
            finish_m,
            climbed,
        }
    }

    pub(super) fn finish_m(&self) -> f64 {
        self.finish_m
    }

    pub(super) fn course(&self) -> &Course {
        &self.course
    }

    /// The gradient at so many metres from the start; level past the end of a course that
    /// does not repeat.
    pub(super) fn gradient(&self, along_m: f64) -> GradePercent {
        let at = Metres(along_m);
        if self.course.is_over_at(at) {
            GradePercent(0.0)
        } else {
            self.course.gradient_at(at, SMOOTHING)
        }
    }

    /// Metres climbed on the way there from the start.
    fn climbed(&self, along_m: f64) -> f64 {
        let (lap, into) = self.course.lap_at(Metres(along_m));
        let samples = into.0.max(0.0) / SAMPLE;
        let before = samples.floor() as usize;
        let at = |index: usize| self.climbed.get(index).or(self.climbed.last()).copied();
        let from = at(before).unwrap_or(0.0);
        let to = at(before + 1).unwrap_or(0.0);
        let laps = self.climbed.last().copied().unwrap_or(0.0) * f64::from(lap);
        laps + from + (to - from) * samples.fract()
    }

    /// Metres to climb from there to the finish.
    pub(super) fn climbing_left(&self, along_m: f64) -> f64 {
        let finish = if self.course.after_the_end() == AfterTheEnd::Over {
            self.finish_m
        } else {
            // Not yet the lap after it.
            self.finish_m - 1e-6
        };
        (self.climbed(finish) - self.climbed(along_m)).max(0.0)
    }
}

/// A number that is another one for another course: from every point of it, and what comes
/// after its end. (FNV-1a, 64 bits.)
pub(super) fn digest(course: &Course) -> u64 {
    let after = match course.after_the_end() {
        AfterTheEnd::Over => 0,
        AfterTheEnd::Loop => 1,
        AfterTheEnd::Again => 2,
    };
    let points = course.points().iter();
    let points = points.flat_map(|p| [p.distance.0.to_bits(), p.altitude.0.to_bits()]);
    digest_of([after].into_iter().chain(points))
}

/// The same of any numbers.
pub(super) fn digest_of(numbers: impl Iterator<Item = u64>) -> u64 {
    let bytes = numbers.flat_map(u64::to_le_bytes);
    bytes.fold(0xcbf2_9ce4_8422_2325, |digest, byte| {
        (digest ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// What a rider with this FTP can hold on the level for so many seconds, in watts.
pub(super) fn held_for(ftp_w: f64, seconds: f64) -> f64 {
    let fading = (seconds / 3600.0).max(1.0).powf(-FADING);
    ftp_w * value_at(HELD, seconds) * fading
}

/// How much more or less than that is best on this gradient.
pub(super) fn by_gradient(gradient: GradePercent) -> f64 {
    value_at(BY_GRADIENT, gradient.0.into())
}

/// What a rider goes by when he shares out his strength: roughly how long the rest of the
/// race takes him, in seconds, at his FTP and in the shelter that a rider has on average.
pub(super) fn time_left(
    rider: &RidingParameters,
    ftp_w: f64,
    metres_left: f64,
    climbing_left: f64,
) -> f64 {
    let speed = rider.steady_speed(ftp_w, GradePercent(0.0), 0.2).max(1.0);
    // The power that lifts so many metres is missing on the way; some of it comes back
    // on the way down, and the slower speed has less air.
    metres_left / speed + 0.75 * rider.work_to_lift(climbing_left) / ftp_w.max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn core::error::Error>>;

    /// 1 km flat, 1 km at 10 %, 1 km down at 10 %.
    fn hill() -> Result<Course, crate::course::CourseError> {
        Course::from_gradients(&[
            (Metres(1000.0), GradePercent(0.0)),
            (Metres(1000.0), GradePercent(10.0)),
            (Metres(1000.0), GradePercent(-10.0)),
        ])
    }

    #[test]
    fn the_climbing_left_counts_every_lap() -> TestResult {
        // sin(atan 0.1) = 0.0995037
        let once = Road::new(hill()?, 3000.0);
        let twice = Road::new(hill()?.repeating(), 6000.0);
        for (road, along, left) in [
            (&once, 0.0, 99.5037),
            (&once, 1500.0, 49.7519),
            (&once, 1550.0, 44.7767),
            (&once, 2500.0, 0.0),
            (&once, 4000.0, 0.0),
            (&twice, 0.0, 199.0074),
            (&twice, 1500.0, 149.2556),
            (&twice, 4500.0, 49.7519),
            (&twice, 6500.0, 0.0),
        ] {
            let found = road.climbing_left(along);
            assert!((found - left).abs() < 1e-3, "{along}: {found}, not {left}");
        }
        Ok(())
    }

    #[test]
    fn what_can_be_held_falls_with_time() {
        for (minutes, watts) in [
            (1.0, 260.0),
            (20.0, 260.0),
            (40.0, 255.0),
            (60.0, 250.0),
            // 2^-0.10 and 4^-0.10
            (120.0, 233.26),
            (240.0, 217.64),
        ] {
            let found = held_for(250.0, minutes * 60.0);
            assert!((found - watts).abs() < 0.01, "{minutes} min: {found}");
        }
    }

    /// Against the simulated bicycle itself.
    #[test]
    fn the_time_left_is_roughly_right() {
        let rider = RidingParameters::default();
        // 20 km flat alone at 250 W take 1950 s; sheltered a little less.
        let flat = time_left(&rider, 250.0, 20_000.0, 0.0);
        assert!((1700.0..1950.0).contains(&flat), "{flat}");
        // 5 km at 8 % at 250 W: 3.57 m/s, 1400 s.
        let climb = 5000.0 / rider.steady_speed(250.0, GradePercent(8.0), 0.0);
        let guess = time_left(&rider, 250.0, 5000.0, 398.7);
        assert!((guess / climb - 1.0).abs() < 0.15, "{guess} for {climb}");
    }
}
