//! What a rider sees of the others, and what he finds there: a wheel to sit on, a free line
//! to ride along.
//!
//! It is all geometry. Nothing tells which of the others is a person.

use super::drive::Wheel;
use super::groups::Groups;
use super::lane::{FILE, Lane};
use super::moves::speed_aside;
use super::shelter::{BICYCLE_LENGTH, Place};

/// Two riders who are level are at least so far apart, in metres: the width of a handlebar
/// and a little air. Who is less far aside is in the way of one who comes from behind. It is
/// the same number that [`moves`](super::moves) holds him up by: whoever is stopped by another
/// must see him, or he pushes against him for ever.
pub(super) const APART: f64 = 0.5;
/// Who is less far aside than this rides in the same line, in metres.
const SAME_LINE: f64 = 0.35;
/// ... but who comes from another line is in it only when he is nearer than this, in metres.
const INTO_LINE: f64 = 0.25;
/// The place behind a wheel is taken by whoever is there with a gap of less than this, in
/// metres.
const TAKEN: f64 = 2.5;
/// Behind the one whom he follows by now he sits up to so much further back, in metres, and another
/// has to be nearer by so much: so nobody goes back and forth between two.
const STAYS: f64 = 1.0;
/// A rider with a wheel ahead of him within this gap has company in his line, in metres.
const IN_LINE: f64 = 5.0;
/// Nobody further ahead than this is in the way, in metres.
const LOOKING_AHEAD: f64 = 30.0;
/// How far ahead a free line is looked for, in seconds.
const FORESIGHT: f64 = 6.0;
/// Two lines that are nearer than this are the same, in metres.
const SAME: f64 = 0.25;

/// Beside somebody is who has less than this between his wheels and the other's, ahead or
/// behind, in metres ...
const BESIDE: f64 = 0.1;
/// ... but a line that he is not on yet is free only with so much, in metres: he does not go
/// back to one, and leave it again, for every few centimetres that somebody gains or loses.
const BESIDE_ANOTHER_LINE: f64 = 0.3;
/// Two who are [`APART`] may be nearer by so much, in metres: a sum of such numbers is not exact.
const ROUNDING: f64 = 1e-9;
/// Every metre that he has to go aside for a free line counts so much beside those that it is
/// away from where he belongs: of two that are as good he keeps to the one he is on ...
const WAY: f64 = 0.5;
/// ... and going across somebody is as bad as so many metres.
const ACROSS: f64 = 0.5;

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
    pub(super) lane: Lane,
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

    /// Whether this one may be followed: he rides on, and is on his way neither back nor to the
    /// front.
    fn leads_on(&self, other: &Seen) -> bool {
        !self.holds_up(other) && !other.falls_back && !other.comes_through
    }

    /// The one whom he sits behind, whomever he would choose: the nearest in his line with a gap
    /// ([`is_behind`]), as near as [`TAKEN`] says that a wheel is somebody's, and within this gap.
    /// `present` is the one he follows by now.
    ///
    /// For the person only. A bot is where it is because it chose to be.
    pub(super) fn sits_behind(&self, within_m: f64, present: Option<usize>) -> Option<usize> {
        let mine = self.mine().place;
        self.others()
            .filter(|(_, other)| self.leads_on(other) && !self.is_between(other))
            .filter_map(|(index, other)| {
                let is_present = present == Some(index);
                let stays = if is_present { STAYS } else { 0.0 };
                let gap_m = self.wheel(other).gap_m - stays;
                let sits = is_behind(mine, other.place, is_present) && gap_m <= within_m.min(TAKEN);
                sits.then_some((index, gap_m))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(index, _)| index)
    }

    /// Whether there is a whole bicycle in his line between him and this one.
    fn is_between(&self, wheel: &Seen) -> bool {
        self.others().any(|(_, other)| {
            is_behind(self.mine().place, other.place, true)
                && other.place.along_m + BICYCLE_LENGTH <= wheel.place.along_m
        })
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
                self.leads_on(other)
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
                self.ahead(other).abs() < BICYCLE_LENGTH + BESIDE
                    && (low..high).contains(&other.place.aside_m)
            });
            let stay = if is_same(line, present) { 0.5 } else { 0.0 };
            let across = if self.cuts_across(line, speed) {
                FORESIGHT
            } else {
                0.0
            };
            room + stay - 0.8 * (line - here).abs() - if beside { 2.5 } else { 0.0 } - across
        };
        self.lane
            .lines()
            .map(|line| (line, score(line)))
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(here, |(line, _)| line)
    }

    /// The nearest line to `wanted` on which nobody is beside this rider, nor will be when he has
    /// come to it, as fast as all are now; none if the road is full. `present` is the one he is
    /// on or on his way to, and `wheel` the one he follows: he comes near it on purpose, and does
    /// not run into it.
    ///
    /// For the person only. Bots are kept apart by [`moves`](super::moves), and wait.
    pub(super) fn clear_line(
        &self,
        wanted: f64,
        present: f64,
        wheel: Option<usize>,
    ) -> Option<f64> {
        if self.is_clear(wanted, present, wheel) {
            return Some(wanted);
        }
        let here = self.mine().place.aside_m;
        let cost = |line: f64| {
            let (low, high) = (here.min(line), here.max(line));
            let is_across = self.others().any(|(_, other)| {
                self.ahead(other).abs() < BICYCLE_LENGTH + BESIDE
                    && (low..high).contains(&other.place.aside_m)
            });
            let across = if is_across { ACROSS } else { 0.0 };
            (line - wanted).abs() + WAY * (line - here).abs() + across
        };
        // The nearest free one is just beside somebody.
        self.others()
            .flat_map(|(_, other)| [other.place.aside_m - APART, other.place.aside_m + APART])
            .filter(|line| self.lane.has(*line) && self.is_clear(*line, present, wheel))
            .map(|line| (line, cost(line)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(line, _)| line)
    }

    /// Whether nobody is beside this rider on this line, from now until he has come to it.
    fn is_clear(&self, line_m: f64, present: f64, wheel: Option<usize>) -> bool {
        let mine = self.mine();
        let room = if is_same(line_m, present) {
            BICYCLE_LENGTH + BESIDE
        } else {
            BICYCLE_LENGTH + BESIDE_ANOTHER_LINE
        };
        let takes_s = (line_m - mine.place.aside_m).abs() / speed_aside(mine.speed);
        !self.others().any(|(index, other)| {
            let ahead = self.ahead(other);
            let gains = if wheel == Some(index) {
                0.0
            } else {
                (other.speed - mine.speed) * takes_s
            };
            (other.place.aside_m - line_m).abs() < APART - ROUNDING
                && ahead.min(ahead + gains) < room
                && ahead.max(ahead + gains) > -room
        })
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

/// Whether the person rides behind this wheel: in its line, with a gap. It is the one condition
/// for all that is done about a wheel and told of it: that he is pushed and braked, that he
/// "holds" it, and that he is shown it with what it takes. The gap is what makes him be behind
/// somebody and not [`BESIDE`] him.
///
/// Who was behind it at the last look stays so a little longer than another one comes to be: a
/// few centimetres more or less, there and back, change nothing.
pub(super) fn is_behind(me: Place, wheel: Place, was_behind: bool) -> bool {
    let (line, gap) = if was_behind {
        (SAME_LINE, BESIDE)
    } else {
        (INTO_LINE, BESIDE_ANOTHER_LINE)
    };
    (wheel.aside_m - me.aside_m).abs() <= line && wheel.along_m - me.along_m - BICYCLE_LENGTH >= gap
}

/// Whether these are one line, by their distances from the middle.
fn is_same(one: f64, other: f64) -> bool {
    (one - other).abs() < SAME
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
            lane: Lane::of(6.0),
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

    #[test]
    fn he_sits_behind_the_nearest_in_his_line_who_rides_on() {
        let me = at(100.0, 0.5, 10.0);
        let sits = |others: &[Seen], within_m: f64, present: Option<usize>| {
            let riders: Vec<_> = core::iter::once(me).chain(others.iter().copied()).collect();
            look(&riders, |sight| sight.sits_behind(within_m, present))
        };
        let near = at(102.5, 0.5, 10.0);
        let further = at(105.0, 0.5, 10.0);
        assert_eq!(sits(&[further, near], 15.0, None), Some(2));
        // In his line and with a gap, near enough that nobody else would sit there.
        for (ahead, aside_m) in [(2.5, 0.8), (1.8, 0.5), (4.3, 0.5), (-2.5, 0.5)] {
            let other = at(100.0 + ahead, aside_m, 10.0);
            assert_eq!(sits(&[other], 15.0, None), None, "{ahead} {aside_m}");
        }
        assert_eq!(sits(&[near], 0.5, None), None);
        // Nor with somebody in between, who is not quite in that line.
        assert_eq!(sits(&[further, at(102.5, 0.82, 10.0)], 15.0, Some(1)), None);
        // Whom he follows already he stays behind a little further back, and a little aside.
        for (ahead, aside_m) in [(2.5, 0.8), (1.85, 0.5), (4.3, 0.5)] {
            let other = at(100.0 + ahead, aside_m, 10.0);
            assert_eq!(sits(&[other], 15.0, Some(1)), Some(1), "{ahead} {aside_m}");
        }
        assert_eq!(sits(&[at(105.5, 0.5, 10.0)], 15.0, Some(1)), None);
        // Not behind one who leaves that place, or does not ride.
        for flag in 0..3 {
            let mut near = near;
            near.falls_back = flag == 0;
            near.comes_through = flag == 1;
            near.stands = flag == 2;
            assert_eq!(sits(&[near], 15.0, Some(1)), None, "{flag}");
        }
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
        riders.extend((-5..=3).map(|line| at(110.0, f64::from(line) * 0.5, 10.0)));
        let line = look(&riders, |sight| sight.open_line(14.0, 0.0));
        assert!((2.0..=2.5).contains(&line), "{line}");
        // With a free road he stays where he is.
        assert_eq!(look(&riders[..1], |sight| sight.open_line(14.0, 0.0)), 0.0);
        // Who is home is not there.
        for rider in &mut riders[1..] {
            rider.is_home = true;
        }
        assert_eq!(look(&riders, |sight| sight.open_line(14.0, 0.0)), 0.0);
    }

    /// Where the first of these riders is taken who belongs on this line and was on that one.
    fn cleared(riders: &[Seen], wanted: f64, present: f64, wheel: Option<usize>) -> Option<f64> {
        look(riders, |sight| sight.clear_line(wanted, present, wheel))
    }

    #[test]
    fn a_free_line_is_the_nearest_on_which_nobody_is_beside_him() {
        let me = at(100.0, 0.4, 10.0);
        let to = |others: &[(f64, f64)], wanted: f64| {
            let others = others
                .iter()
                .map(|(ahead, line)| at(100.0 + ahead, *line, 10.0));
            let riders: Vec<_> = core::iter::once(me).chain(others).collect();
            // To the millimetre.
            let line = cleared(&riders, wanted, 0.4, None);
            line.map(|line| (line * 1000.0).round() / 1000.0)
        };
        // Nobody there, or not level with him.
        assert_eq!(to(&[], 0.5), Some(0.5));
        assert_eq!(to(&[(2.5, 0.5), (-2.5, 0.5), (0.0, 1.0)], 0.5), Some(0.5));
        // Somebody there: beside him, on the nearer side ...
        assert_eq!(to(&[(1.0, 0.6)], 0.5), Some(0.1));
        // ... on the other one, if there is no room on that ...
        assert_eq!(to(&[(1.0, 0.6), (-1.0, -0.3)], 0.5), Some(1.1));
        // ... or between two, if they are far enough apart.
        assert_eq!(to(&[(1.0, 0.5), (-1.0, -0.5)], 0.5), Some(0.0));
        // Not off the road.
        assert_eq!(to(&[(0.0, 2.4)], 2.5), Some(1.9));
        // No room at all: nobody is to be told a line that is none.
        let full: Vec<_> = (-3..=3).map(|n| (0.2, 0.8 * f64::from(n))).collect();
        assert_eq!(to(&full, 0.5), None);
    }

    /// Not once he is beside somebody, but before he goes there.
    #[test]
    fn a_line_that_is_taken_when_he_gets_there_is_not_free() {
        // On his way to 1.6 m, which takes him 2 s, one comes there from behind.
        let to = |speed: f64, wheel: Option<usize>| {
            let riders = [at(100.0, 0.0, 10.0), at(96.0, 1.6, speed)];
            cleared(&riders, 1.6, 0.0, wheel)
        };
        assert_eq!(to(10.0, None), Some(1.6));
        assert_eq!(to(12.0, None), Some(1.1));
        // To the wheel that he follows he comes as near on purpose ...
        let behind = |ahead: f64| {
            let riders = [at(100.0, 0.0, 12.0), at(100.0 + ahead, 1.6, 10.0)];
            let clear = |wheel| cleared(&riders, 1.6, 0.0, wheel);
            (clear(Some(1)), clear(None))
        };
        assert_eq!(behind(4.0), (Some(1.6), Some(1.1)));
        // ... but he does not ride into it.
        assert_eq!(behind(1.0), (Some(1.1), Some(1.1)));
    }

    #[test]
    fn he_is_not_taken_across_somebody_for_a_few_centimetres() {
        let riders = [at(100.0, 0.6, 10.0), at(100.5, 0.0, 10.0)];
        assert_eq!(cleared(&riders, -0.3, 0.6, None), Some(0.5));
        // Far enough it is worth it.
        assert_eq!(cleared(&riders, -0.5, 0.6, None), Some(-0.5));
    }

    /// Follows the line in tenths of a second, as the first of these riders goes to it while the
    /// second one is where `other` says; tells how often it became another one.
    fn changes(wanted: f64, other: impl Fn(u32) -> (f64, f64)) -> usize {
        let (mut here, mut line, mut changes) = (wanted, wanted, 0);
        for step in 0..600 {
            let (ahead, aside_m) = other(step);
            let riders = [at(100.0, here, 10.0), at(100.0 + ahead, aside_m, 10.0)];
            let next = cleared(&riders, wanted, line, None).unwrap_or(wanted);
            changes += usize::from(!is_same(next, line));
            line = next;
            here += (line - here).clamp(-0.08, 0.08);
        }
        changes
    }

    #[test]
    fn he_does_not_go_back_and_forth_between_two_lines() {
        // Somebody straight beside him, now a little to the left and now to the right.
        let sways = |step: u32| (0.3, if step % 14 < 7 { 0.06 } else { -0.06 });
        assert_eq!(changes(0.0, sways), 1);
        // Somebody half a wheel in front of being beside him, who gains and loses.
        let hovers = |step: u32| {
            let ahead = BICYCLE_LENGTH + if step % 10 < 5 { 0.02 } else { 0.22 };
            (ahead, 0.1)
        };
        assert_eq!(changes(0.0, hovers), 1);
        // Once he is gone, so is the reason.
        let leaves = |step: u32| (if step < 100 { 0.5 } else { 6.0 }, 0.1);
        assert_eq!(changes(0.0, leaves), 2);
    }
}
