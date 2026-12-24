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
//! start, and while the trainer is gone.

mod automatic;
mod cassette;
mod measured;
mod road;
pub mod sim;
#[cfg(test)]
mod tests;

use crate::codec::ftms::SimulationParameters;
use crate::model::Gearing;
use crate::physics::{RidingParameters, VirtualBike};
use crate::units::{GradePercent, Instant, MetresPerSecond, Rpm, Watts};

use automatic::{Automatic, Circumstances, Way};
use measured::{Development, Trim};
use road::{Scale, force, told};

pub use automatic::Eagerness;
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
    /// The gears of that sequence are shifted by themselves, by cadence. A shift of the
    /// rider is obeyed, and after a while it goes on from there.
    Automatic,
}

/// How virtual gears behave.
#[derive(Debug, Clone, PartialEq)]
pub struct GearsConfig {
    /// The chainrings and sprockets of the bicycle. Default 50/34 and 11-34, 11-speed.
    pub gearing: Gearing,
    /// Circumference of its wheels, in metres. Default 2.136, 700 × 28C.
    pub circumference: f64,
    /// The mode a ride begins in. Default synchro.
    pub mode: ShiftMode,
    /// The cadence that automatic shifting aims for. Default 85 rpm.
    pub cadence: Rpm,
    /// How soon it shifts. Default normal.
    pub eagerness: Eagerness,
    /// Metres the trainer's wheel goes in a turn of the cranks, until it has been
    /// measured. Default 7.5: 50 × 14 and 2.1 m, as measured on a KICKR CORE 2 with
    /// a Zwift Cog.
    pub development: f64,
    /// Mass the trainer assumes, in kg; FTMS neither says nor sets it. Default 80, an
    /// assumption that the trim corrects.
    pub trainer_mass: f64,
    /// Mass of its flywheel as felt at the speed of its wheel, in kg, while it simulates a
    /// road. Speeding up the legs takes power for it, which the trim must not take for a
    /// load. Of one trainer: fitted to the first two rides with gears on a KICKR CORE 2 with
    /// a Zwift Cog (2026-12-24; 56 to 69 kg), where ERG mode had shown 24 to 27. Default 62.
    pub flywheel: f64,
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
            cadence: Rpm(85.0),
            eagerness: Eagerness::default(),
            development: 7.5,
            trainer_mass: 80.0,
            flywheel: 62.0,
            max_grade: GradePercent(16.0),
            min_grade: GradePercent(-20.0),
            rise_at_once: 60.0,
            rise: 60.0,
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
    /// Automatic shifting.
    Automatic,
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
    /// The gradient to be felt.
    pub grade: GradePercent,
    /// That of the next few seconds of road, if it is known.
    pub ahead: Option<GradePercent>,
    /// Whether the load must be light: the cranks do not turn, or nobody knows, or
    /// the trainer is gone.
    pub is_light: bool,
    /// The trainer has not answered to the last road yet: the load does not rise.
    pub is_pending: bool,
}

/// How long a reading counts.
const LIFETIME_MS: u64 = 4000;
/// After a stall in the calls, time that counts towards a rise at most.
const LONGEST_STEP_MS: u64 = 2000;
/// A rider this much slower than a moment ago slows down: the load does not rise.
const SLOWING: f32 = 4.0;
/// That moment.
const RECENT_MS: u64 = 3000;
/// The speed of the trainer's wheel below which a power says nothing about a force, in
/// m/s: 48 rpm on a KICKR CORE 2 with a Zwift Cog.
const SLOW: f64 = 6.0;
/// The bicycle stands, more or less.
const STANDING: MetresPerSecond = MetresPerSecond(2.0);
/// Power with which a rider is assumed to set off, in W for each kg that moves.
const START_POWER: f64 = 1.8;

/// The gears of a ride, and the road they make of the one that is ridden.
#[derive(Debug, Clone)]
pub struct VirtualGears {
    config: GearsConfig,
    riding: RidingParameters,
    gears: Gears,
    gear: Gear,
    mode: ShiftMode,
    automatic: Automatic,
    /// The gear is one that the rider chose, or rode in before: it stays when the
    /// bicycle sets off.
    is_chosen: bool,
    development: Development,
    trim: Trim,
    /// Cadence of the last seconds, the latest last.
    cadence: Vec<(Rpm, Instant)>,
    power: Option<(Watts, Instant)>,
    /// The road last asked for, and the last one the trainer is known to have taken.
    asked: SimulationParameters,
    taken: SimulationParameters,
    /// Watts by which the load may rise now.
    allowance: f64,
    /// Share of the load that shifts to easier gears since the last road leave; 1 without
    /// one.
    eased_to: f64,
    at: Instant,
    is_beyond_trainer: bool,
    /// Gear changes nobody has asked about yet.
    shifts: Vec<ShiftReason>,
}

impl VirtualGears {
    /// The gears of a bicycle with these properties; the rider's mass included.
    #[must_use]
    pub fn new(config: GearsConfig, riding: RidingParameters, now: Instant) -> Self {
        let gears = Gears::new(&config.gearing);
        let mut made = Self {
            gear: gears.all()[0],
            mode: config.mode,
            automatic: Automatic::new(config.cadence, config.eagerness),
            is_chosen: false,
            development: Development::new(config.development),
            trim: Trim::new(config.flywheel),
            cadence: Vec::new(),
            power: None,
            asked: SimulationParameters::default(),
            taken: SimulationParameters::default(),
            allowance: 0.0,
            eased_to: 1.0,
            at: now,
            is_beyond_trainer: false,
            shifts: Vec::new(),
            gears,
            riding,
            config,
        };
        made.gear = made.gear_to_start(GradePercent(0.0));
        made
    }

    // ---- What is measured ----------------------------------------------------------

    /// The power that counts for the ride. `is_stand_in`: of another meter while the
    /// chosen one is lost; nothing is learned from that.
    pub fn power(&mut self, watts: Watts, is_stand_in: bool, at: Instant) {
        self.power = Some((watts, at));
        self.automatic.power(watts, at);
        if is_stand_in {
            return;
        }
        let cadence = self.cadence_at(at);
        let speed = cadence.map(|rpm| self.wheel_speed(rpm));
        let expected = speed.map(|speed| (speed, self.force_at(&self.asked, speed) * speed));
        self.trim.power(watts, cadence, expected, at);
    }

    /// The cadence that counts for the ride.
    pub fn cadence(&mut self, rpm: Rpm, at: Instant) {
        self.cadence.push((rpm, at));
        self.cadence
            .retain(|&(_, taken)| at.millis_since(taken) <= RECENT_MS);
    }

    /// The speed the trainer reports: that of its wheel.
    pub fn trainer_speed(&mut self, speed: MetresPerSecond, at: Instant) {
        if !self.is_slowing() && !self.is_speeding_up() {
            let cadence = self.cadence_at(at);
            self.development.speed(speed, cadence);
        }
    }

    // ---- What the rider asks for ---------------------------------------------------

    /// Shifts by so many gears, up if positive: through the sequence, or in manual mode
    /// through the sprockets. False if there is none further on.
    pub fn shift(&mut self, by: i8, now: Instant) -> bool {
        let mut gear = self.gear;
        for _ in 0..by.unsigned_abs() {
            gear = self.next(gear, by > 0).unwrap_or(gear);
        }
        self.shift_by_hand(gear, now)
    }

    /// Goes to the next larger chainring, or to the next smaller one if `by` is
    /// negative, the sprocket staying. False if there is none.
    pub fn shift_front(&mut self, by: i8, now: Instant) -> bool {
        self.gears
            .front(self.gear, by > 0)
            .is_some_and(|gear| self.shift_by_hand(gear, now))
    }

    fn shift_by_hand(&mut self, gear: Gear, now: Instant) -> bool {
        let is_done = self.go_to(gear, ShiftReason::Rider, now);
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

    /// Puts it in the gear of an earlier part of the ride, if there is such a gear.
    pub fn restore(&mut self, gear: Gear, mode: ShiftMode) {
        self.mode = mode;
        if self.gears.has(gear) {
            self.gear = gear;
            self.is_chosen = true;
        }
    }

    /// The next gear, harder or easier, in the mode of now.
    fn next(&self, gear: Gear, is_up: bool) -> Option<Gear> {
        match self.mode {
            ShiftMode::Manual => self.gears.rear(gear, is_up),
            ShiftMode::Synchro | ShiftMode::Automatic => self.gears.next(gear, is_up),
        }
    }

    fn go_to(&mut self, gear: Gear, reason: ShiftReason, now: Instant) -> bool {
        if gear == self.gear {
            return false;
        }
        let ratio = self.gear.ratio() / gear.ratio();
        self.gear = gear;
        self.eased_to *= (1.0 / ratio).min(1.0);
        // At a start nothing turns yet that would slow down.
        if reason != ShiftReason::Start {
            self.automatic
                .shifted(ratio, reason == ShiftReason::Rider, now);
        }
        self.shifts.push(reason);
        true
    }

    // ---- What the trainer is told --------------------------------------------------

    /// The bicycle sets off, or goes on after a pause, at `speed`.
    pub fn begin(&mut self, grade: GradePercent, speed: MetresPerSecond, now: Instant) {
        self.at = now;
        self.allowance = 0.0;
        // Only automatic shifting looks for the gear again after a stop; else it is up to
        // the rider, once there is a gear at all.
        if speed < STANDING && !self.is_chosen {
            self.go_to(self.gear_to_start(grade), ShiftReason::Start, now);
        }
        self.is_chosen = self.mode != ShiftMode::Automatic;
    }

    /// The road to tell the trainer now, for the gradient that is to be felt. Shifts
    /// first, if that is due.
    pub fn road(&mut self, riding: Riding, now: Instant) -> SimulationParameters {
        let passed = now.millis_since(self.at).min(LONGEST_STEP_MS);
        self.at = now;
        self.trim.advance(passed);
        let cadence = self.cadence_at(now);
        if self.mode == ShiftMode::Automatic {
            self.shift_by_itself(&riding, cadence, now);
        }

        let (full, is_beyond) = self.scale().road(&self.riding, riding.grade, &self.config);
        self.is_beyond_trainer = is_beyond && !riding.is_light;
        self.trim.is_frozen = riding.is_light || is_beyond;

        let speed = cadence.map_or(0.0, |rpm| self.wheel_speed(rpm));
        // A power, as a force: at low speed not more than at a moderate one.
        let as_force = |watts: f64| watts / speed.max(SLOW);
        let wanted = self.force_at(&full, speed);
        // A shift down is felt as one even while the load still grows towards that of the
        // gears before: it takes its share off now, and the growth begins again from there.
        let eased_to = core::mem::replace(&mut self.eased_to, 1.0);
        let felt = self.force_at(&self.asked, speed) * eased_to;
        if !riding.is_pending {
            let earned = self.config.rise * passed as f64 / 1000.0;
            self.allowance = (self.allowance + earned).min(self.config.rise_at_once);
        }
        if eased_to < 1.0 {
            self.allowance = 0.0;
        }
        let force = if riding.is_light {
            self.allowance = 0.0;
            wanted.min(as_force(self.config.start_power))
        } else {
            let rise = if riding.is_pending || self.is_slowing() {
                0.0
            } else {
                as_force(self.allowance)
            };
            let force = (wanted * self.easing(cadence)).min(felt + rise);
            self.trim.is_frozen |= force < wanted * 0.98;
            force
        };
        self.asked = told(&full, speed, force, self.config.trainer_mass);
        let risen = self.force_at(&self.asked, speed) - felt;
        self.allowance = (self.allowance - risen.max(0.0) * speed.max(SLOW)).max(0.0);
        self.asked
    }

    /// The trainer has taken the last road.
    pub fn road_taken(&mut self) {
        self.taken = self.asked;
    }

    /// It has not, or nobody knows: the load rises on from the lighter of the two.
    pub fn road_lost(&mut self) {
        let speed = self
            .cadence_at(self.at)
            .map_or(0.0, |rpm| self.wheel_speed(rpm));
        if self.force_at(&self.taken, speed) < self.force_at(&self.asked, speed) {
            self.asked = self.taken;
        }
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
        force(road, speed, self.config.trainer_mass)
    }

    fn wheel_speed(&self, cadence: Rpm) -> f64 {
        f64::from(cadence.0) / 60.0 * self.development.metres()
    }

    fn cadence_at(&self, now: Instant) -> Option<Rpm> {
        self.cadence
            .last()
            .filter(|(rpm, at)| now.millis_since(*at) <= LIFETIME_MS && rpm.0.is_finite())
            .map(|&(rpm, _)| rpm)
    }

    /// Change of the cadence from its highest and its lowest in the last seconds.
    fn change(&self) -> (f32, f32) {
        let Some(&(latest, _)) = self.cadence.last() else {
            return (0.0, 0.0);
        };
        self.cadence
            .iter()
            .fold((0.0, 0.0), |(down, up), &(rpm, _)| {
                let change = latest.0 - rpm.0;
                (change.min(down), change.max(up))
            })
    }

    fn is_slowing(&self) -> bool {
        self.change().0 <= -SLOWING
    }

    fn is_speeding_up(&self) -> bool {
        self.change().1 >= SLOWING
    }

    /// The share of the load that is asked for at this cadence. Without a known one
    /// the load is as it is: whether the cranks turn is known otherwise.
    fn easing(&self, cadence: Option<Rpm>) -> f64 {
        let share = cadence.map_or(1.0, |rpm| {
            f64::from(rpm.0) / f64::from(self.config.low_cadence.0)
        });
        share.clamp(0.0, 1.0).powi(2)
    }

    fn shift_by_itself(&mut self, riding: &Riding, cadence: Option<Rpm>, now: Instant) {
        let makes_power = self
            .power
            .is_some_and(|(watts, at)| watts.0 > 0 && now.millis_since(at) <= LIFETIME_MS);
        let (up, down) = (self.next(self.gear, true), self.next(self.gear, false));
        let step = |other: Option<Gear>| Some((other?.ratio() / self.gear.ratio()).ln().abs());
        let way = self.automatic.decide(
            &Circumstances {
                cadence: cadence.filter(|_| makes_power && !riding.is_light),
                is_slowing: self.is_slowing(),
                is_speeding_up: self.is_speeding_up(),
                grade: riding.grade,
                ahead: riding.ahead,
                // A harder gear would be no harder.
                step_up: step(up).filter(|_| !self.is_beyond_trainer),
                step_down: step(down),
            },
            now,
        );
        let gear = match way {
            Some(Way::Up) => up,
            Some(Way::Down) => down,
            None => None,
        };
        if let Some(gear) = gear {
            self.go_to(gear, ShiftReason::Automatic, now);
        }
    }

    /// The gear in which a rider sets off on this slope: the one for the cadence he
    /// likes at the speed that a moderate power gives there.
    fn gear_to_start(&self, grade: GradePercent) -> Gear {
        let mut bike = VirtualBike::new(self.riding);
        let power = Watts::rounded(self.riding.mass * START_POWER);
        bike.advance(power, grade, core::time::Duration::from_secs(300));
        let turns = f64::from(self.config.cadence.0.max(1.0)) / 60.0;
        self.gears
            .nearest(f64::from(bike.speed().0) / turns / self.config.circumference)
    }
}
