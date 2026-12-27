//! The laps of a course, one after another, and where on them an attack may start.

use super::plan::AttackStart;
use super::road::{digest, digest_of, line_up_m};
use super::roll_out;
use crate::course::Course;

/// Closer to the line than this, in metres, everybody sprints and nobody attacks: judgement.
const SPRINT_M: f64 = 300.0;
/// The same as a share of a race that is short.
const SPRINT_SHARE: f64 = 0.1;
/// Whoever points this close to the foot of a climb means the foot: as a share of the race,
/// and in metres at most.
const NEAR_SHARE: f64 = 0.01;
const NEAR_M: f64 = 250.0;
/// The last part of a race: there an attack is told by what is left.
pub(super) const LAST_PART: f64 = 1.0 / 3.0;
/// Places are told in steps of so many metres.
const STEP_M: f64 = 10.0;

/// A course ridden so many times.
#[derive(Debug, Clone, PartialEq)]
pub struct Laps {
    count: u32,
    /// To know the course by.
    course: u64,
    lap_m: f64,
    /// Where the climbs of one lap begin.
    feet_m: Vec<f64>,
    /// The neutral metres before the race, and where its last row is when they are over.
    neutral_m: f64,
    start_m: f64,
    /// So many metres of it were asked for.
    wanted_m: u32,
}

/// Where a climb of a race begins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foot {
    /// Which climb of the race it is, from 1, every lap counted.
    pub number: u32,
    /// The lap it is in, from 1.
    pub lap: u32,
    /// Which climb of that lap it is, from 1.
    pub in_lap: u32,
    /// Where it is, in metres from the beginning of the course, every lap counted.
    pub at_m: f64,
}

/// Why an attack cannot start where it is told to.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum Misplaced {
    /// The race has climbs, but not so many.
    #[error("is climb {number}, and the race has {count}, all laps counted")]
    NoSuchClimb {
        /// The climb that is asked for, from 1.
        number: u32,
        /// How many there are.
        count: u32,
    },
    /// The field still rolls out there, and nobody attacks.
    #[error("is {at_m:.0} m into the course, and the race begins only after {start_m:.0} m")]
    BeforeTheStart {
        /// Where it is told to start, in metres from the beginning of the course.
        at_m: f64,
        /// Where the race begins.
        start_m: f64,
    },
    /// The race has no climb at all.
    #[error("is climb {number}, and the race has none")]
    NoClimbs {
        /// The climb that is asked for, from 1.
        number: u32,
    },
    /// The race is over before.
    #[error("is {at_m} m into the race, which is over after {finish_m:.0} m")]
    AfterTheFinish {
        /// Where it is told to start, in metres from the beginning of the course.
        at_m: f64,
        /// The length of the race.
        finish_m: f64,
    },
    /// It is told from the finish, and is before the start or not before the finish.
    #[error(
        "must be more than 0 m and at most the {finish_m:.0} m of the race before the finish, \
         not {before_m} m"
    )]
    NotBeforeTheFinish {
        /// So many metres before the finish.
        before_m: f64,
        /// The length of the race.
        finish_m: f64,
    },
}

impl Laps {
    /// So many laps of this course.
    #[must_use]
    pub fn new(course: &Course, count: u32) -> Self {
        Self::after_a_roll_out(course, count, 0)
    }

    /// The same with a neutral roll-out of so many metres before the race. On a loop these are the
    /// last ones of the lap before, and nothing about the laps is another. On any other road they
    /// are the first ones, at most a quarter of it, and the race is what remains.
    #[must_use]
    pub fn after_a_roll_out(course: &Course, count: u32, wanted_m: u32) -> Self {
        let lap_m = course.length().0;
        let finish_m = lap_m * f64::from(count);
        let (neutral_m, start_m) = roll_out::on_the_road(course, finish_m, wanted_m.into());
        Self {
            count,
            course: digest(course),
            lap_m,
            feet_m: course.climbs().iter().map(|climb| climb.start.0).collect(),
            neutral_m,
            start_m,
            wanted_m,
        }
    }

    /// How many laps.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    /// A number that is another one for another course, for more laps or fewer, for another seed,
    /// and for a race that begins elsewhere on the course.
    #[must_use]
    pub fn digest(&self, seed: u32) -> u64 {
        let begins = (self.start_m > 0.0).then(|| self.start_m.to_bits());
        let all = [self.course, self.count.into(), seed.into()];
        digest_of(all.into_iter().chain(begins))
    }

    /// How many metres the field rolls out before the race, 0 for none: on a road that is no loop
    /// perhaps fewer than were asked for.
    #[must_use]
    pub fn neutral_m(&self) -> f64 {
        self.neutral_m
    }

    /// How many metres of that were asked for.
    #[must_use]
    pub fn wanted_neutral_m(&self) -> u32 {
        self.wanted_m
    }

    /// Where the race begins, in metres from the beginning of the course: 0 but after a roll-out
    /// on a road that is no loop. The first of the field are some metres further by then, as in
    /// any race.
    #[must_use]
    pub fn start_m(&self) -> f64 {
        self.start_m
    }

    /// How long the race is, in metres.
    #[must_use]
    pub fn race_m(&self) -> f64 {
        self.finish_m() - self.start_m
    }

    /// The length of one, in metres.
    #[must_use]
    pub fn lap_m(&self) -> f64 {
        self.lap_m
    }

    /// Where the race ends, in metres from the beginning of the course.
    #[must_use]
    pub fn finish_m(&self) -> f64 {
        self.lap_m * f64::from(self.count)
    }

    /// How many climbs the race has.
    #[must_use]
    pub fn climb_count(&self) -> u32 {
        self.climbs_a_lap().saturating_mul(self.count)
    }

    /// How many climbs one lap has.
    #[must_use]
    pub fn climbs_a_lap(&self) -> u32 {
        u32::try_from(self.feet_m.len()).unwrap_or(u32::MAX)
    }

    /// This climb of the race, from 1.
    #[must_use]
    pub fn foot(&self, number: u32) -> Option<Foot> {
        let index = number.checked_sub(1)?;
        let lap = index.checked_div(self.climbs_a_lap())?;
        let in_lap = index % self.climbs_a_lap();
        let foot = self.feet_m.get(in_lap as usize)?;
        (lap < self.count).then(|| Foot {
            number,
            lap: lap + 1,
            in_lap: in_lap + 1,
            at_m: foot + f64::from(lap) * self.lap_m,
        })
    }

    /// The climbs of the race, in their order.
    pub fn feet(&self) -> impl Iterator<Item = Foot> + '_ {
        (1..=self.climb_count()).filter_map(|number| self.foot(number))
    }

    /// Where that is, in metres from the beginning of the course, every lap counted.
    ///
    /// # Errors
    /// [`Misplaced`] if the race has no such place, or is over there.
    pub fn place(&self, start: AttackStart) -> Result<f64, Misplaced> {
        let at_m = self.place_on_the_course(start)?;
        if self.start_m > 0.0 && at_m < self.start_m {
            let start_m = self.start_m;
            return Err(Misplaced::BeforeTheStart { at_m, start_m });
        }
        Ok(at_m)
    }

    /// The same, wherever the race begins.
    fn place_on_the_course(&self, start: AttackStart) -> Result<f64, Misplaced> {
        let finish_m = self.finish_m();
        match start {
            AttackStart::DistanceM(at_m) if at_m < finish_m => Ok(at_m),
            AttackStart::DistanceM(at_m) => Err(Misplaced::AfterTheFinish { at_m, finish_m }),
            AttackStart::BeforeFinishM(before_m) if before_m > 0.0 && before_m <= finish_m => {
                Ok(finish_m - before_m)
            }
            AttackStart::BeforeFinishM(before_m) => {
                Err(Misplaced::NotBeforeTheFinish { before_m, finish_m })
            }
            AttackStart::Climb(number) => {
                let missing = match self.climb_count() {
                    0 => Misplaced::NoClimbs { number },
                    count => Misplaced::NoSuchClimb { number, count },
                };
                self.foot(number).map(|foot| foot.at_m).ok_or(missing)
            }
        }
    }

    /// Whether so many riders have room to line up: the race is longer than their rows.
    #[must_use]
    pub fn has_room(&self, riders: usize) -> bool {
        self.finish_m() > self.start_m + line_up_m(riders)
    }

    /// From where to where an attack makes sense, in metres: past the rows in which so many
    /// riders line up, and before everybody sprints. None in a race that is over by then.
    #[must_use]
    pub fn open_road(&self, riders: usize) -> Option<(f64, f64)> {
        let finish = self.finish_m();
        let (from, to) = (
            self.start_m + line_up_m(riders) + 1.0,
            finish - SPRINT_M.min(finish * SPRINT_SHARE),
        );
        (from < to).then_some((from, to))
    }

    /// The start that somebody means who points here, in a race of so many riders: on the
    /// [open road](Self::open_road); at the foot of a climb if one is close; told by what is
    /// left in the last third, and by what is ridden before. None if there is no open road.
    #[must_use]
    pub fn start_near(&self, at_m: f64, riders: usize) -> Option<AttackStart> {
        let (from, to) = self.open_road(riders)?;
        let finish = self.finish_m();
        // No number is the beginning.
        let at_m = if at_m > from { at_m.min(to) } else { from };
        let near = NEAR_M.min(finish * NEAR_SHARE);
        let feet = self
            .feet()
            .filter(|foot| (from..=to).contains(&foot.at_m))
            .map(|foot| ((foot.at_m - at_m).abs(), foot))
            .filter(|(away, _)| *away <= near);
        if let Some((_, foot)) = feet.min_by(|a, b| a.0.total_cmp(&b.0)) {
            return Some(AttackStart::Climb(foot.number));
        }
        self.start_at(at_m, riders)
    }

    /// The same without going to a climb close by.
    #[must_use]
    pub fn start_at(&self, at_m: f64, riders: usize) -> Option<AttackStart> {
        let (from, to) = self.open_road(riders)?;
        let finish = self.finish_m();
        let at_m = if at_m > from { at_m.min(to) } else { from };
        // In whole steps, unless the open road is shorter than one.
        let stepped = |metres: f64, low: f64, high: f64| {
            ((metres / STEP_M).round() * STEP_M).clamp(low, high)
        };
        Some(if at_m >= finish * (1.0 - LAST_PART) {
            AttackStart::BeforeFinishM(stepped(finish - at_m, finish - to, finish - from))
        } else {
            AttackStart::DistanceM(stepped(at_m, from, to))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::{GradePercent, Metres};

    type TestResult = Result<(), Box<dyn core::error::Error>>;

    /// 10 km with climbs from about 2 and 6 km on.
    fn course() -> Result<Course, crate::course::CourseError> {
        Course::from_gradients(&[
            (Metres(2000.0), GradePercent(0.0)),
            (Metres(1000.0), GradePercent(6.0)),
            (Metres(3000.0), GradePercent(-2.0)),
            (Metres(1000.0), GradePercent(5.0)),
            (Metres(3000.0), GradePercent(0.0)),
        ])
    }

    #[test]
    fn the_climbs_of_every_lap_are_counted() -> TestResult {
        let laps = Laps::new(&course()?, 3);
        assert_eq!((laps.climb_count(), laps.finish_m()), (6, 30_000.0));
        let found: Vec<_> = laps.feet().map(|f| (f.number, f.lap, f.in_lap)).collect();
        assert_eq!(
            found,
            [
                (1, 1, 1),
                (2, 1, 2),
                (3, 2, 1),
                (4, 2, 2),
                (5, 3, 1),
                (6, 3, 2)
            ]
        );
        let (first, third) = (laps.foot(1), laps.foot(3));
        assert_eq!(
            first.map(|foot| foot.at_m + 10_000.0),
            third.map(|foot| foot.at_m)
        );
        assert_eq!((laps.foot(0), laps.foot(7)), (None, None));

        let flat = Course::from_gradients(&[(Metres(500.0), GradePercent(0.0))])?;
        let flat = Laps::new(&flat, 2);
        assert_eq!((flat.climb_count(), flat.foot(1)), (0, None));
        Ok(())
    }

    #[test]
    fn whoever_points_at_the_road_means_a_place_that_makes_sense() -> TestResult {
        let laps = Laps::new(&course()?, 2);
        let foot = laps.foot(3).ok_or("no third climb")?.at_m;
        let points = |at| laps.start_near(at, 12);
        assert_eq!(points(foot + 180.0), Some(AttackStart::Climb(3)));
        assert_eq!(points(foot - 180.0), Some(AttackStart::Climb(3)));
        assert_eq!(points(9004.0), Some(AttackStart::DistanceM(9000.0)));
        assert_eq!(points(17_604.0), Some(AttackStart::BeforeFinishM(2400.0)));
        // Not in the rows, and not in the sprint.
        let (from, to) = laps.open_road(12).ok_or("no open road")?;
        for (at, place) in [
            (-5.0, from),
            (f64::NAN, from),
            (3.0, from),
            (20_000.0, to),
            (f64::INFINITY, to),
        ] {
            let start = points(at).ok_or("no place")?;
            assert!((laps.place(start)? - place).abs() < 1e-6, "{at}: {start:?}");
        }
        Ok(())
    }

    #[test]
    fn a_race_no_longer_than_its_rows_has_no_open_road() -> TestResult {
        let course = Course::from_gradients(&[(Metres(24.0), GradePercent(0.0))])?;
        let laps = Laps::new(&course, 1);
        assert_eq!(
            (laps.open_road(21), laps.start_near(10.0, 21)),
            (None, None)
        );
        let start = laps.start_near(10.0, 2).ok_or("two have room")?;
        assert!(laps.place(start)? > line_up_m(2));
        Ok(())
    }
}
