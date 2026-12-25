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
//! `d`, from the speed the trainer reports and the cadence; and how the force the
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
//! while the legs rest is met under it, too.

mod cassette;
mod measured;
mod road;
pub mod sim;
#[cfg(test)]
mod tests;

use crate::codec::ftms::SimulationParameters;
use crate::model::Gearing;
use crate::physics::{RidingParameters, VirtualBike, air_left};
use crate::rise::{A_SECOND, AT_ONCE, Air, Legs, Rise, Wheel, as_force, drives};
use crate::road_load::RoadLoad;
use crate::trainer::TrainerFigures;
use crate::units::{GradePercent, Instant, MetresPerSecond, Rpm, Watts};

use measured::{Development, Trim};
use road::{Scale, a_step, force, told};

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
    /// Metres the trainer's wheel goes in a turn of the cranks, until it has been
    /// measured. Default 7.5: 50 × 14 and 2.1 m, as measured on a KICKR CORE 2 with
    /// a Zwift Cog.
    pub development: f64,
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
            development: 7.5,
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

/// After a stall in the calls, time that counts towards a rise at most.
const LONGEST_STEP_MS: u64 = 2000;
/// The cranks drive the trainer's wheel as long as they are this fast for its speed. Slower,
/// the wheel runs on by itself.
const DRIVEN: f64 = 0.9;
/// The bicycle stands, more or less.
const STANDING: MetresPerSecond = MetresPerSecond(2.0);
/// Power with which a rider is assumed to set off, in W for each kg that moves.
const START_POWER: f64 = 1.8;
/// And the cadence.
const START_CADENCE: f64 = 85.0;

/// The wind in a road, in the unit of the account of the air.
struct Wind {
    /// What the gear and the shelter ask for.
    wanted: f64,
    /// The force of one unit at 1 m/s; it goes with the square of the speed.
    whole: f64,
    /// What the trainer had been given of it.
    before: f64,
    /// By how much more it was given where the cranks do not drive the wheel, as `whole`.
    more: f64,
    is_driven: bool,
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
    /// The road last asked for, and the last one the trainer is known to have taken.
    asked: SimulationParameters,
    taken: SimulationParameters,
    rise: Rise,
    /// The wind of the road last asked for: the share that a shelter leaves, times the cube of
    /// the gear's ratio.
    air: Air,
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
            development: Development::new(config.development),
            trim: Trim::new(trainer.flywheel),
            legs: Legs::default(),
            wheel: Wheel::new(trainer),
            trainer,
            asked: SimulationParameters::default(),
            taken: SimulationParameters::default(),
            rise: Rise::new(config.rise_at_once, config.rise),
            air: Air::default(),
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
    /// chosen: whether the legs push at all.
    pub fn effort(&mut self, watts: Watts, at: Instant) {
        self.legs.push(watts, at);
    }

    /// The cadence that counts for the ride.
    pub fn cadence(&mut self, rpm: Rpm, at: Instant) {
        self.legs.turn(rpm, at);
    }

    /// The speed the trainer reports: that of its wheel. The real gear is learned from it, but not
    /// in a pause (`is_ridden`), nor while the freewheel runs ahead of the legs.
    pub fn trainer_speed(&mut self, speed: MetresPerSecond, at: Instant, is_ridden: bool) {
        self.wheel.turn(speed, at);
        // A speed that contradicts the power says nothing about the real gear either.
        let can_be = self.wheel.can_have(speed.0.into());
        let force = self.force_at(&self.asked, speed.0.into());
        let road = force.max(self.trainer.least_force) * f64::from(speed.0);
        let power = self.legs.power(at);
        let drive = is_ridden && power.is_none_or(|watts| drives(watts, road));
        if can_be && drive && !self.legs.are_slowing(at) && !self.legs.are_speeding_up(at) {
            let cadence = self.legs.cadence(at);
            self.development.speed(speed, cadence);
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
        self.air.let_go();
        self.rise.forfeit();
    }

    /// Nobody rides, and the wheel runs on against what it was told last: how fast it is has to be
    /// known when it goes on.
    pub fn roll_on(&mut self, now: Instant) {
        let (has, mass) = (self.asked, self.trainer.mass);
        let power = self.legs.power(now);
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

    /// The road to tell the trainer now, for the one that is to be felt.
    pub fn road(&mut self, riding: Riding, now: Instant) -> SimulationParameters {
        let passed = now.millis_since(self.at).min(LONGEST_STEP_MS);
        self.at = now;
        self.trim.advance(passed);
        let cadence = self.legs.cadence(now);
        // With the road that it has had until now.
        self.roll_on(now);

        let (mut full, is_beyond) = self.scale().road(
            &riding.load.sheltered(&self.riding),
            riding.load.gradient,
            &self.config,
            self.trainer.mass,
        );
        self.is_beyond_trainer = is_beyond && !riding.is_light;
        self.trim.is_frozen = riding.is_light || is_beyond;

        let speed = cadence.map_or(0.0, |rpm| self.wheel_speed(rpm));
        // A shift down is felt as one even while the load still grows towards that of the
        // gears before: it takes its share off now, and the growth begins again from there.
        let eased_to = core::mem::replace(&mut self.eased_to, 1.0);
        if !riding.is_pending {
            self.rise.earn(passed);
        }
        if eased_to < 1.0 || riding.is_light {
            self.rise.forfeit();
        }
        let may_rise = !riding.is_pending && !self.legs.are_slowing(now);
        let wind = self.limit_wind(&mut full, &riding, may_rise, cadence, now);
        let wanted = self.force_at(&full, speed);
        let felt = self.force_at(&self.asked, speed) * eased_to + wind.more * speed * speed;
        let easing = self.easing(cadence);
        let force = if riding.is_light {
            wanted.min(as_force(self.config.start_power, speed))
        } else {
            let rise = if may_rise {
                self.rise.force(speed)
            } else {
                0.0
            };
            let force = (wanted * easing).min(felt + rise);
            self.trim.is_frozen |= force < wanted * 0.98;
            force
        };
        if wind.is_driven {
            // All of the wind is told, and what the bound leaves out is taken off the slope. Of
            // wind that is new that much was not given: should the legs rest now, it is owed.
            // What slow legs are spared is not: that is theirs at any time.
            let left_out = (wanted * easing - force).max(0.0) / easing.max(0.1);
            let left_out = left_out / (wind.whole * speed * speed).max(1e-9);
            self.air.give((wind.wanted - left_out).max(wind.before));
        }
        let had = self.asked;
        self.asked = told(&full, speed, force, self.trainer.mass);
        let (speed, felt) = if wind.is_driven && !riding.is_light {
            (speed, felt)
        } else {
            // Whether they rest, turn more slowly than the wheel, or nobody tells: the freewheel
            // has let the legs go. At their next push they meet the road at the wheel's speed and
            // not at their own, so the bound has to hold there as well. If it is not known at all
            // it is taken to run as at a usual cadence, unless nobody rides.
            let untold = if riding.is_light { 0.0 } else { START_CADENCE };
            let untold = self.wheel_speed(Rpm(untold as f32));
            let wheel = self.wheel.speed(now).unwrap_or(untold).max(speed);
            let felt = self.force_at(&had, wheel) * eased_to + wind.more * wheel * wheel;
            let most = if riding.is_light {
                let light = as_force(self.config.start_power, wheel);
                light.max(self.force_at(&had, wheel))
            } else if may_rise {
                felt + self.rise.force(wheel)
            } else {
                felt
            };
            // The same road can come out a step apart.
            if self.force_at(&self.asked, wheel) > most + a_step(self.trainer.mass) {
                self.asked = told(&self.asked, wheel, most, self.trainer.mass);
            }
            (wheel, felt)
        };
        let risen = self.force_at(&self.asked, speed) - felt;
        self.rise.spend(risen, speed);
        self.asked
    }

    /// Leaves out of the road the wind that the trainer is not to be given yet. As long as the
    /// cranks drive its wheel that is none: their cadence tells the speed, and the force is
    /// bounded there. Else the legs would meet at their next turn what came meanwhile, a wheel
    /// that was lost or a shift: while they rest there is no more wind than before, and while
    /// they turn, unknown or too slow, more comes as fast as a load may rise at the speed the
    /// trainer tells.
    fn limit_wind(
        &mut self,
        full: &mut SimulationParameters,
        riding: &Riding,
        may_rise: bool,
        cadence: Option<Rpm>,
        now: Instant,
    ) -> Wind {
        let wanted = self.gear.ratio().powi(3) * air_left(riding.load.shelter());
        let whole = 0.5 * f64::from(full.wind_resistance) / wanted.max(1e-9);
        let before = self.air.hold(wanted);
        let legs = cadence
            .map(|rpm| self.wheel_speed(rpm))
            .filter(|speed| *speed > 0.0);
        let wheel = self.wheel.told(now);
        let rests = self.legs.are_resting(now);
        // A sensor's first cadence after a stop can be a few rpm. Where nobody tells how fast the
        // wheel is, only legs that turn as one rides are taken to drive it.
        let ride = cadence.is_some_and(|rpm| rpm.0 >= self.config.low_cadence.0);
        let drive = |legs| wheel.map_or(ride, |wheel| legs >= wheel * DRIVEN);
        let is_driven = !rests && legs.is_some_and(drive);
        let mut wind = Wind {
            wanted,
            whole,
            before,
            more: 0.0,
            is_driven,
        };
        if is_driven {
            return wind;
        }
        let given = if self.wheel.stands(now) {
            // Where the wheel stands there is no wind.
            self.air.give(wanted)
        } else if rests || !may_rise {
            before
        } else {
            // Where nothing tells, it is taken to run as at a usual cadence.
            let usual = self.wheel_speed(Rpm(START_CADENCE as f32));
            let speed = self.wheel.speed(now).unwrap_or(usual);
            let force = whole * wanted * speed * speed;
            self.air.grow(wanted, force, speed, &mut self.rise)
        };
        if given < wanted {
            full.wind_resistance = (f64::from(full.wind_resistance) * given / wanted) as f32;
        }
        wind.more = whole * (given - before);
        wind
    }

    /// The trainer has taken the last road.
    pub fn road_taken(&mut self) {
        self.taken = self.asked;
        self.air.was_taken();
    }

    /// It has not, or nobody knows: the load rises on from the lighter of the two.
    pub fn road_lost(&mut self) {
        let speed = self
            .legs
            .cadence(self.at)
            .map_or(0.0, |rpm| self.wheel_speed(rpm));
        if self.force_at(&self.taken, speed) < self.force_at(&self.asked, speed) {
            self.asked = self.taken;
        }
        self.air.was_lost();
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

    fn force_at(&self, road: &SimulationParameters, speed: f64) -> f64 {
        force(road, speed, self.trainer.mass)
    }

    fn wheel_speed(&self, cadence: Rpm) -> f64 {
        f64::from(cadence.0) / 60.0 * self.development.metres()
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
