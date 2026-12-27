//! The neutral roll-out before a race: the field behind a lead car, up to kilometre zero.
//!
//! On the road a race begins with some easy metres. A car leads, everybody rides behind it,
//! nobody attacks and nobody is left behind; at kilometre zero the flag drops, and the race
//! begins with everybody on the move. Here it is a phase of the [`Race`](super::race::Race):
//! as long as it lasts all do the same, whatever kind of rider they are, and nothing of what
//! they do in a race is asked for.
//!
//! **The car** is a line across the road that nobody crosses, and the speed at which it goes. It
//! keeps far enough ahead of it to give no shelter, and is not drawn. Its pace is that of a
//! bicycle: the person's own, with an easy power for him ([`EASY`]) and the shelter that one has
//! in a bunch. So it speeds up from the start no faster than he does with that, and slows down
//! uphill as he does.
//!
//! **It waits.** It sets off when the person does. Where a gap opens in the field it goes no
//! faster than whoever is behind the gap, and slower as long as the gap is too large; where the
//! person stops, it does. Then all stand behind it as they are, and nobody rides round him. Nobody
//! is dropped, for nobody rides away.
//!
//! **What this is for the person's trainer**: nothing. His simulated bicycle is held behind the
//! line as it is held on a wheel in the race. The load is made of the gradient where he is and of
//! the shelter there, and of no speed.
//!
//! **Where it lies.** Kilometre zero is where the first row stands in a race without a roll-out.
//! On a loop the field starts so many metres before that, on the last ones of the lap before:
//! places before the line are below 0, and the race is the same as without. A road that is not a
//! loop has nothing before its start: there the roll-out is its first metres, and the race what
//! remains.

use serde::{Deserialize, Serialize};

use super::drive::Wheel;
use super::race::{STEP, STEP_S};
use super::resolve::ResolvedRollOut;
use super::road::{line_up_m, longest_line_up};
use super::shelter::BICYCLE_LENGTH;
use super::sight::Seen;
use crate::course::{AfterTheEnd, Course};
use crate::physics::{RidingParameters, VirtualBike};
use crate::units::{GradePercent, Metres, MetresPerSecond, Watts};

/// The power that the pace is easy for, as a share of the person's FTP: one talks at it. Whoever
/// is at the front, in the wind, gives some 65 % at the same speed. Judgement.
pub(super) const EASY: f64 = 0.5;
/// The shelter that the pace is reckoned with: what one has in a bunch, on average.
const SHELTER: f64 = 0.30;
/// The pace is never slower, for somebody who rides on, and never faster, in m/s: 7 km/h, below
/// which nobody keeps his balance for long, and 35 km/h, downhill.
const SLOWEST: f64 = 7.0 / 3.6;
const FASTEST: f64 = 35.0 / 3.6;
/// So fast it comes to the slowest pace where the easy power is not enough, in m/s every second.
const PULLING_AWAY: f64 = 0.3;

/// The first of the field keep so far behind the line, in metres.
const BEHIND_IT: f64 = 1.0;
/// A gap in the field is large at so many metres: then the car is as fast as whoever is behind
/// it ...
const LARGE: f64 = 2.0;
/// ... and for each metre more so much slower, in m/s; or faster, if it is less.
const PER_METRE: f64 = 0.5;
/// It slows down for that by so much at most, in m/s every second.
const BRAKING: f64 = 1.5;
/// Who is slower than this, in m/s, and gives less than so many watts, does not ride.
const STANDING: f64 = 0.5;
const PEDALS_WITH: i16 = 10;

/// On a road that has nothing before its start the roll-out has at most this share of it, beyond
/// the rows of the largest field.
const MOST_OF_THE_ROAD: f64 = 0.25;
/// ... and none at all if that is less than this, in metres.
const SHORTEST_M: f64 = 50.0;
/// The longest, in metres: judgement.
pub(super) const LONGEST_M: f64 = 5000.0;

/// How long a roll-out is on this road, which ends at `finish_m`, and where the last row is when it
/// is over, both in metres from the beginning of the course.
pub(super) fn on_the_road(course: &Course, finish_m: f64, wanted_m: f64) -> (f64, f64) {
    let length_m = if has_road_before(course) {
        wanted_m
    } else {
        let most_m = MOST_OF_THE_ROAD * (finish_m - longest_line_up());
        if most_m < SHORTEST_M {
            0.0
        } else {
            wanted_m.min(most_m)
        }
    };
    (length_m, start_m(course, length_m))
}

/// Whether there is road before the start of this course: only a loop has it.
fn has_road_before(course: &Course) -> bool {
    course.after_the_end() == AfterTheEnd::Loop
}

/// How far the line is in front of the last row of so many riders who stand behind it, in metres.
fn before_the_last(riders: usize) -> f64 {
    line_up_m(riders) + BEHIND_IT
}

fn start_m(course: &Course, length_m: f64) -> f64 {
    if has_road_before(course) {
        0.0
    } else {
        length_m
    }
}

/// The roll-out of a race, while it lasts and after it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RollOut {
    length_m: f64,
    /// The power that the pace is made of.
    power_w: i16,
    /// Where the last row is when the race begins.
    start_m: f64,
    /// A bicycle that is ridden at the pace: its place is that of the line.
    car: VirtualBike,
    /// What it gained in the last step, in m/s every second.
    gaining: f64,
    has_set_off: bool,
    /// The person does not ride: it stops for him, and so does everybody.
    waits: bool,
    /// The step at the end of which the flag dropped.
    flag: Option<u64>,
}

/// The line behind the car as it is at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Line {
    along_m: f64,
    speed: f64,
    gaining: f64,
    waits: bool,
}

impl Line {
    /// It as a wheel for somebody at this place, so that he keeps behind it as behind another.
    pub(super) fn wheel(&self, along_m: f64) -> Wheel {
        Wheel {
            gap_m: self.along_m - along_m,
            speed: self.speed,
            gaining: self.gaining,
        }
    }

    /// Whether the car waits for the person, who does not ride.
    pub(super) fn waits(&self) -> bool {
        self.waits
    }

    /// What to gain to ride right behind it.
    pub(super) fn follow(&self, along_m: f64, speed: f64) -> f64 {
        self.wheel(along_m).follow(speed, BEHIND_IT, 2.0)
    }
}

impl RollOut {
    /// Before the start, with so many riders in their rows behind the line.
    pub(super) fn new(
        plan: &ResolvedRollOut,
        course: &Course,
        human: RidingParameters,
        riders: usize,
    ) -> Self {
        let start_m = start_m(course, plan.length_m);
        let line = Metres(start_m - plan.length_m + before_the_last(riders));
        Self {
            length_m: plan.length_m,
            power_w: Watts::rounded(plan.power_w).0,
            start_m,
            car: VirtualBike::moving(human, MetresPerSecond(0.0), line, Metres(0.0)),
            gaining: 0.0,
            has_set_off: false,
            waits: true,
            flag: None,
        }
    }

    /// Whether this may be how it went in a race of so many riders on this course until `steps`:
    /// as it is read from a file.
    pub(super) fn is_sound(
        &self,
        course: &Course,
        finish_m: f64,
        riders: usize,
        steps: u64,
    ) -> bool {
        let at_m = self.car.distance().0;
        let zero_m = self.zero_m(riders);
        (0.0..=LONGEST_M).contains(&self.length_m)
            && self.power_w >= 0
            && self.start_m == start_m(course, self.length_m)
            && zero_m < finish_m
            && (self.begin_m() + before_the_last(riders)..=zero_m + 1.0).contains(&at_m)
            && self.gaining.abs() <= 1000.0
            && match self.flag {
                Some(flag) => flag <= steps && at_m >= zero_m,
                None => at_m < zero_m,
            }
    }

    /// Whether the race has not begun.
    pub(super) fn is_on(&self) -> bool {
        self.flag.is_none()
    }

    /// The step from which the time of the race counts; none before.
    pub(super) fn flag(&self) -> Option<u64> {
        self.flag
    }

    /// Where the last row stood at the very start.
    pub(super) fn begin_m(&self) -> f64 {
        self.start_m - self.length_m
    }

    /// Where the last row is when the race begins.
    pub(super) fn start_m(&self) -> f64 {
        self.start_m
    }

    /// Where the line is when the race begins: the first of the field, who ride right behind it,
    /// are at kilometre zero then.
    fn zero_m(&self, riders: usize) -> f64 {
        self.start_m + before_the_last(riders)
    }

    /// How far it still goes, in metres.
    pub(super) fn left_m(&self, riders: usize) -> f64 {
        (self.zero_m(riders) - self.car.distance().0).max(0.0)
    }

    pub(super) fn line(&self) -> Line {
        Line {
            along_m: self.car.distance().0,
            speed: self.car.state().speed_mps,
            gaining: self.gaining,
            waits: self.waits,
        }
    }

    /// How fast the car is, in m/s.
    pub(super) fn speed(&self) -> f64 {
        self.car.state().speed_mps
    }

    /// Where nobody goes beyond.
    pub(super) fn line_m(&self) -> f64 {
        self.car.distance().0
    }

    /// The easy power, in watts.
    pub(super) fn power(&self) -> Watts {
        Watts(self.power_w)
    }

    /// The car goes on by a step; `order` is all riders from the front to the back, as they are
    /// before it, and then the speed and the power of the person. `steps` is the number of this step. The flag
    /// drops when it is at kilometre zero.
    pub(super) fn go(
        &mut self,
        gradient: GradePercent,
        order: &[usize],
        riders: &[Seen],
        (human_speed, human_w): (f64, i16),
        steps: u64,
    ) {
        // By his legs, too: held behind a wheel that stands he gives his power and does not move.
        self.waits = human_speed < STANDING && human_w < PEDALS_WITH;
        self.has_set_off |= !self.waits;
        if !self.has_set_off {
            return;
        }
        let before = self.car.state();
        self.car
            .advance_sheltered(self.power(), gradient, SHELTER, 0.0, STEP);
        let mut after = self.car.state();
        let least = SLOWEST.min(before.speed_mps + PULLING_AWAY * STEP_S);
        let pace = after.speed_mps.max(least).min(FASTEST);
        // It stops for him wherever he does.
        let most = if self.waits {
            0.0
        } else {
            self.together(order, riders)
        };
        let slowed = (before.speed_mps - BRAKING * STEP_S).max(0.0);
        after.speed_mps = pace.min(most.max(slowed));
        let zero_m = self.zero_m(riders.len());
        let along_m = before.distance_m + f64::midpoint(before.speed_mps, after.speed_mps) * STEP_S;
        // Beyond kilometre zero in the last step: whoever is right behind the line loses no speed.
        after.distance_m = along_m;
        self.gaining = (after.speed_mps - before.speed_mps) / STEP_S;
        // It was one before, and no number in it is out of range now.
        if let Ok(car) = VirtualBike::from_state(after) {
            self.car = car;
        }
        if along_m >= zero_m {
            self.flag = Some(steps);
        }
    }

    /// The speed at which the field stays together, in m/s: from the line to the first of it, and
    /// from each to the next.
    fn together(&self, order: &[usize], riders: &[Seen]) -> f64 {
        let mut most = f64::INFINITY;
        let mut ahead_m = self.car.distance().0 - BEHIND_IT;
        for index in order {
            let Seen { place, speed, .. } = riders[*index];
            let gap_m = ahead_m - place.along_m;
            most = most.min(speed + PER_METRE * (LARGE - gap_m));
            ahead_m = place.along_m - BICYCLE_LENGTH;
        }
        most.max(0.0)
    }
}
