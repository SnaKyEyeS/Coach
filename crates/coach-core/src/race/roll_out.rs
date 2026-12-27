//! The neutral roll-out before a race: the field behind a lead car, up to kilometre zero.
//!
//! On the road a race begins with some easy metres. A car leads, everybody rides behind it,
//! nobody attacks and nobody is left behind; at kilometre zero the flag drops, and the race
//! begins with everybody on the move. Here it is a phase of the [`Race`](super::race::Race):
//! as long as it lasts all do the same, whatever kind of rider they are, and nothing of what
//! they do in a race is asked for.
//!
//! **The car** is a body on the road ([`lead_car`](super::lead_car)), and its rear is a line that
//! nobody crosses. The first of the field ride right behind it, and the person may go up there: past
//! the others, if he gives clearly more than they do ([`hold`](super::hold)). Its pace is that of a
//! bicycle: the person's own, with an easy power for him ([`EASY`]) and the shelter that one has
//! in a bunch. So it speeds up from the start no faster than he does with that, and slows down
//! uphill as he does.
//!
//! It shelters whoever is behind it, and that is not in its pace: right behind it that takes about half
//! of the easy power, further back three quarters. The pace is that of a field **without** the car,
//! because that is what the field is from the flag on: what it rode at behind the car, its first can
//! then keep up in the wind with the easy tempo that a race begins with. At a pace that is easy only
//! behind the car all would slow down at the flag, just as the air comes back.
//!
//! **At the flag** it drives off ahead, and its shelter goes as the gap grows.
//!
//! **It waits.** It sets off when the person does. Where a gap opens in the field it goes no
//! faster than whoever is behind the gap, and slower as long as the gap is too large; where the
//! person stops, it does. Then all stand behind it as they are, and nobody rides round him. Nobody
//! is dropped, for nobody rides away.
//!
//! **What this is for the person's trainer**: a gradient and a shelter, and nothing else. The car is
//! in the load as any wheel ahead is, by its shelter. That his simulated bicycle is held behind it,
//! how fast it goes and when the flag drops are not: the load is made of no speed.
//!
//! **How he is to the pace** ([`pace`](super::pace)) is told from what is done about him here.
//!
//! **Where it lies.** Kilometre zero is where the first row stands in a race without a roll-out.
//! On a loop the field starts so many metres before that, on the last ones of the lap before:
//! places before the line are below 0, and the race is the same as without. A road that is not a
//! loop has nothing before its start: there the roll-out is its first metres, and the race what
//! remains.

use serde::{Deserialize, Serialize};

use super::drive::Wheel;
use super::lead_car::{self, Leaving};
use super::pace::{CLOSE_M, Pace, Signs};
use super::race::{HUMAN, STEP, STEP_S};
use super::resolve::ResolvedRollOut;
use super::road::{ROWS, line_up_m, longest_line_up};
use super::shelter::{BICYCLE_LENGTH, Place};
use super::sight::Seen;
use crate::course::{AfterTheEnd, Course};
use crate::physics::{BikeState, RidingParameters, VirtualBike};
use crate::units::{GradePercent, Metres, MetresPerSecond, Watts};

/// The power that the pace is easy for in a bunch, as a share of the person's FTP: one talks at it.
/// Whoever is at its front, in the wind, gives some 65 % at the same speed. Judgement.
pub(super) const EASY: f64 = 0.5;
/// The shelter that the pace is reckoned with: what one has in a bunch, on average.
const SHELTER: f64 = 0.30;
/// The pace is never slower, for somebody who rides on, and never faster, in m/s: 7 km/h, below
/// which nobody keeps his balance for long, and 35 km/h, downhill.
const SLOWEST: f64 = 7.0 / 3.6;
const FASTEST: f64 = 35.0 / 3.6;
/// So fast it comes to the slowest pace where the easy power is not enough, in m/s every second.
const PULLING_AWAY: f64 = 0.3;

/// The first of the field keep so far behind the car, in metres: as far as a row stands and rides
/// behind another.
const BEHIND_IT: f64 = ROWS - BICYCLE_LENGTH;
/// A gap in the field is large at so many metres: then the car is as fast as whoever is behind
/// it ...
pub(super) const LARGE: f64 = 2.0;
/// ... and for each metre more so much slower, in m/s; or faster, if it is less.
const PER_METRE: f64 = 0.5;
/// It slows down for that by so much at most, in m/s every second.
const BRAKING: f64 = 1.5;
/// A field that is slower than this, in m/s, waits.
const WAITING: f64 = 1.0;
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
    /// How fast it would be by now if it did not wait for the person, in m/s.
    unhindered: f64,
    /// How he is to the pace.
    pace: Pace,
    /// The step at the end of which the flag dropped.
    flag: Option<u64>,
    /// The car after that, until it is gone.
    leaving: Option<Leaving>,
}

/// The person in a step, for the car to go by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Him {
    pub(super) speed: f64,
    pub(super) power_w: i16,
    /// The brakes that are put on for him, in newtons, and those of them that keep him off the car; and
    /// how much of what his legs give gets to the road.
    pub(super) braking_n: f64,
    pub(super) off_the_car_n: f64,
    pub(super) efficiency: f64,
}

impl Him {
    /// By his legs, too: held behind a wheel that stands he gives his power and does not move.
    fn rides(&self) -> bool {
        self.speed >= STANDING || self.power_w >= PEDALS_WITH
    }

    /// How much of his power these brakes take, in watts. Down a hill they take more than he gives, and
    /// that is not his.
    fn taken_w(&self, braking_n: f64) -> f64 {
        let taken = braking_n * self.speed.max(1.0) / self.efficiency;
        taken.min(self.power_w.max(0).into())
    }
}

/// The car on the road, before the flag and after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Car {
    /// Where its rear is.
    pub(super) rear: Place,
    pub(super) speed: f64,
    pub(super) is_leaving: bool,
}

/// What the field lets the car do.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Together {
    /// The speed at which nobody is left behind, in m/s, ...
    most: f64,
    /// ... the same for the person alone, and the gap ahead of him. Whoever is level with him is
    /// passed over: which of the two is first by a hand's breadth is not to change it.
    his: f64,
    his_gap_m: f64,
}

/// The line at the rear of the car as it is at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Line {
    along_m: f64,
    speed: f64,
    gaining: f64,
    waits: bool,
    /// The easy power that its pace is made of, in watts.
    easy_w: f64,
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

    /// Whether somebody at this place is one of the first, with nobody but the car ahead.
    pub(super) fn is_right_behind(&self, along_m: f64) -> bool {
        self.along_m - along_m < BEHIND_IT + LARGE
    }

    /// Whether the car goes more slowly than this, in m/s.
    pub(super) fn is_slower_than(&self, speed: f64) -> bool {
        self.speed < speed
    }

    /// The easy power that its pace is made of, in watts.
    pub(super) fn easy_w(&self) -> f64 {
        self.easy_w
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
            unhindered: 0.0,
            pace: Pace::on_the_grid(),
            flag: None,
            leaving: None,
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
            && (0.0..=FASTEST).contains(&self.unhindered)
            && self.pace.is_sound()
            && self
                .leaving
                .is_none_or(|car| self.flag.is_some() && car.is_sound(zero_m))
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
            easy_w: self.power_w.into(),
        }
    }

    /// The car, as long as it is there.
    pub(super) fn car(&self) -> Option<Car> {
        if self.is_on() {
            return Some(Car {
                rear: lead_car::rear(self.line_m()),
                speed: self.car.state().speed_mps,
                is_leaving: false,
            });
        }
        self.leaving.map(|car| Car {
            rear: lead_car::rear(car.rear_m()),
            speed: car.speed(),
            is_leaving: true,
        })
    }

    /// How the person is to the pace, while it lasts.
    pub(super) fn pace(&self) -> &Pace {
        &self.pace
    }

    /// Whether the car stands, or nearly, for the person, who does not ride.
    pub(super) fn stands_for_him(&self) -> bool {
        self.waits && self.car.state().speed_mps < WAITING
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
    /// before it, and then the person. `steps` is the number of this step. The flag drops when the line
    /// is at kilometre zero.
    pub(super) fn go(
        &mut self,
        gradient: GradePercent,
        order: &[usize],
        riders: &[Seen],
        him: Him,
        steps: u64,
    ) {
        self.waits = !him.rides();
        self.has_set_off |= !self.waits;
        if !self.has_set_off {
            return;
        }
        let before = self.car.state();
        let mut after = before;
        let pace = self.by_itself(gradient, before.speed_mps);
        let field = self.together(order, riders);
        // It stops for him wherever he does.
        let most = if self.waits { 0.0 } else { field.most };
        let slowed = (before.speed_mps - BRAKING * STEP_S).max(0.0);
        after.speed_mps = pace.min(most.max(slowed));
        let zero_m = self.zero_m(riders.len());
        let along_m = before.distance_m + f64::midpoint(before.speed_mps, after.speed_mps) * STEP_S;
        // Beyond kilometre zero in the last step: whoever is right behind the line loses no speed.
        after.distance_m = along_m;
        self.gaining = (after.speed_mps - before.speed_mps) / STEP_S;
        // How fast it would be without him is another number only while it goes by him, and until he
        // sits close behind somebody again: a long field takes up the pace in waves, and the car waits
        // for him now and now for those ahead of him.
        let goes_by_him = field.his < pace && field.his <= field.most;
        let is_for_him = self.waits || goes_by_him || field.his_gap_m > CLOSE_M;
        self.unhindered = if is_for_him {
            self.by_itself(gradient, self.unhindered.max(before.speed_mps))
        } else {
            after.speed_mps.min(FASTEST)
        };
        let slower = if self.waits {
            1.0
        } else {
            1.0 - after.speed_mps / self.unhindered.max(f64::MIN_POSITIVE)
        };
        // The same brakes slow him down on his way up to the car, and there he is not held yet.
        let is_there = (riders.get(HUMAN))
            .is_some_and(|seen| before.distance_m - seen.place.along_m < CLOSE_M);
        let off_the_car_n = if is_there { him.off_the_car_n } else { 0.0 };
        self.pace = self.pace.next(&Signs {
            gap_m: field.his_gap_m,
            slower,
            power_w: him.power_w.max(0).into(),
            taken_w: him.taken_w(him.braking_n),
            by_the_car_w: him.taken_w(off_the_car_n),
        });
        // It was one before, and no number in it is out of range now.
        if let Ok(car) = VirtualBike::from_state(after) {
            self.car = car;
        }
        if along_m >= zero_m {
            self.flag = Some(steps);
            self.leaving = Some(Leaving::from(along_m, after.speed_mps));
        }
    }

    /// The car goes on by a step after the flag, ahead of all of them.
    pub(super) fn drive_off(&mut self, riders: &[Seen]) {
        self.leaving = self.leaving.and_then(|car| car.drive_on(riders));
    }

    /// How fast the car is a step later if it goes at its own pace from this speed on, in m/s.
    fn by_itself(&self, gradient: GradePercent, speed_mps: f64) -> f64 {
        let state = BikeState {
            speed_mps,
            ..self.car.state()
        };
        // It was one before, at another speed.
        let mut car = VirtualBike::from_state(state).unwrap_or_else(|_| self.car.clone());
        car.advance_sheltered(self.power(), gradient, SHELTER, 0.0, STEP);
        let least = SLOWEST.min(speed_mps + PULLING_AWAY * STEP_S);
        car.state().speed_mps.max(least).min(FASTEST)
    }

    /// The speed at which the field stays together, in m/s: from the line to the first of it, and
    /// from each to the next.
    fn together(&self, order: &[usize], riders: &[Seen]) -> Together {
        let first_m = self.car.distance().0 - BEHIND_IT;
        let keeps_up = |speed: f64, gap_m: f64| (speed + PER_METRE * (LARGE - gap_m)).max(0.0);
        let mut most = f64::INFINITY;
        let mut ahead_m = first_m;
        for index in order {
            let Seen { place, speed, .. } = riders[*index];
            let gap_m = ahead_m - place.along_m;
            most = most.min(keeps_up(speed, gap_m));
            ahead_m = place.along_m - BICYCLE_LENGTH;
        }
        // Nobody is in it where only the time of the car is asked for.
        let him = riders.get(HUMAN);
        let his_gap_m = him.map_or(0.0, |him| {
            let rears = riders
                .iter()
                .map(|seen| seen.place.along_m - BICYCLE_LENGTH);
            let gaps = rears.map(|rear_m| rear_m - him.place.along_m);
            let to_the_first = first_m - him.place.along_m;
            gaps.filter(|gap_m| *gap_m >= 0.0)
                .fold(to_the_first, f64::min)
        });
        Together {
            most,
            his: him.map_or(f64::INFINITY, |him| keeps_up(him.speed, his_gap_m)),
            his_gap_m,
        }
    }
}
