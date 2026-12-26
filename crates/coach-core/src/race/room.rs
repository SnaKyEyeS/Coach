//! Room for the attacks of one rider: they come one after another, and never two at once.
//!
//! How far an attack reaches is an estimate: as if the rider had the speed at once that its
//! power comes to on each stretch of road, alone in the wind. In the race he comes up to speed
//! first, and may lack the legs for all of it.

use super::laps::Laps;
use super::plan::{Attack, AttackStart};
use super::road::SMOOTHING;
use crate::course::Course;
use crate::physics::RidingParameters;
use crate::units::Metres;

/// Halvings in the search for the last place from which an attack ends in time: to a metre on
/// any course.
const HALVINGS: u32 = 24;
/// Two places closer than this, in metres, are one.
const SAME: f64 = 1e-6;
/// Places are told in such steps, in metres; see [`Laps::start_at`].
const STEP_M: f64 = 10.0;

/// The road and the rider whose attacks are planned.
#[derive(Debug, Clone, Copy)]
pub struct Room<'a> {
    /// The course.
    pub course: &'a Course,
    /// Its laps.
    pub laps: &'a Laps,
    /// He on his bicycle.
    pub rider: RidingParameters,
    /// His FTP in watts.
    pub ftp_w: f64,
}

impl Room<'_> {
    /// Where the attack is over that starts here, in metres from the beginning of the course,
    /// and at the finish at the latest.
    fn end_of(&self, attack: &Attack, from_m: f64) -> f64 {
        let power_w = attack.strength_percent_own_ftp / 100.0 * self.ftp_w;
        let finish_m = self.laps.finish_m();
        let mut at_m = from_m;
        for _ in 0..attack.duration_s {
            if at_m >= finish_m {
                return finish_m;
            }
            let gradient = self.course.gradient_at(Metres(at_m), SMOOTHING);
            at_m += self.rider.steady_speed(power_w, gradient, 0.0);
        }
        at_m.min(finish_m)
    }

    /// From where to where these attacks reach. One that has no place on this road has none.
    fn taken(&self, others: &[Attack]) -> Vec<(f64, f64)> {
        let places = others.iter().filter_map(|other| {
            let from_m = self.laps.place(other.start).ok()?;
            Some((from_m, self.end_of(other, from_m)))
        });
        places.collect()
    }

    fn is_free_at(&self, attack: &Attack, from_m: f64, taken: &[(f64, f64)]) -> bool {
        let to_m = self.end_of(attack, from_m);
        // Two at the very same place overlap, however short they are.
        let is_apart = |(from, to): &(f64, f64)| to_m <= from + SAME || from_m >= to - SAME;
        taken.iter().all(is_apart)
    }

    /// Whether an attack overlaps none of the same rider's others.
    #[must_use]
    pub fn is_free(&self, attack: &Attack, others: &[Attack]) -> bool {
        self.laps
            .place(attack.start)
            .is_ok_and(|from_m| self.is_free_at(attack, from_m, &self.taken(others)))
    }

    /// The start nearest to this place from which an attack overlaps none of the same rider's
    /// others, in a race of so many riders. The attack's own start does not count. None if
    /// there is no room.
    #[must_use]
    pub fn nearest(
        &self,
        at_m: f64,
        attack: &Attack,
        others: &[Attack],
        riders: usize,
    ) -> Option<AttackStart> {
        let taken = self.taken(others);
        let wanted = self.laps.start_near(at_m, riders)?;
        let wanted_m = self.laps.place(wanted).ok()?;
        if self.is_free_at(attack, wanted_m, &taken) {
            return Some(wanted);
        }
        // The nearest room is right after one of the others, or as close before one as ends in
        // time; or a step further away, if telling it in whole steps brings it too close.
        let (first, last) = self.laps.open_road(riders)?;
        let mut places: Vec<f64> = taken
            .iter()
            .flat_map(|&(from, to)| {
                let before = self.last_that_ends_by(attack, first, from);
                let before = before.map(|at| [at, at - STEP_M]);
                before.into_iter().flatten().chain([to, to + STEP_M])
            })
            .filter(|at| (first..=last).contains(at))
            .collect();
        places.sort_by(|a, b| (a - at_m).abs().total_cmp(&(b - at_m).abs()));
        // The foot of a climb if that is close and free as well, else the place itself.
        let starts = places.into_iter().flat_map(|at| {
            [
                self.laps.start_near(at, riders),
                self.laps.start_at(at, riders),
            ]
        });
        starts.flatten().find(|start| {
            let place = self.laps.place(*start);
            place.is_ok_and(|from_m| self.is_free_at(attack, from_m, &taken))
        })
    }

    /// The last place from `first` on where an attack ends by there; none if it does not even
    /// from the first.
    fn last_that_ends_by(&self, attack: &Attack, first: f64, by_m: f64) -> Option<f64> {
        let (mut low, mut high) = (first, by_m);
        if low >= high || self.end_of(attack, low) > by_m {
            return None;
        }
        for _ in 0..HALVINGS {
            let middle = f64::midpoint(low, high);
            if self.end_of(attack, middle) <= by_m {
                low = middle;
            } else {
                high = middle;
            }
        }
        Some(low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::GradePercent;

    type TestResult = Result<(), Box<dyn core::error::Error>>;

    fn attack(start: AttackStart, duration_s: u32) -> Attack {
        Attack {
            start,
            strength_percent_own_ftp: 160.0,
            duration_s,
        }
    }

    fn flat(metres: f64) -> Result<Course, crate::course::CourseError> {
        Course::from_gradients(&[(Metres(metres), GradePercent(0.0))])
    }

    fn room<'a>(course: &'a Course, laps: &'a Laps) -> Room<'a> {
        Room {
            course,
            laps,
            rider: RidingParameters::default(),
            ftp_w: 250.0,
        }
    }

    #[test]
    fn an_attack_reaches_as_far_as_its_speed_takes_it() -> TestResult {
        let course = flat(10_000.0)?;
        let laps = Laps::new(&course, 1);
        let room = room(&course, &laps);
        let speed = room.rider.steady_speed(400.0, GradePercent(0.0), 0.0);
        let one = attack(AttackStart::DistanceM(1000.0), 60);
        assert!((room.end_of(&one, 1000.0) - 1000.0 - 60.0 * speed).abs() < 0.1);
        // Not past the finish.
        assert_eq!(room.end_of(&one, 9900.0), 10_000.0);
        Ok(())
    }

    #[test]
    fn a_new_one_goes_to_the_nearest_room() -> TestResult {
        let course = flat(10_000.0)?;
        let laps = Laps::new(&course, 1);
        let room = room(&course, &laps);
        let others = [attack(AttackStart::DistanceM(3000.0), 60)];
        let end = room.end_of(&others[0], 3000.0);
        let length = end - 3000.0;
        let new = attack(AttackStart::DistanceM(0.0), 60);
        let goes = |at: f64| -> Result<f64, Box<dyn core::error::Error>> {
            let start = room.nearest(at, &new, &others, 5).ok_or("no room")?;
            let placed = Attack { start, ..new };
            assert!(room.is_free(&placed, &others), "{at}: {start:?}");
            Ok(laps.place(start)?)
        };
        // Where there is room it stays.
        assert_eq!(goes(1000.0)?, 1000.0);
        assert_eq!(goes(5000.0)?, 5000.0);
        // At the same place, and in the middle of the other: the nearer side.
        let after = goes(3000.0 + 0.8 * length)?;
        assert!((end..end + 10.0).contains(&after), "{after} {end}");
        let before = goes(3000.0 - 0.8 * length)?;
        assert!((3000.0 - length - 10.0..=3000.0 - length).contains(&before));
        assert!(!room.is_free(&others[0], &others));
        Ok(())
    }

    #[test]
    fn wherever_one_points_nothing_overlaps_and_nothing_nearer_is_free() -> TestResult {
        let course = Course::from_gradients(&[
            (Metres(1500.0), GradePercent(0.0)),
            (Metres(900.0), GradePercent(7.0)),
            (Metres(1587.3), GradePercent(-4.0)),
        ])?
        .repeating();
        let laps = Laps::new(&course, 2);
        let room = room(&course, &laps);
        let others = [
            attack(AttackStart::Climb(1), 90),
            attack(AttackStart::Climb(2), 60),
            attack(AttackStart::BeforeFinishM(900.0), 45),
        ];
        let taken = room.taken(&others);
        let new = attack(AttackStart::DistanceM(0.0), 60);
        let (first, last) = laps.open_road(12).ok_or("no road")?;
        for step in 0..80 {
            let at = first + (last - first) * f64::from(step) / 79.0;
            let start = room.nearest(at, &new, &others, 12).ok_or("no room")?;
            let place = laps.place(start)?;
            assert!(room.is_free_at(&new, place, &taken), "{at}: {start:?}");
            // On the way there nothing is free, but for the steps places are told in and for a
            // climb that is close.
            let gap = (place - at).abs();
            if gap > 100.0 {
                for share in [0.2, 0.4, 0.6, 0.8] {
                    let nearer = at + (place - at) * share;
                    let is_near = (nearer - place).abs() < 90.0;
                    assert!(is_near || !room.is_free_at(&new, nearer, &taken), "{at}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn a_short_race_has_no_room_for_many() -> TestResult {
        let course = flat(1200.0)?;
        let laps = Laps::new(&course, 1);
        let room = room(&course, &laps);
        let new = attack(AttackStart::DistanceM(0.0), 60);
        let mut others: Vec<Attack> = Vec::new();
        while let Some(start) = room.nearest(600.0, &new, &others, 5) {
            others.push(Attack { start, ..new });
            assert!(others.len() < 5, "{others:?}");
        }
        assert!(!others.is_empty());
        Ok(())
    }
}
