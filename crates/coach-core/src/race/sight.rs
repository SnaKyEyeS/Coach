//! What a rider sees of the others, and what he finds there: a wheel to sit on, a free line
//! to ride along.
//!
//! It is all geometry. Nothing tells which of the others is a person.

use super::drive::Wheel;
use super::groups::Groups;
use super::moves::speed_aside;
use super::road::{EDGE, FILE};
use super::shelter::{BICYCLE_LENGTH, Place};

/// Two riders who are level are at least so far apart, in metres: the width of a handlebar
/// and a little air. Who is less far aside is in the way of one who comes from behind. It is
/// the same number that [`moves`](super::moves) holds him up by: whoever is stopped by another
/// must see him, or he pushes against him for ever.
pub(super) const APART: f64 = 0.5;
/// Who is less far aside than this rides in the same line, in metres.
const SAME_LINE: f64 = 0.35;
/// The place behind a wheel is taken by whoever is there with a gap of less than this, in
/// metres.
const TAKEN: f64 = 2.5;
/// A rider with a wheel ahead of him within this gap has company in his line, in metres.
const IN_LINE: f64 = 5.0;
/// Nobody further ahead than this is in the way, in metres.
const LOOKING_AHEAD: f64 = 30.0;
/// How far ahead a free line is looked for, in seconds.
const FORESIGHT: f64 = 6.0;
/// Between two lines, in metres, where a free one is looked for.
const LINES: f64 = 0.5;

/// What everybody sees of a rider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Seen {
    pub(super) place: Place,
    pub(super) speed: f64,
    /// What he gained in the last step, in m/s every second.
    pub(super) gaining: f64,
    /// He goes back through the bunch: nobody follows him.
    pub(super) falls_back: bool,
    /// He passes the others to take his turn at the front: nobody follows him there.
    pub(super) comes_through: bool,
    /// Out of the saddle, trying to get away: whoever follows has to decide to.
    pub(super) attacks: bool,
    /// He does not ride.
    pub(super) stands: bool,
    /// Past the finish. For those who still race he is not there.
    pub(super) is_home: bool,
}

/// Whose wheel may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wheels {
    /// Everybody's. For the person: whether he goes along with an attack he says with his
    /// legs.
    All,
    /// Not that of one who attacks. For a bot, which makes up its mind about an attack by
    /// itself.
    NotOfAttackers,
}

/// The road as one rider sees it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sight<'a> {
    /// Which of the riders he is.
    pub(super) me: usize,
    pub(super) riders: &'a [Seen],
    pub(super) groups: &'a Groups,
    /// Whoever is slower than this, in m/s, and does not get faster holds him up.
    pub(super) slowest_mps: f64,
}

/// So much room is left to one who is ridden round, in metres.
const CLEAR: f64 = 0.4;
/// Who gains less than this, in m/s every second, does not get faster.
const GAINING: f64 = 0.05;

impl<'a> Sight<'a> {
    /// Whether this one is nobody to ride with, but somebody to ride round: he stands, or he is
    /// so slow that one is better off alone. Whoever only eases off for a moment is not.
    pub(super) fn holds_up(&self, other: &Seen) -> bool {
        other.stands || other.speed < self.slowest_mps && other.gaining < GAINING
    }

    /// Whether the next one ahead on this line is such a one.
    pub(super) fn is_held_up(&self, line_m: f64) -> bool {
        self.in_the_way(line_m)
            .is_some_and(|(_, other)| self.holds_up(other))
    }

    pub(super) fn mine(&self) -> &'a Seen {
        &self.riders[self.me]
    }

    /// Those who matter to him: who is home, matters only to others who are.
    pub(super) fn others(&self) -> impl Iterator<Item = (usize, &'a Seen)> + use<'a> {
        let me = self.me;
        let sees_all = self.mine().is_home;
        let riders = self.riders.iter().enumerate();
        riders.filter(move |(index, seen)| *index != me && (sees_all || !seen.is_home))
    }

    /// Whether the way to this line, at this speed along the road, leads across the front
    /// wheel or the rear wheel of one who holds him up, and whom he has already gone aside
    /// from: he is to be past him first.
    pub(super) fn cuts_across(&self, line_m: f64, speed: f64) -> bool {
        let here = self.mine().place.aside_m;
        self.others().any(|(_, other)| {
            let (from, to) = (here - other.place.aside_m, line_m - other.place.aside_m);
            let ahead = self.ahead(other);
            let closing = (speed - other.speed).max(0.0);
            let takes_s = (to - from).abs() / speed_aside(self.mine().speed);
            from.abs() >= APART
                && to * from.signum() < APART
                && ahead > -(BICYCLE_LENGTH + CLEAR)
                && ahead < BICYCLE_LENGTH + CLEAR + closing * takes_s
                && self.holds_up(other)
        })
    }

    /// Those of them in his group whom he rides with.
    pub(super) fn group(&self) -> impl Iterator<Item = (usize, &'a Seen)> + use<'a> {
        let mine = self.groups.of(self.me);
        let (sight, groups) = (*self, self.groups);
        self.others().filter(move |(index, seen)| {
            mine.is_some() && groups.of(*index) == mine && !sight.holds_up(seen)
        })
    }

    /// How far ahead another is, in metres.
    pub(super) fn ahead(&self, other: &Seen) -> f64 {
        other.place.along_m - self.mine().place.along_m
    }

    pub(super) fn wheel(&self, other: &Seen) -> Wheel {
        Wheel {
            gap_m: self.ahead(other) - BICYCLE_LENGTH,
            speed: other.speed,
            gaining: other.gaining,
        }
    }

    /// The foremost of his group, if that is not himself. Who is just coming to the front is
    /// not there yet: nobody speeds up with him.
    pub(super) fn leader(&self) -> Option<(usize, &'a Seen)> {
        self.group()
            .filter(|(_, other)| {
                self.ahead(other) > 0.0 && !other.falls_back && !other.comes_through
            })
            .max_by(|(_, a), (_, b)| a.place.along_m.total_cmp(&b.place.along_m))
    }

    /// Whether nobody of the group is close ahead of this rider in his line, besides one who
    /// falls back.
    fn heads_a_line(&self, index: usize) -> bool {
        let rider = &self.riders[index];
        !self.riders.iter().enumerate().any(|(other, seen)| {
            let ahead = seen.place.along_m - rider.place.along_m;
            other != index
                && !self.holds_up(seen)
                && !seen.falls_back
                && seen.is_home == rider.is_home
                && ahead > 0.0
                && ahead < IN_LINE + BICYCLE_LENGTH
                && aside(seen, rider) < SAME_LINE
        })
    }

    /// How many of those ahead in his group ride at the head of a line.
    pub(super) fn heads_ahead(&self) -> usize {
        self.group()
            .filter(|(index, other)| {
                self.ahead(other) > 0.0 && !other.falls_back && self.heads_a_line(*index)
            })
            .count()
    }

    /// The next one behind him in his group, those who fall back not counted.
    pub(super) fn next_behind(&self) -> Option<&'a Seen> {
        self.group()
            .map(|(_, other)| other)
            .filter(|other| self.ahead(other) <= 0.0 && !other.falls_back)
            .max_by(|a, b| a.place.along_m.total_cmp(&b.place.along_m))
    }

    /// The speed of the fastest of his group, those who fall back not counted.
    pub(super) fn fastest(&self) -> Option<f64> {
        self.group()
            .filter(|(_, other)| !other.falls_back)
            .map(|(_, other)| other.speed)
            .max_by(f64::total_cmp)
    }

    /// How many of his group are ahead of him, those who fall back not counted.
    pub(super) fn before(&self) -> usize {
        self.group()
            .filter(|(_, other)| self.ahead(other) > 0.0 && !other.falls_back)
            .count()
    }

    /// Whether another one of his group is on the way to its front.
    pub(super) fn is_somebody_coming(&self) -> bool {
        self.group().any(|(_, other)| other.comes_through)
    }

    /// How many of his group come after him, those who fall back not counted.
    pub(super) fn behind(&self) -> usize {
        self.group()
            .filter(|(_, other)| self.ahead(other) <= 0.0 && !other.falls_back)
            .count()
    }

    /// The best wheel to sit on, among those within this gap that nobody else sits on. The
    /// one he has is preferred.
    pub(super) fn free_wheel(
        &self,
        whose: Wheels,
        within_m: f64,
        present: Option<usize>,
    ) -> Option<usize> {
        let cost = |index: usize, other: &Seen| {
            let stay = if present == Some(index) { 2.0 } else { 0.0 };
            // One who loses contact himself is no good wheel.
            2.5 * self.loses(index)
                + self.wheel(other).gap_m.abs()
                + 1.5 * aside(other, self.mine())
                - stay
        };
        self.others()
            .filter(|(index, other)| {
                !self.holds_up(other)
                    && !other.falls_back
                    && !other.comes_through
                    && (whose == Wheels::All || !other.attacks)
                    && self.ahead(other) > 0.5
                    && self.wheel(other).gap_m <= within_m
                    && !self.is_taken(*index)
            })
            .map(|(index, other)| (index, cost(index, other)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(index, _)| index)
    }

    /// Whether another rider sits on this wheel.
    fn is_taken(&self, wheel: usize) -> bool {
        let holder = &self.riders[wheel];
        self.others().any(|(index, other)| {
            let behind = holder.place.along_m - other.place.along_m;
            index != wheel
                && !other.falls_back
                && behind > 0.0
                && behind < TAKEN + BICYCLE_LENGTH
                && aside(other, holder) < SAME_LINE
        })
    }

    /// By how much more than 3 m a rider has lost those ahead of him, in metres; 0 if there
    /// is nobody within reach.
    fn loses(&self, index: usize) -> f64 {
        let rider = &self.riders[index];
        let next = self
            .riders
            .iter()
            .filter(|seen| !seen.falls_back && !seen.attacks && seen.is_home == rider.is_home)
            .map(|seen| seen.place.along_m - rider.place.along_m)
            .filter(|ahead| *ahead > 0.0)
            .fold(f64::MAX, f64::min);
        let gap = next - BICYCLE_LENGTH;
        if gap < 15.0 {
            (gap - 3.0).max(0.0)
        } else {
            0.0
        }
    }

    /// The nearest rider ahead who is in the way on this line.
    pub(super) fn in_the_way(&self, line_m: f64) -> Option<(usize, &'a Seen)> {
        self.others()
            .filter(|(_, other)| {
                let ahead = self.ahead(other);
                ahead > 0.0 && ahead < LOOKING_AHEAD && (other.place.aside_m - line_m).abs() < APART
            })
            .min_by(|(_, a), (_, b)| a.place.along_m.total_cmp(&b.place.along_m))
    }

    /// The line to ride along at this speed: where it takes longest until somebody is in the
    /// way, and not far from here. `present` is the one he is on his way to.
    pub(super) fn open_line(&self, speed: f64, present: f64) -> f64 {
        let here = self.mine().place.aside_m;
        let count = (2.0 * EDGE / LINES) as i32;
        let score = |line: f64| {
            let room = self.in_the_way(line).map_or(FORESIGHT, |(_, other)| {
                let closing = speed - other.speed;
                let gap = self.wheel(other).gap_m.max(0.0);
                if closing > 0.1 {
                    (gap / closing).min(FORESIGHT)
                } else {
                    // Not faster than he is: a wheel, not a wall, but no way past him.
                    FORESIGHT / 2.0
                }
            });
            let beside = self.others().any(|(_, other)| {
                let (low, high) = (here.min(line) - APART, here.max(line) + APART);
                self.ahead(other).abs() < BICYCLE_LENGTH + 0.1
                    && (low..high).contains(&other.place.aside_m)
            });
            let stay = if (line - present).abs() < LINES / 2.0 {
                0.5
            } else {
                0.0
            };
            let across = if self.cuts_across(line, speed) {
                FORESIGHT
            } else {
                0.0
            };
            room + stay - 0.8 * (line - here).abs() - if beside { 2.5 } else { 0.0 } - across
        };
        (0..=count)
            .map(|index| f64::from(index) * LINES - EDGE)
            .map(|line| (line, score(line)))
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(here, |(line, _)| line)
    }

    /// The nearer one of the two lines of a bunch; the other one if `of` rides in it.
    pub(super) fn file(&self, of: Option<&Seen>) -> f64 {
        match of {
            Some(other) if other.place.aside_m > 0.0 => -FILE,
            Some(_) => FILE,
            None if self.mine().place.aside_m > 0.0 => FILE,
            None => -FILE,
        }
    }
}

/// How far two riders are apart across the road, in metres.
fn aside(one: &Seen, other: &Seen) -> f64 {
    (one.place.aside_m - other.place.aside_m).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(along_m: f64, aside_m: f64, speed: f64) -> Seen {
        Seen {
            place: Place { along_m, aside_m },
            speed,
            gaining: 0.0,
            falls_back: false,
            comes_through: false,
            attacks: false,
            stands: false,
            is_home: false,
        }
    }

    /// What the first of these riders sees.
    fn look<T>(riders: &[Seen], see: impl Fn(Sight<'_>) -> T) -> T {
        let mut order: Vec<_> = (0..riders.len()).collect();
        order.sort_by(|a, b| {
            riders[*b]
                .place
                .along_m
                .total_cmp(&riders[*a].place.along_m)
        });
        let groups = Groups::new(&order, riders);
        see(Sight {
            me: 0,
            riders,
            groups: &groups,
            slowest_mps: 0.0,
        })
    }

    #[test]
    fn a_wheel_is_free_if_nobody_sits_on_it() {
        // Two in a line on the right, one alone on the left a little further ahead.
        let mut riders = [
            at(100.0, 0.5, 10.0),
            at(104.0, 0.5, 10.0),
            at(106.4, 0.5, 10.0),
            at(105.0, -0.5, 10.0),
        ];
        let wheel = |riders: &[Seen]| {
            look(riders, |sight| {
                sight.free_wheel(Wheels::NotOfAttackers, 12.0, None)
            })
        };
        assert_eq!(wheel(&riders), Some(1));
        // Who falls back, comes through or attacks is not to be followed.
        for flag in 0..3 {
            let mut riders = riders;
            riders[1].falls_back = flag == 0;
            riders[1].comes_through = flag == 1;
            riders[1].attacks = flag == 2;
            let next = if flag == 0 { 2 } else { 3 };
            assert_eq!(wheel(&riders), Some(next), "{flag}");
        }
        // The person may go along with an attack.
        riders[1].attacks = true;
        let all = look(&riders, |sight| sight.free_wheel(Wheels::All, 12.0, None));
        assert_eq!(all, Some(1));
        riders[1].attacks = false;
        // Not one that is too far.
        assert_eq!(
            look(&riders, |sight| sight.free_wheel(Wheels::All, 1.0, None)),
            None
        );
        // One who loses the others is a worse wheel than those he loses.
        riders[1].place.along_m = 103.0;
        riders[2].place.along_m = 112.0;
        riders[3].place.along_m = 112.0;
        assert_eq!(wheel(&riders), Some(2));
    }

    /// As [`look`], for one who is held up by whoever is slower than 8 m/s.
    fn look_in_a_hurry<T>(riders: &[Seen], see: impl Fn(Sight<'_>) -> T) -> T {
        look(riders, |sight| {
            see(Sight {
                slowest_mps: 8.0,
                ..sight
            })
        })
    }

    #[test]
    fn one_who_is_much_too_slow_is_no_company() {
        let is_wheel = |speed: f64, gaining: f64| {
            let mut riders = [at(100.0, 0.5, 9.0), at(102.5, 0.5, speed)];
            riders[1].gaining = gaining;
            look_in_a_hurry(&riders, |sight| {
                let wheel = sight.free_wheel(Wheels::NotOfAttackers, 12.0, Some(1));
                // One thing in all respects.
                assert_eq!(wheel.is_some(), sight.leader().is_some());
                assert_eq!(wheel.is_none(), sight.is_held_up(0.5));
                wheel.is_some()
            })
        };
        // He eases off, he is too slow, and he is on his way to more.
        assert!(is_wheel(8.5, -0.3));
        assert!(!is_wheel(7.5, -0.3) && !is_wheel(0.0, 0.0));
        assert!(is_wheel(7.5, 0.3));
    }

    #[test]
    fn nobody_steers_across_one_whom_he_goes_round() {
        // Aside of him by now, and not yet past him.
        for ahead in [1.9, 0.0, -1.9] {
            let riders = [at(100.0, 1.1, 4.0), at(100.0 + ahead, 0.5, 4.0)];
            look_in_a_hurry(&riders, |sight| {
                assert!(sight.cuts_across(-0.5, 10.0) && sight.cuts_across(0.5, 10.0));
                assert!(!sight.cuts_across(1.5, 10.0));
                assert!(sight.open_line(10.0, -0.5) >= 1.0);
            });
        }
        // Past him, far behind him, and with one who is no hindrance.
        for (ahead, speed) in [(-2.5, 4.0), (28.0, 4.0), (0.0, 9.0)] {
            let riders = [at(100.0, 1.1, 9.0), at(100.0 + ahead, 0.5, speed)];
            let cuts = look_in_a_hurry(&riders, |sight| sight.cuts_across(-0.5, 10.0));
            assert!(!cuts, "{ahead} m, {speed} m/s");
        }
    }

    #[test]
    fn who_is_first_and_who_heads_a_line() {
        let riders = [
            at(100.0, 0.5, 10.0),
            at(102.4, 0.5, 10.0),
            at(104.8, 0.5, 10.0),
            at(104.5, -0.5, 10.0),
            at(97.6, 0.5, 10.0),
            at(150.0, 0.5, 10.0),
        ];
        look(&riders, |sight| {
            assert_eq!(sight.leader().map(|(index, _)| index), Some(2));
            assert_eq!((sight.heads_ahead(), sight.before()), (2, 3));
            assert_eq!(sight.behind(), 1);
            assert_eq!(sight.next_behind(), Some(&riders[4]));
        });
    }

    #[test]
    fn the_open_line_is_where_nobody_is_in_the_way() {
        // Slower ones ahead on all lines but the one on the far right.
        let mut riders = vec![at(100.0, 0.0, 14.0)];
        riders.extend((-5..=3).map(|line| at(110.0, f64::from(line) * LINES, 10.0)));
        let line = look(&riders, |sight| sight.open_line(14.0, 0.0));
        assert!((2.0..=EDGE).contains(&line), "{line}");
        // With a free road he stays where he is.
        assert_eq!(look(&riders[..1], |sight| sight.open_line(14.0, 0.0)), 0.0);
        // Who is home is not there.
        for rider in &mut riders[1..] {
            rider.is_home = true;
        }
        assert_eq!(look(&riders, |sight| sight.open_line(14.0, 0.0)), 0.0);
    }
}
