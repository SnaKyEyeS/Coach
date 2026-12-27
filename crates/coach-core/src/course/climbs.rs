//! Finding the climbs of a course.
//!
//! What counts as one was put by the owner so: a short rise has to be steep, a long one
//! need not be. One curve does that. A climb gains at least [`LEAST_GAIN`], and since the
//! gain is the length times the gradient, the least gradient rises as the length falls:
//! 667 m at 3 %, 300 m at 6.7 %, 200 m at 10 %, 150 m at 13.3 %. [`LEAST_AVERAGE`] and
//! [`SHORTEST`] are where the curve ends on either side.
//!
//! The course is looked at as it is ridden: recorded altitudes have been smoothed by
//! whoever made the course.

use super::{AfterTheEnd, Course};
use crate::units::{GradePercent, Metres};

/// Least gain of a climb, in metres. The numbers are the main session's (2026-12-24), the
/// shape the owner's; to be tuned on his route.
pub const LEAST_GAIN: f64 = 20.0;
/// Least average gradient, in percent.
pub const LEAST_AVERAGE: f64 = 3.0;
/// Shortest climb, in metres.
pub const SHORTEST: f64 = 150.0;

/// How finely the course is looked at, in metres.
const SAMPLE: f64 = 10.0;
/// A climb begins where the road reaches this gradient, in percent, ...
const FOOT_GRADIENT: f64 = 2.5;
/// ... over so many samples: 100 m. From the mock-up B3.
const FOOT_OVER: usize = 10;
/// A dip that loses less than this, in metres, does not end a climb ...
const DIP_HEIGHT: f64 = 10.0;
/// ... if a new height is reached within this distance, and within as much as was climbed
/// before: two short bergs with a flat between them are two. The first is from the
/// mock-up B3.
const DIP_LENGTH: f64 = 300.0;
/// The steepest part is that of so many samples: 100 m.
const STEEPEST_OVER: usize = 10;
/// Lengths of the stretches a climb is told in, in metres. The first of them with which
/// there are not more than [`MOST_STRETCHES`].
const STRETCHES: [f64; 4] = [100.0, 250.0, 500.0, 1000.0];
const MOST_STRETCHES: f64 = 12.0;

/// A climb of a course.
#[derive(Debug, Clone, PartialEq)]
pub struct Climb {
    /// Its foot.
    pub start: Metres,
    /// Its top. On a loop it may be past the end: the climb goes on in the next lap.
    pub end: Metres,
    /// What it gains from foot to top.
    pub gain: Metres,
    /// Its mean gradient.
    pub average: GradePercent,
    /// The steepest 100 m of it.
    pub steepest: GradePercent,
    /// It in pieces of equal length, but for the last.
    pub stretches: Vec<Stretch>,
}

/// A piece of a climb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    /// Where it begins, counted like the climb.
    pub start: Metres,
    /// Where it ends.
    pub end: Metres,
    /// Its mean gradient.
    pub gradient: GradePercent,
}

impl Climb {
    /// How long it is.
    #[must_use]
    pub fn length(&self) -> Metres {
        Metres(self.end.0 - self.start.0)
    }
}

/// Gradient in percent of so much rise over so much road.
fn percent(rise: f64, road: f64) -> f64 {
    // The road is the slope, not its shadow on the map.
    (rise / road).clamp(-0.999, 0.999).asin().tan() * 100.0
}

/// The altitude at every [`SAMPLE`] metres.
struct Samples(Vec<f64>);

impl Samples {
    fn rise(&self, from: usize, to: usize) -> f64 {
        self.0[to] - self.0[from]
    }

    /// Mean gradient between two samples.
    fn gradient(&self, from: usize, to: usize) -> f64 {
        percent(self.rise(from, to), (to - from) as f64 * SAMPLE)
    }

    /// The top of what goes up from here, if that is a climb.
    fn top(&self, foot: usize) -> usize {
        let mut top = foot;
        for here in foot + 1..self.0.len() {
            if self.0[here] > self.0[top] {
                top = here;
            }
            let climbed = (top - foot) as f64 * SAMPLE;
            let since = (here - top) as f64 * SAMPLE;
            if self.rise(here, top) >= DIP_HEIGHT || since > DIP_LENGTH.min(climbed) {
                break;
            }
        }
        top
    }

    fn is_climb(&self, foot: usize, top: usize) -> bool {
        (top - foot) as f64 * SAMPLE >= SHORTEST
            && self.rise(foot, top) >= LEAST_GAIN
            && self.gradient(foot, top) >= LEAST_AVERAGE
    }

    /// Where the climb to this top really begins: from there on the road is, taken together,
    /// steeper than a climb has to be, and before it less steep. So kilometres of false flat
    /// before a berg are not part of it.
    fn foot(&self, foot: usize, top: usize) -> usize {
        // The place lowest below a line that rises as a climb has to at least.
        let line = SAMPLE * LEAST_AVERAGE / 100.0;
        let above = |at: usize| self.0[at] - at as f64 * line;
        let lowest = |a: &usize, b: &usize| above(*a).total_cmp(&above(*b));
        (foot..top).min_by(lowest).unwrap_or(foot)
    }

    /// The first climb with its foot at `from` or later: foot and top.
    fn next(&self, from: usize) -> Option<(usize, usize)> {
        let last = self.0.len() - 1;
        (from..last).find_map(|at| {
            let ahead = (at + FOOT_OVER).min(last);
            // It rises, and does so from here on: not only at the end of what is ahead.
            let is_foot = self.gradient(at, ahead) >= FOOT_GRADIENT
                && self.gradient(at, at + 1) >= FOOT_GRADIENT;
            let top = if is_foot { self.top(at) } else { at };
            if !self.is_climb(at, top) {
                return None;
            }
            // If what is steep is too little by itself, the approach belongs to it.
            let foot = Some(self.foot(at, top)).filter(|foot| self.is_climb(*foot, top));
            Some((foot.unwrap_or(at), top))
        })
    }

    /// The steepest 100 m between two samples that are as far apart at least.
    fn steepest(&self, from: usize, to: usize) -> GradePercent {
        let gradients = (from..=to - STEEPEST_OVER).map(|at| self.gradient(at, at + STEEPEST_OVER));
        GradePercent(gradients.fold(f64::MIN, f64::max) as f32)
    }

    fn climb(&self, foot: usize, top: usize) -> Climb {
        let place = |sample: f64| Metres(sample * SAMPLE);
        let length = (top - foot) as f64 * SAMPLE;
        let is_enough = |piece: &&f64| length / **piece <= MOST_STRETCHES;
        let piece = STRETCHES.iter().find(is_enough).unwrap_or(&STRETCHES[3]);
        // A rest of less than half a piece goes with the one before.
        let count = (length / piece).round().max(1.0) as usize;
        let step = (piece / SAMPLE) as usize;
        let stretches = (0..count).map(|index| {
            let from = foot + index * step;
            let to = if index + 1 == count { top } else { from + step };
            Stretch {
                start: place(from as f64),
                end: place(to as f64),
                gradient: GradePercent(self.gradient(from, to) as f32),
            }
        });
        Climb {
            start: place(foot as f64),
            end: place(top as f64),
            gain: Metres(self.rise(foot, top)),
            average: GradePercent(self.gradient(foot, top) as f32),
            steepest: self.steepest(foot, top),
            stretches: stretches.collect(),
        }
    }
}

/// The altitudes of so many laps of a course; of one if it does not lead back to its start.
fn samples(course: &Course, laps: f64) -> Samples {
    let length = course.length().0;
    let count = (length * laps / SAMPLE).floor() as usize;
    let at = |sample: usize| course.altitude_at(Metres(sample as f64 * SAMPLE)).0;
    let mut heights: Vec<f64> = (0..=count).map(at).collect();
    if course.after_the_end() == AfterTheEnd::Again && count as f64 * SAMPLE >= length {
        // The end itself, and not the start of the next lap.
        heights[count] = course.points().last().map_or(0.0, |last| last.altitude.0);
    }
    Samples(heights)
}

/// The gradient of the steepest 100 m of a course; of all of it if it is shorter.
pub(super) fn steepest(course: &Course) -> GradePercent {
    let samples = samples(course, 1.0);
    let last = samples.0.len() - 1;
    if last < STEEPEST_OVER {
        return course.gradient_at(Metres(course.length().0 / 2.0), course.length());
    }
    samples.steepest(0, last)
}

/// The gradients of the steepest 100 m down and up between two distances of one lap.
pub(super) fn steepest_between(
    course: &Course,
    from: f64,
    to: f64,
) -> (GradePercent, GradePercent) {
    let length = course.length().0;
    let count = ((to - from).max(0.0) / SAMPLE).floor() as usize;
    let at = |sample: usize| {
        let distance = from + sample as f64 * SAMPLE;
        // The end itself, and not the start of the next lap.
        if distance >= length && course.after_the_end() == AfterTheEnd::Again {
            course.points().last().map_or(0.0, |last| last.altitude.0)
        } else {
            course.altitude_at(Metres(distance)).0
        }
    };
    let samples = Samples((0..=count).map(at).collect());
    let over = count.min(STEEPEST_OVER);
    let (mut down, mut up) = (0.0_f64, 0.0_f64);
    if over > 0 {
        for start in 0..=count - over {
            let gradient = samples.gradient(start, start + over);
            (down, up) = (down.min(gradient), up.max(gradient));
        }
    }
    (GradePercent(down as f32), GradePercent(up as f32))
}

/// The climbs of a course, in order.
pub(super) fn find(course: &Course) -> Vec<Climb> {
    let length = course.length().0;
    // Around a loop a climb may cross the seam, from the lap before or into the next.
    let laps = if course.after_the_end() == AfterTheEnd::Loop {
        3.0
    } else {
        1.0
    };
    let samples = samples(course, laps);
    let mut climbs = Vec::new();
    let mut from = 0;
    while let Some((foot, top)) = samples.next(from) {
        climbs.push(samples.climb(foot, top));
        from = top;
    }
    if laps == 1.0 {
        return climbs;
    }
    // Those of the lap in the middle: what crosses its start began in the one before.
    climbs.retain(|climb| (length..2.0 * length).contains(&climb.start.0));
    let back = |metres: &mut Metres| metres.0 -= length;
    for climb in &mut climbs {
        back(&mut climb.start);
        back(&mut climb.end);
        for stretch in &mut climb.stretches {
            back(&mut stretch.start);
            back(&mut stretch.end);
        }
    }
    climbs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::{CourseError, CoursePoint};

    /// A road of these stretches, each `(metres, percent)`.
    fn road(stretches: &[(f64, f32)]) -> Result<Course, CourseError> {
        let stretches = stretches.iter();
        let stretches = stretches.map(|&(length, grade)| (Metres(length), GradePercent(grade)));
        Course::from_gradients(&stretches.collect::<Vec<_>>())
    }

    /// Foot, length, gain and average of each climb, rounded.
    fn told(course: &Course) -> Vec<(i64, i64, i64, i64)> {
        let round = |value: f64| value.round() as i64;
        let tell = |climb: &Climb| {
            (
                round(climb.start.0),
                round(climb.length().0),
                round(climb.gain.0),
                round(f64::from(climb.average.0)),
            )
        };
        course.climbs().iter().map(tell).collect()
    }

    #[test]
    fn the_shorter_the_steeper() -> Result<(), CourseError> {
        // On a flat road, a kilometre from either end.
        let is_climb = |length: f64, grade: f32| -> Result<bool, CourseError> {
            let course = road(&[(1000.0, 0.0), (length, grade), (1000.0, 0.0)])?;
            Ok(!course.climbs().is_empty())
        };
        for (name, length, grade) in [
            ("Paterberg", 360.0, 12.9),
            ("Koppenberg", 600.0, 11.6),
            ("Oude Kwaremont", 2200.0, 4.0),
            ("long and gentle", 700.0, 3.1),
            ("a wall", 160.0, 14.0),
        ] {
            assert!(is_climb(length, grade)?, "{name}");
        }
        for (name, length, grade) in [
            ("a rise in the road", 300.0, 4.0),
            ("not enough for its length", 600.0, 3.1),
            ("a ramp", 130.0, 16.0),
            ("a false flat", 5000.0, 2.0),
            ("short", 200.0, 9.0),
        ] {
            assert!(!is_climb(length, grade)?, "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_climb_is_told_from_its_foot_to_its_top() -> Result<(), CourseError> {
        let course = road(&[
            (1000.0, 0.0),
            (400.0, 6.0),
            (200.0, 12.0),
            (400.0, 4.0),
            (900.0, -5.0),
        ])?;
        let climbs = course.climbs();
        assert_eq!(told(&course), [(1000, 1000, 64, 6)]);
        assert!((climbs[0].steepest.0 - 12.0).abs() < 0.1);
        let gradients: Vec<_> = climbs[0]
            .stretches
            .iter()
            .map(|s| s.gradient.0.round())
            .collect();
        assert_eq!(
            gradients,
            [6.0, 6.0, 6.0, 6.0, 12.0, 12.0, 4.0, 4.0, 4.0, 4.0]
        );
        // A long one is told in fewer pieces, and the rest goes with the last.
        let long = road(&[(5600.0, 7.0), (500.0, -3.0)])?.climbs();
        let ends: Vec<_> = long[0].stretches.iter().map(|s| s.end.0.round()).collect();
        assert_eq!((ends.len(), ends[0], ends[10]), (11, 500.0, 5600.0));
        Ok(())
    }

    #[test]
    fn a_dip_does_not_end_it_and_a_valley_does() -> Result<(), CourseError> {
        let dip = road(&[(800.0, 7.0), (150.0, -3.0), (800.0, 7.0), (500.0, 0.0)])?;
        assert_eq!(told(&dip), [(0, 1750, 107, 6)]);
        let valley = road(&[(800.0, 7.0), (300.0, -6.0), (800.0, 7.0), (500.0, 0.0)])?;
        assert_eq!(told(&valley), [(0, 800, 56, 7), (1100, 800, 56, 7)]);
        // Two bergs with a flat road between that is longer than the first of them.
        let bergs = road(&[(200.0, 12.0), (250.0, 0.0), (200.0, 12.0), (500.0, 0.0)])?;
        assert_eq!(told(&bergs), [(0, 200, 24, 12), (450, 200, 24, 12)]);
        Ok(())
    }

    /// 2 km down, 1 km flat, 2 km up, as a loop that begins `shift` metres into it.
    fn loop_from(shift: f64) -> Result<Course, CourseError> {
        let altitude = |at: f64| {
            let at = at % 5000.0;
            let down = 100.0 - at.min(2000.0) * 0.05;
            down + (at - 3000.0).max(0.0) * 0.05
        };
        let points = (0..=500).map(|index| {
            let distance = f64::from(index) * 10.0;
            CoursePoint {
                distance: Metres(distance),
                altitude: Metres(altitude(distance + shift)),
                position: None,
            }
        });
        Ok(Course::new(points.collect())?.repeating())
    }

    #[test]
    fn a_gentle_approach_is_no_part_of_the_climb() -> Result<(), CourseError> {
        // 3.4 km at 3.2 % as a whole; what is steep in it is a climb by itself.
        let berg = road(&[(3000.0, 2.6), (400.0, 8.0), (500.0, -8.0)])?;
        assert_eq!(told(&berg), [(3000, 400, 32, 8)]);
        // What is steep is too little by itself: it is one, or none.
        let one = road(&[(600.0, 2.9), (150.0, 7.0), (500.0, -8.0)])?;
        assert_eq!(told(&one), [(0, 750, 28, 4)]);
        // The top is the highest place: a false flat behind the steep part belongs to it,
        // as it does to the Oude Kwaremont.
        let kwaremont = road(&[(300.0, 4.0), (700.0, 7.5), (1200.0, 1.7), (500.0, -4.0)])?;
        assert_eq!(told(&kwaremont), [(0, 2200, 85, 4)]);
        Ok(())
    }

    #[test]
    fn the_seam_of_a_loop_does_not_cut_a_climb() -> Result<(), CourseError> {
        assert_eq!(told(&loop_from(0.0)?), [(3000, 2000, 100, 5)]);
        // It begins in the middle of the climb: that is one climb, whose foot is late in
        // the lap and whose top is in the next.
        assert_eq!(told(&loop_from(4000.0)?), [(4000, 2000, 100, 5)]);
        // A lap that first goes down for kilometres is like any other.
        assert_eq!(told(&loop_from(4990.0)?), [(3010, 2000, 100, 5)]);
        // What starts again elsewhere is cut where it ends.
        let up = road(&[(500.0, 0.0), (1000.0, 6.0)])?.repeating();
        assert_eq!(told(&up), [(500, 1000, 60, 6)]);
        Ok(())
    }

    #[test]
    fn a_flat_road_and_a_short_one_have_none() -> Result<(), CourseError> {
        assert_eq!(road(&[(5000.0, 0.0)])?.climbs(), []);
        assert_eq!(road(&[(5.0, 10.0)])?.climbs(), []);
        assert_eq!(road(&[(5000.0, 0.0)])?.repeating().climbs(), []);
        Ok(())
    }

    #[test]
    fn the_steepest_of_a_stretch_and_what_it_climbs() -> Result<(), CourseError> {
        let course = road(&[(1000.0, 0.0), (500.0, 8.0), (500.0, -10.0), (1000.0, 0.0)])?;
        let between = |from, to| {
            let (down, up) = course.steepest_between(Metres(from), Metres(to));
            (down.0.round(), up.0.round())
        };
        assert_eq!(between(0.0, 1000.0), (0.0, 0.0));
        assert_eq!(between(0.0, 1500.0), (0.0, 8.0));
        assert_eq!(between(1500.0, 3000.0), (-10.0, 0.0));
        // Before the start of a loop is the end of the lap before.
        let around = road(&[(500.0, 8.0), (500.0, -8.0)])?.repeating();
        let (down, up) = around.steepest_between(Metres(-500.0), Metres(0.0));
        assert_eq!((down.0.round(), up.0.round()), (-8.0, 0.0));
        let rises = |from| course.ascent_from(Metres(from)).0.round();
        assert_eq!(
            (rises(0.0), rises(1250.0), rises(1500.0)),
            (40.0, 20.0, 0.0)
        );
        Ok(())
    }
}
