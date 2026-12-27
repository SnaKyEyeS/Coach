//! A race while it is ridden: the rider on the trainer among his bots.
//!
//! [`Race::advance`] takes his power and the time that has passed. Inside, time goes in
//! steps of [`STEP`], and what is left over waits for the next call: how the time is cut
//! into calls changes nothing, not even the last bit. In every step everybody decides on
//! the road as it was at its start, so nobody is ahead of the others by his place in a list.
//!
//! Before the race there may be a neutral [`roll_out`](super::roll_out): the field behind a lead car.
//! The time of the race, its places and its events count from the moment in which the flag drops. The
//! [car](super::lead_car) shelters whoever is behind it, and goes on doing so while it drives away.
//!
//! The rider is never in anybody's way and nobody is in his: he cannot steer, so where
//! there is no way round he goes through. Two bots are never in the same place.
//!
//! Whoever has crossed the line rides on easily. He keeps his place in the
//! air, so nothing changes for the one behind him at the line. Those who still
//! race no longer ride by him: they take nobody's wheel who is home, and do not steer around
//! him. But he is still there, and as two bots are never in the same place he can hold up one
//! who comes from behind.

mod view;

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::bot::{Bot, Moment, Wish};
use super::burst::Burst;
use super::chance::Chance;
use super::drive::{Drive, Rolling};
use super::events::{Event, EventKind, Watch};
use super::gaps::FirstBy;
use super::groups::Groups;
use super::hold::{Hold, Stance};
use super::lane::{FILE, Lane};
use super::moves;
use super::plan::MOST_BOTS;
use super::resolve::ResolvedRace;
use super::result::RiderId;
use super::road::{ROWS, Road, digest, files, line_up_m, longest_line_up};
use super::roll_out::{Him, RollOut};
use super::shelter::{Place, put_in_order, shelter_among};
use super::sight::{Seen, Sight};
use crate::course::{AfterTheEnd, Course};
use crate::physics::{EQUIPMENT_MASS, LEAST_SHELTER, MOST_SHELTER, RidingParameters, VirtualBike};
use crate::units::{GradePercent, Metres, MetresPerSecond, Watts};

pub use view::{HumanView, LeadCarView, PaceView, RiderView, RollOutView, WheelView};

/// The step in which a race goes on.
pub const STEP: Duration = Duration::from_millis(100);
/// The same in seconds.
pub(super) const STEP_S: f64 = 0.1;
/// Bots make up their minds, and the race is watched, every so many steps: once a second.
const STEPS_PER_THOUGHT: u64 = 10;
/// The longest time that one call of [`Race::advance`] rides on.
pub const LONGEST_CALL: Duration = Duration::from_secs(3600);
/// Nobody further away than this, in metres, gives any shelter.
const SHELTER_WITHIN: f64 = 25.0;
/// No race goes on for longer: twenty days.
const MOST_STEPS: u64 = 20 * 24 * 3600 * 10;
/// Who is slower than this, in m/s, stands; at the start everybody does, and it counts only
/// after so many steps.
const STANDING: f64 = 0.5;
const STARTED: u64 = 10;
/// The human's place in the lists of riders.
pub(super) const HUMAN: usize = 0;

/// A race that goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Race {
    road: Road,
    state: RaceState,
}

/// All that a race is besides its course, to be saved; [`Race::resume`] goes on from it to
/// the last bit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaceState {
    /// To know the course by.
    course_digest: u64,
    finish_m: f64,
    /// The width of its road.
    road_width_m: f64,
    steps: u64,
    is_ended: bool,
    /// Time that has passed since the last step ...
    waiting: Duration,
    /// ... and what the human has given in it, in watts times nanoseconds. Whole numbers:
    /// the sum does not depend on how it is cut.
    waiting_work: i64,
    /// The human first, then the bots.
    riders: Vec<Rider>,
    bots: Vec<Bot>,
    hold: Hold,
    burst: Burst,
    watch: Watch,
    first_by: FirstBy,
    /// Where the human started, in metres from the beginning of the course.
    human_start_m: f64,
    events: Vec<Event>,
    /// The neutral metres before the race, while they last and after them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roll_out: Option<RollOut>,
}

/// A rider on his bicycle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rider {
    bike: VirtualBike,
    aside_m: f64,
    power_w: i16,
    shelter: f64,
    /// What he gained in the last step, in m/s every second.
    gaining: f64,
    finished_s: Option<f64>,
}

/// Why a saved race cannot go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ResumeError {
    /// It was ridden on another course.
    #[error("this race was ridden on another course")]
    OtherCourse,
    /// What was saved does not fit together.
    #[error("this is not a whole race")]
    Broken,
}

impl Race {
    /// A race at its start, as [`RacePlan::resolve`](super::plan::RacePlan::resolve) made
    /// it for this course.
    ///
    /// The rows are drawn by lot from the seed, for the human as for the bots. They stand on the
    /// course: the last one at its beginning, and the others up to 24 m further along. With a
    /// neutral roll-out on a loop they stand so far before that. The finish is where the last lap
    /// ends, for everybody. `resolve` refuses a race that is no longer than its rows; in one made by
    /// hand, whoever stands past the finish is home in the first step.
    #[must_use]
    pub fn new(race: &ResolvedRace, course: Course, human: RidingParameters) -> Self {
        // In as many lines as they will ride in, the last row where the course begins, and who
        // stands where is drawn by lot: also for the human.
        let count = race.bots.len() + 1;
        let roll_out =
            (race.roll_out.as_ref()).map(|plan| RollOut::new(plan, &course, human, count));
        let begin_m = roll_out.as_ref().map_or(0.0, RollOut::begin_m);
        let start_m = roll_out.as_ref().map_or(0.0, RollOut::start_m);
        let abreast = files(count);
        let mut grid: Vec<usize> = (0..count).collect();
        Chance::new(race.seed, 0).shuffle(&mut grid);
        let mut places = grid.into_iter().map(|slot| Place {
            along_m: begin_m + (line_up_m(count) - ROWS * (slot / abreast) as f64),
            aside_m: if slot % abreast == abreast - 1 {
                FILE
            } else {
                -FILE
            },
        });
        let mut line_up = |parameters| {
            let place = places.next().unwrap_or(Place {
                along_m: begin_m,
                aside_m: FILE,
            });
            let (still, start) = (MetresPerSecond(0.0), Metres(place.along_m));
            let bike = VirtualBike::moving(parameters, still, start, Metres(0.0));
            Rider::at(bike, place.aside_m)
        };
        let human_rider = line_up(human);
        let hold = Hold::new(human_rider.aside_m);
        let human_start_m = human_rider.place().along_m;
        let mut riders = vec![human_rider];
        let mut bots = Vec::new();
        for (bot, stream) in race.bots.iter().zip(1..) {
            let rider = line_up(with_mass(human, bot.mass_kg));
            let chance = Chance::new(race.seed, stream);
            bots.push(Bot::new(bot, chance, rider.aside_m));
            riders.push(rider);
        }
        let state = RaceState {
            course_digest: digest(&course),
            finish_m: race.finish_m,
            road_width_m: race.road_width_m,
            steps: 0,
            is_ended: false,
            waiting: Duration::ZERO,
            waiting_work: 0,
            hold,
            burst: Burst::default(),
            watch: Watch::new(riders.len()),
            human_start_m,
            first_by: FirstBy::new(start_m + line_up_m(count)),
            events: Vec::new(),
            roll_out,
            riders,
            bots,
        };
        Self {
            road: Road::new(course, race.finish_m),
            state,
        }
    }

    /// Goes on with a race that was saved.
    ///
    /// # Errors
    /// [`ResumeError`] if it was on another course, or does not fit together.
    pub fn resume(state: RaceState, course: Course) -> Result<Self, ResumeError> {
        if state.course_digest != digest(&course) {
            return Err(ResumeError::OtherCourse);
        }
        if !state.is_sound(&course) {
            return Err(ResumeError::Broken);
        }
        Ok(Self {
            road: Road::new(course, state.finish_m),
            state,
        })
    }

    /// The race as it is to be saved.
    #[must_use]
    pub fn state(&self) -> &RaceState {
        &self.state
    }

    /// Rides on for `duration`, the human at this power. Longer than [`LONGEST_CALL`] is
    /// that long. Once the race was ended nothing happens any more.
    pub fn advance(&mut self, human: Watts, duration: Duration) {
        let mut left = duration.min(LONGEST_CALL);
        let watts = i64::from(human.0.max(0));
        while !self.state.is_ended && !left.is_zero() {
            let part = left.min(STEP - self.state.waiting);
            left -= part;
            self.state.waiting += part;
            // At most an i16 times 10⁸.
            self.state.waiting_work += watts * i64::from(part.subsec_nanos());
            if self.state.waiting == STEP {
                let mean = self.state.waiting_work / i64::from(STEP.subsec_nanos());
                self.state.waiting = Duration::ZERO;
                self.state.waiting_work = 0;
                self.step(i16::try_from(mean).unwrap_or(i16::MAX));
            }
        }
    }

    /// Ends the race as it is: who has not finished keeps his place without a time.
    pub fn end(&mut self) {
        self.state.is_ended = true;
    }

    /// Whether everybody is home, or the race was ended.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.state.is_ended || self.state.riders.iter().all(|r| r.finished_s.is_some())
    }

    /// The time that has been ridden, a neutral roll-out counted.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        Duration::from_millis(self.state.steps.saturating_mul(100)) + self.state.waiting
    }

    /// Where the race ends, in metres from the beginning of the course, every lap counted.
    #[must_use]
    pub fn finish_m(&self) -> f64 {
        self.state.finish_m
    }

    /// A number that is another one for another course.
    #[must_use]
    pub fn course_digest(&self) -> u64 {
        self.state.course_digest
    }

    /// Whether it can be ridden: one that was not made by
    /// [`RacePlan::resolve`](super::plan::RacePlan::resolve) for this course may hold anything.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        self.state.is_sound(self.road.course())
    }

    /// What has happened so far, in the order of time.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.state.events
    }

    /// One step, the human at this power.
    fn step(&mut self, human: i16) {
        let Self { road, state } = self;
        let now_s = state.now_s();
        // None from the flag on, and without a roll-out.
        let car = state.neutral().map(RollOut::line);
        let seen = state.seen();
        let order = front_to_back(&seen);
        let groups = Groups::new(&order, &seen);
        state.find_shelter(&seen);
        // The start of a race is no attack: its first minute counts from the flag.
        if car.is_none() {
            state.burst.ride(human.into(), STEP_S);
        }

        let is_time_to_think = (state.steps - state.start_step()) % STEPS_PER_THOUGHT == 0;
        if is_time_to_think && car.is_none() {
            let news = state.watch.look(now_s, &seen, &groups);
            state.events.extend(news);
        }
        let gradients: Vec<GradePercent> = seen
            .iter()
            .map(|rider| road.gradient(rider.place.along_m))
            .collect();
        let lane = Lane::of(state.road_width_m);
        let RaceState {
            riders, bots, hold, ..
        } = state;
        let mut wishes = Vec::with_capacity(riders.len());
        let mut off_the_car_n = 0.0;
        for (me, rider) in riders.iter().enumerate() {
            let bot = me.checked_sub(1).and_then(|index| bots.get_mut(index));
            let sight = Sight {
                me,
                riders: &seen,
                groups: &groups,
                lane,
                // The person chooses for himself whom he rides behind.
                slowest_mps: bot.as_ref().map_or(0.0, |bot| bot.slowest_mps(now_s)),
            };
            let at = Moment {
                sight,
                road,
                rolling: Rolling {
                    parameters: rider.bike.parameters(),
                    speed: sight.mine().speed,
                    gradient: gradients[me],
                    shelter: rider.shelter,
                },
                now_s,
                car,
            };
            wishes.push(match bot {
                Some(bot) => {
                    match car {
                        _ if !is_time_to_think => {}
                        Some(_) => bot.roll_out(&at),
                        None => bot.think(&at),
                    }
                    bot.act(&at)
                }
                None => {
                    let help = hold.decide(&at, human.into(), STEP_S);
                    // He cannot pass the car: near its rear the brakes are on, whatever he gives.
                    off_the_car_n = car.map_or(0.0, |car| {
                        let line = car.wheel(at.sight.mine().place.along_m);
                        let most = line.come_up(at.rolling.speed);
                        at.rolling.brakes_against(human.into(), most)
                    });
                    Wish {
                        drive: Drive {
                            power_w: if off_the_car_n > 0.0 {
                                0.0
                            } else {
                                help.push_w
                            },
                            braking_n: help.braking_n.max(off_the_car_n),
                        },
                        line_m: help.line_m,
                    }
                }
            });
        }
        let him = Him {
            speed: seen[HUMAN].speed,
            power_w: human,
            braking_n: wishes[HUMAN].drive.braking_n,
            off_the_car_n,
            efficiency: state.riders[HUMAN].bike.parameters().efficiency,
        };
        state.lead_out(road, &order, &seen, him);
        state.go_aside(&order, &wishes);
        state.go_along(&gradients, &order, &seen, &wishes, human);
        state.steps += 1;
        state.arrive(&seen);
        state.look_at_the_wheel();
    }
}

/// The drag area grows with this power of the body mass.
///
/// From D. P. Heil, "Body mass scaling of projected frontal area in competitive cyclists", Eur
/// J Appl Physiol 85 (2001) 358-366, doi 10.1007/s004210100424: the frontal area goes with the
/// mass to the power of 0.762, and with an exponent of about -0.45 for the drag coefficient
/// 0.312 is left. Read in an abstract and a summary, not in the paper itself.
const DRAG_BY_MASS: f64 = 0.312;

/// The bicycle and the air of the human for a rider of another body mass, in kg. With the same
/// mass it is the same to the last bit.
fn with_mass(human: RidingParameters, mass_kg: f64) -> RidingParameters {
    let times = (mass_kg / (human.mass - EQUIPMENT_MASS)).powf(DRAG_BY_MASS);
    let own = human.with_rider(mass_kg);
    RidingParameters {
        // Not a number only for a human who weighs nothing.
        drag_area: if times.is_finite() {
            own.drag_area * times
        } else {
            own.drag_area
        },
        ..own
    }
}

/// All riders from the front to the back.
fn front_to_back(riders: &[Seen]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..riders.len()).collect();
    let along = |index: usize| riders[index].place.along_m;
    order.sort_by(|a, b| along(*b).total_cmp(&along(*a)));
    order
}

impl Rider {
    fn at(bike: VirtualBike, aside_m: f64) -> Self {
        Self {
            bike,
            aside_m,
            power_w: 0,
            shelter: 0.0,
            gaining: 0.0,
            finished_s: None,
        }
    }

    /// Whether he may be there `now_s` seconds into a race that ends at `finish_m`, if the last row
    /// stood at `begin_m` so many seconds ago. That his bicycle is one was seen when it was read.
    fn is_sound(
        &self,
        lane: Lane,
        (begin_m, ridden_s): (f64, f64),
        finish_m: f64,
        now_s: f64,
    ) -> bool {
        let state = self.bike.state();
        let most_m = longest_line_up() + f64::from(state.max_speed_mps) * ridden_s;
        // Gravity and the brakes together change a speed by less than this in a step.
        const MOST_GAINED: f64 = 1000.0;
        (begin_m..=begin_m + most_m).contains(&state.distance_m)
            && state.climbed_m <= most_m
            && lane.has(self.aside_m)
            && self.power_w >= 0
            && (LEAST_SHELTER..=MOST_SHELTER).contains(&self.shelter)
            && self.gaining.abs() <= MOST_GAINED
            && match self.finished_s {
                Some(time_s) => (0.0..=now_s).contains(&time_s) && state.distance_m >= finish_m,
                None => state.distance_m < finish_m,
            }
    }

    fn place(&self) -> Place {
        Place {
            along_m: self.bike.distance().0,
            aside_m: self.aside_m,
        }
    }

    /// The energy of the motion, in joules, as the simulated bicycle counts it.
    fn motion_j(&self, speed: f64) -> f64 {
        let own = self.bike.parameters();
        0.5 * (own.mass + own.wheel_mass) * speed * speed
    }

    /// Rides one step and goes no further than this. Whoever would is held up: he loses his
    /// speed, as with brakes.
    fn ride(&mut self, power: Watts, gradient: GradePercent, braking_n: f64, furthest_m: f64) {
        let before = self.bike.state();
        self.bike
            .advance_sheltered(power, gradient, self.shelter, braking_n, STEP);
        let mut after = self.bike.state();
        if after.distance_m > furthest_m {
            let wanted = after.distance_m - before.distance_m;
            after.distance_m = furthest_m.max(before.distance_m);
            let share = (after.distance_m - before.distance_m) / wanted;
            after.speed_mps = after.speed_mps.min(wanted * share / STEP_S);
            after.climbed_m = before.climbed_m + (after.climbed_m - before.climbed_m) * share;
            // It was one before, and it is slower and further back.
            if let Ok(held_up) = VirtualBike::from_state(after) {
                self.bike = held_up;
            }
        }
        self.gaining = (after.speed_mps - before.speed_mps) / STEP_S;
    }
}

impl RaceState {
    /// The time of the race in seconds: 0 until the flag drops.
    fn now_s(&self) -> f64 {
        if self.neutral().is_some() {
            0.0
        } else {
            (self.steps - self.start_step()) as f64 * STEP_S
        }
    }

    /// The neutral roll-out, while it lasts.
    fn neutral(&self) -> Option<&RollOut> {
        self.roll_out.as_ref().filter(|roll_out| roll_out.is_on())
    }

    /// The step from which the race counts its time; before the flag the very first.
    fn start_step(&self) -> u64 {
        let flag = self.roll_out.as_ref().and_then(RollOut::flag);
        flag.unwrap_or(0)
    }

    /// Whether everything in it fits together, on its course: it may have been read from a
    /// damaged file. What cannot be is refused, so that nothing further on has to ask.
    fn is_sound(&self, course: &Course) -> bool {
        let roll_out = self.roll_out.as_ref();
        let is_rolled_out =
            |car: &RollOut| car.is_sound(course, self.finish_m, self.riders.len(), self.steps);
        // Before anything is worked out with it: the flag may be told of a step that is to come.
        if !roll_out.is_none_or(is_rolled_out) {
            return false;
        }
        let (count, now_s, finish_m) = (self.riders.len(), self.now_s(), self.finish_m);
        let lane = Lane::of(self.road_width_m);
        let laps = finish_m / course.length().0;
        let is_whole = (laps - laps.round()).abs() < 1e-9 * laps && laps.round() >= 1.0;
        let is_once = course.after_the_end() == AfterTheEnd::Over;
        let most_work = i64::from(self.waiting.subsec_nanos()) * i64::from(i16::MAX);
        let ridden_s = self.steps as f64 * STEP_S;
        let begin_m = roll_out.map_or(0.0, RollOut::begin_m);
        let start_m = roll_out.map_or(0.0, RollOut::start_m) + line_up_m(count);
        is_whole
            && (!is_once || laps.round() == 1.0)
            && Lane::is_enough(self.road_width_m)
            && self.steps < MOST_STEPS
            && self.waiting < STEP
            && (0..=most_work).contains(&self.waiting_work)
            && count == self.bots.len() + 1
            && count <= MOST_BOTS as usize + 1
            && self.watch.is_sound(count)
            && self.burst.is_sound(now_s)
            && self.hold.is_sound(count, lane)
            && self.first_by.is_sound(start_m, finish_m, now_s)
            && (begin_m..=begin_m + line_up_m(count)).contains(&self.human_start_m)
            && (self.riders.first())
                .is_some_and(|human| human.place().along_m >= self.human_start_m)
            && self
                .riders
                .iter()
                .all(|rider| rider.is_sound(lane, (begin_m, ridden_s), finish_m, now_s))
            && self
                .bots
                .iter()
                .all(|bot| bot.is_sound(count, lane, finish_m, now_s))
            && self
                .events
                .iter()
                .all(|event| event.is_sound(count, (begin_m, finish_m), now_s))
    }

    /// The road as everybody sees it.
    fn seen(&self) -> Vec<Seen> {
        // On a wheel he may go hard to stay there: that is no attack. Nor is anything while it is
        // neutral.
        let neutral = self.neutral();
        let human_attacks = neutral.is_none() && self.burst.is_on() && self.hold.is_in_the_wind();
        // Who goes up to the car takes nobody along: the others keep their places.
        let goes_up = neutral.is_some_and(|car| {
            let (car, me) = (car.line(), self.riders[HUMAN].bike.state());
            let is_faster = self.hold.wheel().is_none() && car.is_slower_than(me.speed_mps);
            (self.hold.stance() == Stance::Passing || is_faster)
                && !car.is_right_behind(me.distance_m)
        });
        let riders = self.riders.iter().enumerate();
        riders
            .map(|(index, rider)| {
                let bot = index.checked_sub(1).and_then(|index| self.bots.get(index));
                let is_home = rider.finished_s.is_some();
                Seen {
                    place: rider.place(),
                    speed: rider.bike.state().speed_mps,
                    gaining: rider.gaining,
                    falls_back: bot
                        .map_or(self.hold.stance() == Stance::FallingBack, Bot::falls_back),
                    comes_through: bot.map_or(goes_up, Bot::comes_through),
                    attacks: !is_home && bot.map_or(human_attacks, Bot::attacks),
                    is_home,
                    stands: self.steps > STARTED
                        && rider.bike.state().speed_mps < STANDING
                        // Behind the car one waits, and rides round nobody.
                        && neutral.is_none(),
                }
            })
            .collect()
    }

    /// The share of the air that the others save everybody now.
    fn find_shelter(&mut self, seen: &[Seen]) {
        let mut places: Vec<Place> = seen.iter().map(|rider| rider.place).collect();
        put_in_order(&mut places);
        let car = self.roll_out.as_ref().and_then(RollOut::car);
        let rear = car.map(|car| car.rear);
        for (rider, mine) in self.riders.iter_mut().zip(seen) {
            let is_near =
                |other: &Place| (other.along_m - mine.place.along_m).abs() < SHELTER_WITHIN;
            rider.shelter = shelter_among(mine.place, places.iter().copied().filter(is_near), rear);
        }
    }

    /// The lead car goes on, if there is one: before the others, who stay behind it.
    fn lead_out(&mut self, road: &Road, order: &[usize], seen: &[Seen], him: Him) {
        let steps = self.steps + 1;
        let Some(car) = &mut self.roll_out else {
            return;
        };
        if car.is_on() {
            let gradient = road.gradient(car.line_m());
            car.go(gradient, order, seen, him, steps);
        } else {
            car.drive_off(seen);
        }
    }

    /// The first half of a step: everybody towards the line he wants.
    fn go_aside(&mut self, order: &[usize], wishes: &[Wish]) {
        let lane = Lane::of(self.road_width_m);
        for &index in order {
            let rider = &self.riders[index];
            let from = rider.place();
            let speed = rider.bike.state().speed_mps;
            let line_m = moves::aside(lane, from.aside_m, wishes[index].line_m, speed, STEP_S);
            let bots = self.riders.iter().enumerate().skip(HUMAN + 1);
            let others = bots.filter(|(other, _)| *other != index);
            if index == HUMAN || moves::is_free(from, line_m, others.map(|(_, r)| r.place())) {
                self.riders[index].aside_m = line_m;
            }
        }
    }

    /// The second half: everybody along the road, the foremost first.
    fn go_along(
        &mut self,
        gradients: &[GradePercent],
        order: &[usize],
        seen: &[Seen],
        wishes: &[Wish],
        human: i16,
    ) {
        // In the step in which the flag drops still behind the line.
        let is_neutral = |car: &&RollOut| car.flag().is_none_or(|flag| flag > self.steps);
        let car = self.roll_out.as_ref().filter(is_neutral);
        let line_m = car.map_or(f64::INFINITY, RollOut::line_m);
        for (rank, &index) in order.iter().enumerate() {
            let gradient = gradients[index];
            let Drive { power_w, braking_n } = wishes[index].drive;
            if index == HUMAN {
                self.ride_human(human, power_w, braking_n, gradient, line_m);
                continue;
            }
            let place = |other: usize| Place {
                along_m: seen[other].place.along_m,
                aside_m: self.riders[other].aside_m,
            };
            let ahead = order[..rank].iter().filter(|other| **other != HUMAN);
            let furthest_m = moves::furthest(
                place(index),
                ahead.map(|other| (place(*other), self.riders[*other].bike.distance().0)),
            );
            let Some(bot) = self.bots.get_mut(index - 1) else {
                continue;
            };
            let power = bot.legs_mut().ride(power_w, STEP);
            let rider = &mut self.riders[index];
            rider.power_w = power.0;
            rider.ride(power, gradient, braking_n, furthest_m.min(line_m));
        }
    }

    /// The human goes wherever his power takes him, with what holding a wheel adds and
    /// takes off, and that is put to account; but not past `line_m`.
    fn ride_human(
        &mut self,
        human: i16,
        push_w: f64,
        braking_n: f64,
        gradient: GradePercent,
        line_m: f64,
    ) {
        let rider = &mut self.riders[HUMAN];
        rider.power_w = human;
        let mut free = rider.clone();
        let power = Watts(human.saturating_add(push_w as i16));
        rider.ride(power, gradient, braking_n, line_m);
        let taken_j = if braking_n > 0.0 {
            free.ride(power, gradient, 0.0, line_m);
            free.motion_j(free.bike.state().speed_mps)
                - rider.motion_j(rider.bike.state().speed_mps)
        } else {
            0.0
        };
        self.hold.book(push_w * STEP_S, taken_j);
    }

    /// Whether he is still behind his wheel, now that all have gone on.
    fn look_at_the_wheel(&mut self) {
        let place = |index: usize| self.riders.get(index).map(Rider::place);
        self.hold.look(self.riders[HUMAN].place(), place);
    }

    /// Who has crossed the line in the step that is just over, and how far the first is.
    fn arrive(&mut self, before: &[Seen]) {
        if self.neutral().is_some() {
            return;
        }
        let now_s = self.now_s();
        let finish_m = self.finish_m;
        let mut arrivals = Vec::new();
        for (index, (rider, before)) in self.riders.iter_mut().zip(before).enumerate() {
            let (from, to) = (before.place.along_m, rider.bike.distance().0);
            if rider.finished_s.is_none() && to >= finish_m {
                let share = ((finish_m - from) / (to - from)).clamp(0.0, 1.0);
                let time_s = now_s - STEP_S + STEP_S * share;
                rider.finished_s = Some(time_s);
                arrivals.push((time_s, index));
            }
        }
        arrivals.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        for (time_s, index) in arrivals {
            let earlier = |rider: &&Rider| rider.finished_s.is_some_and(|time| time < time_s);
            let rank = self.riders.iter().filter(earlier).count() + 1;
            self.first_by.reach(finish_m, time_s);
            self.events.push(Event {
                time_s,
                distance_m: finish_m,
                rider: RiderId::at(index),
                kind: EventKind::Finished(rank),
            });
        }
        let racing = self
            .riders
            .iter()
            .filter(|rider| rider.finished_s.is_none());
        let front = racing
            .map(|rider| rider.bike.distance().0)
            .fold(0.0, f64::max);
        self.first_by.reach(front.min(finish_m), now_s);
    }
}

#[cfg(test)]
mod neutral;
#[cfg(test)]
mod promise;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod told;
