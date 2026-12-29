//! Virtual gears: what a rider on a trainer with one real gear feels as the gears of
//! a bicycle, over plain FTMS.
//!
//! # Principle
//!
//! In simulation mode a trainer makes its resistance from the speed of its own wheel
//! and the road it is told. With one real gear a turn of the cranks always takes that
//! wheel the same way, its *development* `d` in metres. In a virtual gear of
//! development `D` the bicycle would go `k = D / d` times as fast at the same cadence,
//! and the same torque at the cranks needs `k` times the force of the road there:
//!
//! ```text
//! force of the trainer (v) = k · F(k · v)
//! ```
//!
//! With `F(v) = m g (slope + rolling) + ½ c v²` this is again a road, so it can be told
//! to any trainer: slope and rolling resistance times `k` (and the ratio of our mass to
//! the one the trainer assumes), wind resistance times `k³`.
//!
//! Two of these numbers are not known beforehand and are measured on the way:
//! `d`, from the speed the trainer reports, the cadence and the power; and how the force the
//! trainer really makes compares with what the road asks for (its assumed mass, its
//! calibration), from the power meter: the *trim*.
//!
//! # Safety of the legs
//!
//! What counts is the force at the present speed. It falls at once, and rises only by
//! a limited power at once and per second, whatever the reason: a shift, a climb, the
//! trim. A shift down never adds to it. It does not rise while the rider slows down,
//! gives way below a low cadence as a workout does, and is light for legs at rest, at the
//! start, and while the trainer is gone. The rule is that of [`crate::rise`]; what comes up
//! while the legs rest is met under it, too. How a load is made so that it keeps to that at every
//! speed that the wheel may have is in `shape.rs`.

mod cassette;
mod measured;
mod road;
mod shape;
pub mod sim;
#[cfg(test)]
mod tests;

use crate::codec::ftms::SimulationParameters;
use crate::flywheel::Flywheel;
use crate::model::Gearing;
use crate::physics::{RidingParameters, VirtualBike};
use crate::rise::{A_SECOND, AT_ONCE, FASTEST, Legs, Rise, SLOW, Wheel, as_force};
use crate::road_load::RoadLoad;
use crate::trainer::TrainerFigures;
use crate::units::{GradePercent, Instant, MetresPerSecond, Rpm, Watts};

use measured::{Development, Driven, Trim};
use road::{Scale, a_step, balance, force, parts, told};
use shape::{Bounds, Span};

pub use cassette::{Gear, Gears};
pub use measured::TrimReading;

/// Who decides on the gear, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShiftMode {
    /// The rider shifts chainrings and sprockets separately; every combination goes.
    Manual,
    /// The rider shifts up or down through one sequence, and chainring and sprocket
    /// follow: an electronic synchronised shift.
    #[default]
    Synchro,
}

/// How virtual gears behave.
#[derive(Debug, Clone, PartialEq)]
pub struct GearsConfig {
    /// The chainrings and sprockets of the bicycle. Default 50/34 and 11-34, 12-speed.
    pub gearing: Gearing,
    /// Circumference of its wheels, in metres. Default 2.136, 700 × 28C.
    pub circumference: f64,
    /// The mode a ride begins in. Default synchro.
    pub mode: ShiftMode,
    /// Steepest slope a trainer is asked for. Default 16 %, what a KICKR CORE is sold
    /// for.
    pub max_grade: GradePercent,
    /// Steepest descent it is asked for. Default −20 %.
    pub min_grade: GradePercent,
    /// Most power, at the present cadence, by which the load rises at once. Default
    /// 60 W.
    pub rise_at_once: f64,
    /// How fast it rises after that, in watts per second. Default 60.
    pub rise: f64,
    /// Load for legs that do not turn yet, in watts. Default 50, as in a workout.
    pub start_power: f64,
    /// Below this cadence the load gives way, with the square of the cadence. Default
    /// 50 rpm, as in a workout.
    pub low_cadence: Rpm,
}

impl Default for GearsConfig {
    fn default() -> Self {
        Self {
            gearing: Gearing::compact_road(),
            circumference: 2.136,
            mode: ShiftMode::default(),
            max_grade: GradePercent(16.0),
            min_grade: GradePercent(-20.0),
            rise_at_once: AT_ONCE,
            rise: A_SECOND,
            start_power: 50.0,
            low_cadence: Rpm(50.0),
        }
    }
}

/// Why the gear is another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftReason {
    /// The bicycle set off from a standstill: the gear for this road.
    Start,
    /// The rider.
    Rider,
}

/// What there is to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GearStatus {
    /// The gear.
    pub gear: Gear,
    /// Its place in the sequence of the synchronised shift, 1 being the easiest, and
    /// how many there are. None for a combination that is not part of it.
    pub place: Option<(usize, usize)>,
    /// Who decides on it.
    pub mode: ShiftMode,
    /// How many chainrings the bicycle has. With one, both modes are the same.
    pub chainrings: usize,
    /// Whether there is a harder gear to shift to, and an easier one.
    pub can_shift_up: bool,
    /// See `can_shift_up`.
    pub can_shift_down: bool,
    /// Whether the rider can go to a larger chainring, and to a smaller one.
    pub can_shift_front_up: bool,
    /// See `can_shift_front_up`.
    pub can_shift_front_down: bool,
    /// The trainer cannot make the load of this gear here: it holds the most it can.
    pub is_beyond_trainer: bool,
}

/// What the road is worked out from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Riding {
    /// The road to be felt.
    pub load: RoadLoad,
    /// Whether the load must be light: the cranks do not turn, or nobody knows, or
    /// the trainer is gone.
    pub is_light: bool,
    /// The trainer has not answered to the last road yet: the load does not rise.
    pub is_pending: bool,
}

/// Metres the trainer's wheel goes in a turn of the cranks until it has been measured: 50 × 14 and 2.1 m, as
/// measured on a KICKR CORE 2 with a Zwift Cog. A first guess at what a load has to feel like; how fast the
/// wheel can be at most is not taken from it.
const ASSUMED_DEVELOPMENT: f64 = 7.5;
/// After a stall in the calls, time that counts towards a rise at most.
const LONGEST_STEP_MS: u64 = 2000;
/// The cranks drive the trainer's wheel as long as they are this fast for its speed. Slower,
/// the wheel runs on by itself.
const DRIVEN: f64 = 0.9;
/// By so many times the real gear can be easier than it is thought to be, and a speed that the
/// trainer tells still be believed at once: with 34 teeth in front in place of 50. One that is
/// easier yet has to be borne out by the power first.
const EASIER: f64 = 0.65;
/// By so much an order may bring more than it was meant to because it is late.
const FEW_WATTS: f64 = 15.0;
/// So many times as fast as it is thought to be the wheel can be, beside what it gains meanwhile. Where
/// the trainer tells its speed: a sensor's error, and one turn of the cranks against another.
const SURELY: f64 = 1.05;
/// Where only the legs tell it, it is up to what is known of the real gear ([`Development::unsure`]). Where
/// nothing is, or not even the legs do: 56 teeth on 11 are 1.43 times the 50 on 14 that is assumed.
const HARDLY: f64 = 1.6;
/// So late a trainer may tell its speed, in milliseconds. Once the real gear is known the legs tell that as well.
const LATE_MS: u64 = 1000;
/// The bicycle stands, more or less.
const STANDING: MetresPerSecond = MetresPerSecond(2.0);
/// Power with which a rider is assumed to set off, in W for each kg that moves.
const START_POWER: f64 = 1.8;
/// And the cadence.
const START_CADENCE: f64 = 85.0;

/// What the legs have, or will have as soon as the trainer has answered.
#[derive(Debug, Clone, Copy)]
struct Had {
    asked: SimulationParameters,
    /// The road that it is known to have, while another one is under way, and the rise that was
    /// allowed for that.
    under_way: Option<(SimulationParameters, Rise)>,
    /// A shift down takes its share off at once.
    eased_to: f64,
    mass: f64,
}

impl Had {
    /// The force of it. An order may take seconds to arrive, and the wheel gain speed meanwhile:
    /// it was allowed to bring so many watts, and no more for being late.
    fn force(&self, speed: f64) -> f64 {
        let asked = force(&self.asked, speed, self.mass);
        let felt = self.under_way.map_or(asked, |(taken, rise)| {
            let most = force(&taken, speed, self.mass) + rise.under_way(speed);
            // For a few watts it is not told anything new: that would only put its answer off.
            if asked > most + as_force(FEW_WATTS, speed) {
                most
            } else {
                asked
            }
        });
        felt * self.eased_to
    }
}

/// How what he has may become more.
#[derive(Debug, Clone, Copy)]
struct Grows {
    /// It is to be light, whatever he had.
    is_light: bool,
    /// By more force at the speed of now.
    by_force: bool,
    /// By more wind, that is by more force at a higher speed.
    by_wind: bool,
}

/// The gears of a ride, and the road they make of the one that is ridden.
#[derive(Debug, Clone)]
pub struct VirtualGears {
    config: GearsConfig,
    trainer: TrainerFigures,
    riding: RidingParameters,
    gears: Gears,
    gear: Gear,
    mode: ShiftMode,
    /// The gear is one that the rider chose, or rode in before: it stays when the
    /// bicycle sets off.
    is_chosen: bool,
    development: Development,
    trim: Trim,
    legs: Legs,
    wheel: Wheel,
    flywheel: Flywheel,
    /// The road last asked for, and the last one the trainer is known to have taken.
    asked: SimulationParameters,
    taken: SimulationParameters,
    /// The one that it had at the last reading of the power.
    brakes_for: SimulationParameters,
    /// Somebody rides on that road, and has it on his legs: only then there is something to learn.
    is_ridden: bool,
    rise: Rise,
    /// Share of the load that shifts to easier gears since the last road leave; 1 without
    /// one.
    eased_to: f64,
    at: Instant,
    is_beyond_trainer: bool,
    /// Gear changes nobody has asked about yet.
    shifts: Vec<ShiftReason>,
}

impl VirtualGears {
    /// The gears of a bicycle with these properties, the rider's mass included, on such a
    /// trainer.
    #[must_use]
    pub fn new(
        config: GearsConfig,
        trainer: TrainerFigures,
        riding: RidingParameters,
        now: Instant,
    ) -> Self {
        let gears = Gears::new(&config.gearing);
        let mut made = Self {
            gear: gears.all()[0],
            mode: config.mode,
            is_chosen: false,
            development: Development::new(ASSUMED_DEVELOPMENT),
            trim: Trim::new(trainer.flywheel),
            legs: Legs::default(),
            wheel: Wheel::new(trainer),
            flywheel: Flywheel::new(&trainer),
            trainer,
            asked: SimulationParameters::default(),
            taken: SimulationParameters::default(),
            brakes_for: SimulationParameters::default(),
            is_ridden: false,
            rise: Rise::new(config.rise_at_once, config.rise),
            eased_to: 1.0,
            at: now,
            is_beyond_trainer: false,
            shifts: Vec::new(),
            gears,
            riding,
            config,
        };
        made.gear = made.gear_to_start(RoadLoad::default());
        made
    }

    // ---- What is measured ----------------------------------------------------------

    /// The power according to the meter that was chosen for the ride. Not that of
    /// another one that stands in for it: the trainer is compared with this.
    pub fn power(&mut self, watts: Watts, at: Instant) {
        let cadence = self.legs.cadence(at);
        let speed = cadence.map(|rpm| self.wheel_speed(rpm));
        let expected = speed.map(|speed| (speed, self.force_at(&self.asked, speed) * speed));
        self.trim.power(watts, cadence, expected, at);
    }

    /// The power that counts for the ride, also that of a meter that stands in for the one
    /// chosen: whether the legs push at all. With it the real gear is learned.
    pub fn effort(&mut self, watts: Watts, at: Instant) {
        self.legs.push(watts, at);
        self.flywheel.push(watts, at);
        // A brake takes a moment to follow.
        let brakes_for = core::mem::replace(&mut self.brakes_for, self.taken);
        let cadence = self.legs.cadence_now(at);
        let Some(cadence) = cadence.filter(|_| self.is_ridden && !self.legs.are_resting(at)) else {
            self.development.is_not_driven();
            return;
        };
        let (slope, wind) = parts(&brakes_for, self.trainer.mass);
        let driven = Driven {
            at,
            told: self.wheel.told_now(at),
            turns: f64::from(cadence.0) / 60.0,
            watts: watts.as_f64(),
            slope,
            wind,
        };
        if self.development.is_driven(driven, &self.trainer) {
            self.trim.begin_anew();
        }
    }

    /// The cadence that counts for the ride.
    pub fn cadence(&mut self, rpm: Rpm, at: Instant) {
        self.legs.turn(rpm, at);
        self.flywheel.pedal(rpm, self.wheel_speed(rpm) * EASIER, at);
    }

    /// The speed the trainer reports: that of its wheel.
    pub fn trainer_speed(&mut self, speed: MetresPerSecond, at: Instant) {
        let legs = self.legs.cadence(at).map(|rpm| self.wheel_speed(rpm));
        self.wheel.turn(speed, legs.unwrap_or(0.0) * EASIER, at);
        // What cannot be true teaches nothing. Whether it can by his legs is asked when it is known how they turned then.
        let told = speed.0.into();
        if self.wheel.may_teach(told) {
            self.flywheel.turn(speed, self.wheel.agrees(told), at);
        }
    }

    // ---- What the rider asks for ---------------------------------------------------

    /// Shifts by so many gears, up if positive: through the sequence, or in manual mode
    /// through the sprockets. False if there is none further on.
    pub fn shift(&mut self, by: i8) -> bool {
        let mut gear = self.gear;
        for _ in 0..by.unsigned_abs() {
            gear = self.next(gear, by > 0).unwrap_or(gear);
        }
        self.shift_by_hand(gear)
    }

    /// Goes to the next larger chainring, or to the next smaller one if `by` is
    /// negative, the sprocket staying. False if there is none.
    pub fn shift_front(&mut self, by: i8) -> bool {
        self.gears
            .front(self.gear, by > 0)
            .is_some_and(|gear| self.shift_by_hand(gear))
    }

    fn shift_by_hand(&mut self, gear: Gear) -> bool {
        let is_done = self.go_to(gear, ShiftReason::Rider);
        self.is_chosen |= is_done;
        is_done
    }

    /// Who decides on the gear from now on. The gear stays as it is.
    pub fn set_mode(&mut self, mode: ShiftMode) {
        self.mode = mode;
    }

    /// Who decides on the gear.
    #[must_use]
    pub fn mode(&self) -> ShiftMode {
        self.mode
    }

    /// Puts it in the gear of an earlier part of the ride. If the bicycle has been given other
    /// gears since, that is the one that feels most like it.
    pub fn restore(&mut self, gear: Gear, mode: ShiftMode) {
        self.mode = mode;
        self.gear = if self.gears.has(gear) {
            gear
        } else {
            self.gears.nearest(gear.ratio())
        };
        self.is_chosen = true;
    }

    /// The next gear, harder or easier, in the mode of now.
    fn next(&self, gear: Gear, is_up: bool) -> Option<Gear> {
        match self.mode {
            ShiftMode::Manual => self.gears.rear(gear, is_up),
            ShiftMode::Synchro => self.gears.next(gear, is_up),
        }
    }

    fn go_to(&mut self, gear: Gear, reason: ShiftReason) -> bool {
        if gear == self.gear {
            return false;
        }
        self.eased_to *= (gear.ratio() / self.gear.ratio()).min(1.0);
        self.gear = gear;
        self.shifts.push(reason);
        true
    }

    // ---- What the trainer is told --------------------------------------------------

    /// The trainer holds nothing any more: it was let go, or it is gone, or somebody else has
    /// it. Whatever comes next grows from nothing, however fast the wheel turns.
    /// Nor is there a road any more with which a power could be compared, so the trim learns nothing.
    pub fn let_go(&mut self) {
        self.asked = SimulationParameters::default();
        self.taken = self.asked;
        self.is_ridden = false;
        self.rise.forfeit();
        self.rise.is_answered();
    }

    /// Nobody rides, and the wheel runs on against what it was told last: how fast it is has to be
    /// known when it goes on.
    pub fn roll_on(&mut self, now: Instant) {
        let (has, mass) = (self.asked, self.trainer.mass);
        let power = self.legs.power(now);
        self.flywheel.learn();
        self.wheel
            .roll(power, |speed| force(&has, speed, mass), now);
    }

    /// The bicycle sets off, or goes on after a pause, at `speed`.
    pub fn begin(&mut self, load: RoadLoad, speed: MetresPerSecond, now: Instant) {
        self.at = now;
        self.let_go();
        // Once there is a gear it is up to the rider, also after a stop.
        if speed < STANDING && !self.is_chosen {
            self.go_to(self.gear_to_start(load), ShiftReason::Start);
        }
        self.is_chosen = true;
    }

    /// The trainer holds again what it was told last, which was light: the load grows from now on,
    /// however long ago that was worked out.
    pub fn holds_again(&mut self, now: Instant) {
        self.at = now;
        self.rise.forfeit();
    }

    /// The road to tell the trainer now, for the one that is to be felt.
    pub fn road(&mut self, riding: Riding, now: Instant) -> SimulationParameters {
        let passed = now.millis_since(self.at).min(LONGEST_STEP_MS);
        self.at = now;
        self.trim.advance(passed);
        let cadence = self.legs.cadence(now);
        // With the road that it has had until now.
        self.roll_on(now);
        self.look_at_the_wheel(cadence, now);

        let (whole, is_beyond) = self.scale().road(
            &riding.load.sheltered(&self.riding),
            riding.load.gradient,
            &self.config,
            self.trainer.mass,
        );
        self.is_beyond_trainer = is_beyond && !riding.is_light;
        self.trim.is_frozen = riding.is_light || is_beyond;
        self.is_ridden = !riding.is_light;

        // A shift down is felt as one even while the load still grows towards that of the
        // gears before: it takes its share off now, and the growth begins again from there.
        let eased_to = core::mem::replace(&mut self.eased_to, 1.0);
        if !riding.is_pending {
            self.rise.earn(passed);
        }
        if eased_to < 1.0 || riding.is_light {
            self.rise.forfeit();
        }
        let rests = self.legs.are_resting(now);
        let had = Had {
            eased_to,
            ..self.had(riding.is_pending)
        };
        let span = self.span(cadence, &had, now);
        if rests && !riding.is_light && eased_to >= 1.0 {
            let runs = span.runs.max(SLOW);
            if self.force_at(&whole, runs) >= had.force(runs) {
                // He has what he had, and that as it is: the same force at this speed, made of more
                // slope and less wind, would be more than that as soon as the wheel is slower.
                self.asked = had.asked;
                return self.asked;
            }
        }
        // Nothing comes to legs that slow down. But what they have may be told as more wind and less
        // slope, if the trainer tells how fast its wheel is: that only makes it lighter for them.
        let slows = self.legs.are_slowing(now);
        let is_ready = !riding.is_pending && !rests;
        let grows = Grows {
            is_light: riding.is_light,
            by_force: is_ready && !slows,
            by_wind: is_ready && (!slows || self.wheel.believed(now).is_some()),
        };
        self.grow(&whole, &had, span, grows, self.easing(cadence))
    }

    /// Goes from what he has towards the whole road, as far as that is safe at every speed that the wheel
    /// may have.
    fn grow(
        &mut self,
        whole: &SimulationParameters,
        had: &Had,
        span: Span,
        grows: Grows,
        easing: f64,
    ) -> SimulationParameters {
        let mass = self.trainer.mass;
        let light = |speed: f64| as_force(self.config.start_power, speed);
        // The most at a speed: a light load, or what he has and what may come to it.
        let most = |speed: f64, grows_by: bool| {
            let felt = had.force(speed);
            if grows.is_light {
                light(speed).max(felt)
            } else if grows_by {
                felt + self.rise.force(speed)
            } else {
                felt
            }
        };
        let wanted = balance(whole, span.slowest, mass);
        let spared = wanted.max(0.0) * (1.0 - easing);
        let slowest = (wanted - spared).min(if grows.is_light {
            light(span.slowest)
        } else {
            most(span.slowest, grows.by_force)
        });
        self.trim.is_frozen |= slowest < wanted.max(0.0) * 0.98;
        // With less wind than before, in a shelter or an easier gear, the most is where what he had began.
        let (slope, wind) = parts(&had.asked, mass);
        let begins = (-slope.min(0.0) / wind.max(1e-3)).sqrt();
        let begins = |span: Span| begins.min(span.fastest).max(span.slowest);
        let steepest = self.config.max_grade.0.into();
        let within = |span: Span| {
            let bounds = Bounds {
                slowest,
                fastest: most(span.fastest, grows.by_wind),
                // No less wind than there was: made of slope, what he has would be more than he had as soon as
                // the wheel is slower. And a light load is told without any more of it, for it is to be light
                // also if the wheel turns out to be faster than was thought.
                least_wind: self.asked.wind_resistance.min(whole.wind_resistance),
                has_more_wind: !grows.is_light,
                steepest,
            };
            let mut road = span.shape(whole, bounds, mass);
            // The wind that he has already may be too much; and in between it is a little more.
            for speed in [span.fastest, span.runs, begins(span)] {
                let most = most(speed, grows.by_wind);
                // The same road can come out a step apart.
                if force(&road, speed, mass) > most + a_step(mass) {
                    road = told(&road, speed, most, steepest, mass);
                }
            }
            road
        };
        // A wheel that may be faster gets less wind, but where he has more than enough of it already there is
        // room for more slope, and that he would have at the speed of now. So what is known of its weight only
        // takes from the order that there would be without: first what this ride has shown takes from the one with
        // nothing known, then what is remembered of others from that one, for it may be of another wheel. What is no
        // more at two speeds is no more in between, and the second is as fast as the wheel is taken to be at most.
        let mut reckoned = span.arrives;
        let mut road = within(Span {
            fastest: reckoned,
            ..span
        });
        for fastest in [span.shown, span.fastest] {
            if fastest <= reckoned {
                continue;
            }
            let without = core::mem::replace(&mut road, within(Span { fastest, ..span }));
            for speed in [span.runs, FASTEST.max(fastest)] {
                let most = balance(&without, speed, mass);
                // Nor for a step of the wind, which is told in hundredths.
                let steps = a_step(mass) + 0.005 * speed.powi(2);
                if balance(&road, speed, mass) > most + steps {
                    road = told(&road, speed, most, steepest, mass);
                }
            }
            reckoned = fastest;
        }
        let risen = [span.slowest, begins(span), span.runs, span.fastest]
            .map(|speed| (force(&road, speed, mass) - had.force(speed)) * speed.max(SLOW));
        self.rise.spend(risen.into_iter().fold(0.0, f64::max));
        self.asked = road;
        road
    }

    /// Between which speeds the trainer's wheel is when it gets what is worked out now.
    fn span(&self, cadence: Option<Rpm>, had: &Had, now: Instant) -> Span {
        let told = self.wheel.believed(now);
        // If nobody tells of the legs the trainer may of its wheel, or his power.
        let legs = cadence.map(|rpm| self.wheel_speed(rpm));
        let by_power = self.wheel.reckoned().map_or(0.0, |wheel| wheel.least);
        let legs = legs.or(told).unwrap_or(by_power);
        let runs = self.wheel_that_runs(now).max(legs);
        let is_known = self.development.is_known();
        let late = if is_known { 0 } else { LATE_MS };
        let by_wheel = self.wheel.turns_on(late, now);
        // Once the gear is known the cadence tells at once how fast a wheel is that he drives again. Until then only
        // speeds of this drive do. As long as there are none he may have it at a usual cadence by now: the first one
        // that is told after a rest counts the rest as well.
        let drives_anew =
            by_wheel.is_some() && !is_known && !self.wheel.is_one_drive(&self.legs, late, now);
        let by_wheel = by_wheel.filter(|_| !drives_anew);
        let usual = Rpm(if drives_anew { START_CADENCE } else { 0.0 } as f32);
        let changes = by_wheel.unwrap_or_else(|| {
            let turns = self.legs.go_on(now);
            self.wheel_speed(Rpm(turns as f32))
        });
        // Where nothing holds him yet a light wheel is much faster within a second, and what an order brings is
        // more by then. So one that has shown to be light is reckoned on until the next order, and not only until
        // this one is there: by what he may give, and to how fast he may turn, for it may be lighter than it has shown.
        // Neither is sure. But this is all that is made of the weight: the more it may gain, the less is asked for at
        // its speed and above, so no order is ever larger for it than without. What earlier rides have shown of the
        // wheel is reckoned apart from what this one has: it may be of another.
        let gains = |flywheel: Option<f64>| {
            let Some(flywheel) = flywheel else {
                return 0.0;
            };
            let watts = self.legs.may_give(now);
            let force = |speed: f64| had.force(speed);
            let by_energy = self.wheel.can_gain(runs, watts, force, flywheel, now);
            let turns = self.legs.may_turn(Rpm(START_CADENCE as f32), now);
            by_energy.max(self.wheel_speed(turns) - runs)
        };
        let by_legs = self.development.unsure();
        let after = |gains: f64| {
            let soon = (runs + gains).max(self.wheel_speed(usual));
            let fastest = if by_wheel.is_some() {
                runs * SURELY + gains
            } else if self.wheel.knows().is_some() {
                soon * by_legs
            } else {
                soon * by_legs.max(HARDLY)
            };
            fastest.max(self.wheel.knows().unwrap_or(0.0))
        };
        // Beside a cadence also one that is not believed: it may be that of an easier gear than is thought.
        // But no legs turn a wheel that stands.
        let slower = self.wheel.told_now(now).filter(|told| *told > 0.0);
        let slower = slower.filter(|_| cadence.is_some());
        let slowest = legs.min(slower.unwrap_or(legs));
        let by_ride = gains(self.flywheel.lighter()).max(changes);
        let as_remembered = gains(self.flywheel.lighter_as_remembered());
        Span {
            slowest,
            slower: (slowest / SURELY + changes.min(0.0)).max(0.0),
            runs,
            arrives: after(changes.max(0.0)),
            shown: after(by_ride),
            fastest: after(as_remembered.max(by_ride)),
        }
    }

    /// The trainer has taken the last road.
    pub fn road_taken(&mut self) {
        self.taken = self.asked;
        self.rise.is_answered();
    }

    /// It has not, or nobody knows: the load rises on from the lighter of the two, at the speed of
    /// the wheel. At that of legs that lag behind it both may be nothing.
    pub fn road_lost(&mut self) {
        let legs = self.legs.cadence(self.at);
        let legs = legs.map_or(0.0, |rpm| self.wheel_speed(rpm));
        let speed = self.wheel_that_runs(self.at).max(legs);
        if self.force_at(&self.taken, speed) < self.force_at(&self.asked, speed) {
            self.asked = self.taken;
        }
        self.rise.is_answered();
    }

    // ---- What there is to tell -----------------------------------------------------

    /// The gear and all about it.
    #[must_use]
    pub fn status(&self) -> GearStatus {
        let is_manual = self.mode == ShiftMode::Manual;
        GearStatus {
            gear: self.gear,
            place: self
                .gears
                .position(self.gear)
                .map(|position| (position + 1, self.gears.all().len())),
            mode: self.mode,
            chainrings: self.gears.chainrings(),
            can_shift_up: self.next(self.gear, true).is_some(),
            can_shift_down: self.next(self.gear, false).is_some(),
            can_shift_front_up: is_manual && self.gears.front(self.gear, true).is_some(),
            can_shift_front_down: is_manual && self.gears.front(self.gear, false).is_some(),
            is_beyond_trainer: self.is_beyond_trainer,
        }
    }

    /// Why the gear changed since the last call, once for each time.
    pub fn take_shifts(&mut self) -> Vec<ShiftReason> {
        core::mem::take(&mut self.shifts)
    }

    /// The last comparison of trainer and power meter, once.
    pub fn take_trim_reading(&mut self) -> Option<TrimReading> {
        self.trim.reading.take()
    }

    /// Metres the trainer's wheel goes in a turn of the cranks, as far as is known.
    #[must_use]
    pub fn development(&self) -> f64 {
        self.development.metres()
    }

    /// The most that the trainer's flywheel can weigh, in kg, by what this ride has shown; none if it has shown
    /// nothing.
    #[must_use]
    pub fn flywheel_at_most(&self) -> Option<f64> {
        self.flywheel.at_most()
    }

    /// What the forces of the road are multiplied by for this trainer.
    #[must_use]
    pub fn trim(&self) -> f64 {
        self.trim.factor()
    }

    // ---- Inside --------------------------------------------------------------------

    fn scale(&self) -> Scale {
        Scale {
            speed: self.gear.ratio() * self.config.circumference / self.development.metres(),
            trim: self.trim.factor(),
        }
    }

    fn had(&self, is_pending: bool) -> Had {
        Had {
            asked: self.asked,
            under_way: is_pending.then_some((self.taken, self.rise)),
            eased_to: 1.0,
            mass: self.trainer.mass,
        }
    }

    fn force_at(&self, road: &SimulationParameters, speed: f64) -> f64 {
        force(road, speed, self.trainer.mass)
    }

    fn wheel_speed(&self, cadence: Rpm) -> f64 {
        f64::from(cadence.0) / 60.0 * self.development.metres()
    }

    /// Legs that turn evenly and push drive the wheel, and as it has one gear their cadence tells
    /// how fast it is. That is remembered for when they no longer do; the trainer may never say.
    fn look_at_the_wheel(&mut self, cadence: Option<Rpm>, now: Instant) {
        let Some(speed) = cadence.map(|rpm| self.wheel_speed(rpm)) else {
            return;
        };
        let is_told = self
            .wheel
            .told(now)
            .is_some_and(|told| self.wheel.stands_the_test(told));
        // With a few watts they may as well turn along while it runs ahead of them.
        let keep_up = self
            .wheel
            .speed(now)
            .is_none_or(|runs| speed >= runs * DRIVEN);
        let gives = self.legs.power(now).is_some_and(|watts| watts.0 > 0);
        let drive = self.legs.have_pushed(now) || (keep_up && gives);
        let is_known = self.legs.are_steady(now)
            || (self.legs.have_pushed(now)
                && self.legs.cadence_now(now).is_some()
                && !self.legs.are_slowing(now));
        if drive && is_known && !is_told && self.wheel.can_have(speed) {
            self.wheel.is_driven_at(speed, now);
        }
    }

    /// How fast the wheel is while the legs do not drive it. Where nothing tells, it is taken to
    /// run as at a usual cadence.
    fn wheel_that_runs(&self, now: Instant) -> f64 {
        let usual = || self.wheel_speed(Rpm(START_CADENCE as f32));
        self.wheel.speed(now).unwrap_or_else(usual)
    }

    /// The share of the load that is asked for at this cadence. Without a known one
    /// the load is as it is: whether the cranks turn is known otherwise.
    fn easing(&self, cadence: Option<Rpm>) -> f64 {
        let share = cadence.map_or(1.0, |rpm| {
            f64::from(rpm.0) / f64::from(self.config.low_cadence.0)
        });
        share.clamp(0.0, 1.0).powi(2)
    }

    /// The gear in which a rider sets off on this slope: the one for a usual
    /// cadence at the speed that a moderate power gives there.
    fn gear_to_start(&self, load: RoadLoad) -> Gear {
        let mut bike = VirtualBike::new(load.sheltered(&self.riding));
        let power = Watts::rounded(self.riding.mass * START_POWER);
        bike.advance(power, load.gradient, core::time::Duration::from_secs(300));
        let turns = START_CADENCE / 60.0;
        self.gears
            .nearest(f64::from(bike.speed().0) / turns / self.config.circumference)
    }
}
