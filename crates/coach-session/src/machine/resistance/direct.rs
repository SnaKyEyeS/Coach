//! A slope or a level of the brake, passed on without a controller: the power is
//! what the rider makes of it.
//!
//! # Safety of the legs
//!
//! As with a power target, nothing heavy meets legs at rest. Unless something shows that the
//! cranks turn, and while the trainer is gone, no more than a level road is asked for, and no
//! more than there was: what its control puts back after an outage is therefore light. Less load
//! is given at once.
//!
//! From there the load grows, in one of two ways.
//!
//! - *The road has the road's own pace*: so many percent a second, up into a climb and out of a
//!   descent alike. At speed that is worth hundreds of watts, and it is no blow, for this is what
//!   a hill does: its force slows the wheel, as fast as it slows a bicycle, and the legs meet it
//!   as the cadence falls. Under a bound in watts a climb at speed would come up to 17 s late.
//! - *What the legs did not have comes under the bound* of [`coach_core::rise`], in watts: they
//!   rested, or the trainer had let go. Then the road has no say, for on a road nobody pauses at
//!   50 km/h, or finds a climb under his wheels that he did not ride into. That is the wind, always,
//!   and of the slope what is `owed`.
//!
//! The two share: what is owed and the wind wait for what the road takes of the watts, and the
//! road for what the wind has just risen by. They are worked out at the speed of the trainer's
//! wheel, for it is with that speed that it turns the coefficient into a force, and the legs meet
//! that force there; with real gears the cadence says nothing about it.
//!
//! What cannot be bounded here: the trainer is told a slope and a wind, no watts, and it makes the
//! force at a speed that it knows better. Between two readings of it a rider who speeds up adds
//! to his own load; so does a gear that he shifts on his bicycle.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::engine::{Engine, Phase};
use coach_core::physics::{RidingParameters, air_left};
use coach_core::rise::{Air, EASIEST_GEAR, Legs, Rise, SLOW, USUAL_SPEED, Wheel};
use coach_core::road_load::RoadLoad;
use coach_core::units::{GradePercent, Instant, MetresPerSecond, Rpm, Watts};
use coach_devices::control::{Load, ResistanceLevel};
use coach_record::journal::Setpoint;

use super::erg::{HELD_BACK_ALERT, keep};
use super::{Decision, Order, PERIOD_MS, Situation, is_sudden};
use crate::alert::Alert;
use crate::config::ResistanceConfig;
use crate::device::elapsed;
use crate::refusal::Refusal;

/// What the numbers of a [`Direct`] mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scale {
    /// Percent of gradient.
    Slope,
    /// Percent of what the brake can do.
    Level,
}

const GRAVITY: f64 = 9.806_65;

/// Longest time that one decision may account for: after a stall the load goes
/// on from where it was.
const LONGEST_STEP_MS: u64 = 2000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Told {
    /// Nothing yet, or it may have been lost.
    Unknown,
    Released,
    /// The value, and the wind resistance in the steps in which it is told.
    Value(f32, i32),
}

#[derive(Debug, Clone)]
pub(in crate::machine) struct Direct {
    scale: Scale,
    /// The rider's choice; `None` follows the course.
    wish: Option<f32>,
    config: ResistanceConfig,
    riding: RidingParameters,
    wheel: Wheel,
    legs: Legs,
    /// How far the load has grown.
    value: f32,
    /// How far it had grown when the trainer last took it.
    taken: f32,
    /// How much of the slope that is still to come is owed to legs that did not have it: they
    /// rested, or the trainer had let go. It comes under the bound, not at the road's pace.
    owed: f32,
    /// At the last decision the trainer held nothing, as far as is known: it was told a first load
    /// at best. What the road does meanwhile it does to legs without one, too.
    is_anew: bool,
    /// The share of the wind that is told, and what bounds its rise.
    air: Air,
    rise: Rise,
    earned_at: Instant,
    /// The force by which the wind has risen since the slope was last decided on.
    wind_risen: f64,
    /// The trainer has not answered to the last load yet: until it does, no more
    /// is asked for.
    is_pending: bool,
    told: Told,
    is_running: bool,
    decided_at: Instant,
    /// The last decision, also one about the wind alone.
    looked_at: Instant,
    /// The shelter of that decision.
    decided_for: f64,
    held_back_since: Option<Instant>,
}

impl Direct {
    pub(super) fn new(
        scale: Scale,
        wish: Option<f32>,
        config: ResistanceConfig,
        riding: &RidingParameters,
        now: Instant,
    ) -> Self {
        let mut direct = Self {
            scale,
            wish: None,
            config,
            riding: *riding,
            wheel: Wheel::new(config.trainer),
            legs: Legs::default(),
            value: 0.0,
            taken: 0.0,
            owed: 0.0,
            is_anew: false,
            air: Air::default(),
            rise: Rise::default(),
            earned_at: now,
            wind_risen: 0.0,
            is_pending: false,
            told: Told::Unknown,
            is_running: false,
            decided_at: now,
            looked_at: now,
            decided_for: 0.0,
            held_back_since: None,
        };
        direct.wish = wish.map(|wish| direct.limited(wish));
        direct
    }

    /// Within what may be asked for. Not `clamp`, which panics on an inverted
    /// configuration; what is not a number is flat.
    fn limited(&self, value: f32) -> f32 {
        let (low, high) = match self.scale {
            Scale::Slope => (self.config.min_gradient.0, self.config.max_gradient.0),
            Scale::Level => (0.0, 100.0),
        };
        if value.is_nan() {
            0.0
        } else {
            value.min(high).max(low)
        }
    }

    /// The road to be felt where the course has this one. A level of the brake knows no wind.
    pub(super) fn felt(&self, course: RoadLoad) -> RoadLoad {
        let shelter = match self.scale {
            Scale::Slope => course.shelter(),
            Scale::Level => 0.0,
        };
        RoadLoad::new(GradePercent(self.target(course.gradient)), shelter)
    }

    pub(super) fn trainer_speed(&mut self, speed: MetresPerSecond, at: Instant) {
        let turning = self.legs.cadence(at).map_or(0.0, |rpm| rpm.0);
        let least = f64::from(turning) / 60.0 * EASIEST_GEAR;
        self.wheel.turn(speed, least, at);
    }

    pub(super) fn effort(&mut self, watts: Watts, at: Instant) {
        let (slope, wind) = self.road_told(self.air.given());
        let least = self.config.trainer.least_force;
        let takes = |speed: f64| (slope + wind * speed * speed).max(least) * speed;
        let road = self.wheel.speed(at).map_or(0.0, takes);
        self.legs.push_against(watts, road, at);
    }

    pub(super) fn cadence(&mut self, rpm: Rpm, at: Instant) {
        self.legs.turn(rpm, at);
    }

    fn target(&self, gradient: GradePercent) -> f32 {
        self.wish
            .unwrap_or_else(|| self.limited(gradient.0 * self.config.gradient_share))
    }

    fn load(&self, value: f32, air: f64) -> Load {
        match self.scale {
            Scale::Slope => Load::Road(SimulationParameters {
                wind_speed: MetresPerSecond(0.0),
                grade: GradePercent(value),
                rolling_resistance: self.riding.rolling_resistance as f32,
                wind_resistance: self.wind_resistance(air) as f32,
            }),
            Scale::Level => Load::Level(ResistanceLevel::percent(value)),
        }
    }

    /// Drag area times density of the air, in kg/m, where this share of it is left.
    fn wind_resistance(&self, air: f64) -> f64 {
        self.riding.drag_area * air * self.riding.air_density
    }

    pub(super) fn aim(&self, road: RoadLoad) -> Load {
        self.load(self.target(road.gradient), air_left(road.shelter()))
    }

    /// Reckons the trainer's wheel on with the road that it has had until now. One that begins
    /// anew is taken to have had all of the wind that there is, for what it is told then is
    /// light, and says nothing about the time before.
    fn roll_the_wheel(&mut self, wanted: f64, now: Instant) {
        let goes_on = self.wheel.goes_on(now);
        let air = if goes_on { self.air.given() } else { wanted };
        let (slope, wind) = self.road_told(air);
        let power = self.legs.power(now);
        self.wheel
            .roll(power, |speed| slope + wind * speed * speed, now);
    }

    /// The road that is told, with this share of the wind: its force in newtons, and what comes to
    /// that with the square of the speed.
    fn road_told(&self, air: f64) -> (f64, f64) {
        let slope = f64::from(self.value) / 100.0 + self.riding.rolling_resistance;
        let slope = self.config.trainer.mass * GRAVITY * slope;
        (slope, 0.5 * self.wind_resistance(air))
    }

    /// The speed of the trainer's wheel. If nothing is known of it, it is taken for a usual one,
    /// or for that of the bicycle if that is faster: without a power the bicycle rolls to a
    /// stop.
    fn wheel_speed(&self, bicycle: MetresPerSecond, now: Instant) -> f64 {
        let speed = self.wheel.speed(now);
        speed.unwrap_or(f64::from(bicycle.0).max(USUAL_SPEED))
    }

    /// What one percent of slope is, in newtons.
    fn a_percent(&self) -> f64 {
        self.config.trainer.mass * GRAVITY / 100.0
    }

    /// Lets come what the legs do not have yet, as fast as any load may rise: what is owed to
    /// them of the slope, then the wind. The road's own pace, by which the slope has just risen
    /// by so many percent, goes first.
    fn let_come(
        &mut self,
        wanted: f64,
        risen: f32,
        is_due: bool,
        bicycle: MetresPerSecond,
        now: Instant,
    ) {
        let speed = self.wheel_speed(bicycle, now);
        self.rise
            .spend(self.a_percent() * f64::from(risen) * speed.max(SLOW));
        // The cadence falls with a harder gear, too: it counts only if the wheel is silent.
        let slows = self.wheel.is_slowing(now);
        let slows = slows.unwrap_or_else(|| self.legs.are_slowing(now));
        if !self.is_pending && is_due {
            let more = (self.rise.force(speed) / self.a_percent()).min(self.owed.into());
            self.rise.spend(more * self.a_percent() * speed.max(SLOW));
            self.value += more as f32;
            self.owed -= more as f32;
        }
        if self.is_pending || slows {
            self.air.hold(wanted);
            return;
        }
        self.wind_risen += self.grow_the_wind(wanted, speed);
    }

    /// As much more of the wind as the load may rise; by how much force that is.
    fn grow_the_wind(&mut self, wanted: f64, speed: f64) -> f64 {
        let before = self.air.hold(wanted);
        let whole = 0.5 * self.wind_resistance(1.0) * speed * speed;
        let given = self.air.grow(wanted, whole * wanted, speed, &mut self.rise);
        whole * (given - before)
    }

    /// The trainer holds nothing any more. What comes next is no more than a level road, and
    /// its wind only as far as the wheel stands.
    fn begin_anew(&mut self, target: f32, wanted: f64, now: Instant) {
        self.value = target.min(0.0);
        self.taken = self.value;
        self.owe(target);
        self.air.let_go();
        self.rise.forfeit();
        self.wind_risen = 0.0;
        // A level of the brake knows no wind, and nor does a wheel that stands.
        if self.scale == Scale::Level || self.wheel.stands(now) {
            self.air.give(wanted);
        }
    }

    /// All of the slope that is still to come is owed to the legs.
    fn owe(&mut self, target: f32) {
        self.owed = match self.scale {
            Scale::Slope => (target - self.value).max(0.0),
            // A level of the brake is no force that anybody knows: it has its own pace.
            Scale::Level => 0.0,
        };
    }

    pub(super) fn slope(&self) -> GradePercent {
        match (self.scale, self.wish) {
            (Scale::Slope, Some(wish)) => GradePercent(wish),
            _ => GradePercent(0.0),
        }
    }

    pub(super) fn setpoint(&self) -> Setpoint {
        match (self.scale, self.wish) {
            (_, None) => Setpoint::FreeRide,
            (Scale::Slope, Some(percent)) => Setpoint::Slope { percent },
            (Scale::Level, Some(percent)) => Setpoint::Level { percent },
        }
    }

    pub(super) fn restore(&mut self, setpoint: Setpoint) {
        if let (Scale::Slope, Setpoint::Slope { percent })
        | (Scale::Level, Setpoint::Level { percent }) = (self.scale, setpoint)
        {
            self.wish = Some(self.limited(percent));
        }
    }

    pub(super) fn adjust(&mut self, scale: Scale, by: f32) -> Result<(), Refusal> {
        let wish = self.wish.filter(|_| scale == self.scale);
        let wish = wish.ok_or(Refusal::NotUpToTheRider)?;
        let adjusted = self.limited(wish + by);
        self.wish = Some(adjusted);
        if (adjusted - wish).abs() > f32::EPSILON {
            Ok(())
        } else {
            Err(Refusal::AtTheLimit)
        }
    }

    /// The trainer did not take the last load: it grows on from the one before.
    pub(super) fn forget_command(&mut self) {
        self.told = Told::Unknown;
        self.value = self.value.min(self.taken);
        self.air.was_lost();
        self.is_pending = false;
    }

    /// The trainer holds again what it was told last, which was light: the load grows from now on,
    /// however long ago that was decided.
    pub(super) fn holds_again(&mut self, now: Instant) {
        self.decided_at = now;
        self.earned_at = now;
        self.rise.forfeit();
    }

    pub(super) fn command_taken(&mut self) {
        self.taken = self.value;
        self.air.was_taken();
        self.is_pending = false;
    }

    pub(super) fn decide(
        &mut self,
        engine: &Engine,
        situation: &Situation,
        force: bool,
    ) -> Decision {
        let now = situation.now;
        let road = self.felt(situation.road);
        let is_running = engine.snapshot().phase == Phase::Running;
        let passed = now.millis_since(self.decided_at);
        // A sudden wind is not made to wait. The slope then keeps its own pace.
        let is_due = force || is_running != self.is_running || passed >= PERIOD_MS;
        if !is_due && !is_sudden(road, self.decided_for, self.is_pending) {
            return Decision::NotDue;
        }
        let has_begun = is_running && !self.is_running;
        let decided_before = self.looked_at;
        self.looked_at = now;
        self.is_running = is_running;
        if is_due {
            self.decided_at = now;
        }
        let earned = now.millis_since(self.earned_at).min(LONGEST_STEP_MS);
        self.earned_at = now;
        self.decided_for = road.shelter();
        if !is_running {
            self.held_back_since = None;
            self.is_pending = false;
            // The wheel runs on, against nothing but its brake's least force: how fast it is when
            // he goes on has to be known.
            self.air.let_go();
            self.value = self.value.min(0.0);
            self.roll_the_wheel(0.0, now);
            if self.told == Told::Released {
                return Decision::Unchanged;
            }
            self.told = Told::Released;
            return Decision::Tell(Order::Release);
        }

        let target = road.gradient.0;
        let wanted = air_left(road.shelter());
        self.roll_the_wheel(wanted, now);
        let is_light = situation.is_pedalling != Some(true);
        let has_rested = self.legs.have_rested(decided_before, now);
        if situation.is_pedalling.is_none() || has_rested || self.is_anew {
            self.owe(target);
        }
        let begins = has_begun || situation.is_trainer_away;
        self.is_anew = begins || (self.is_anew && self.is_pending);
        if begins {
            self.begin_anew(target, wanted, now);
        } else if is_light || self.legs.are_resting(now) {
            // Nothing rises while they rest, and a climb is not held against them. Nor does what is
            // still under way to a trainer that is slow to answer.
            let most = if is_light { target.min(0.0) } else { target };
            self.value = self.value.min(most);
            if self.is_pending && has_rested {
                self.value = self.value.min(self.taken);
                self.air.was_lost();
            }
            self.rise.forfeit();
            self.wind_risen = 0.0;
            self.air.hold(wanted);
        } else {
            let pace = match self.scale {
                Scale::Slope => self.config.gradient_rise,
                Scale::Level => self.config.level_rise,
            };
            let seconds = if self.is_pending || !is_due {
                0.0
            } else {
                passed.min(LONGEST_STEP_MS) as f32 / 1000.0
            };
            // What the wind has risen by since the slope last did comes off it.
            let wind = if is_due {
                core::mem::take(&mut self.wind_risen)
            } else {
                0.0
            };
            let wind = (wind / self.a_percent()) as f32;
            let to_come = (target - self.value).max(0.0);
            self.owed = self.owed.min(to_come);
            let risen = (to_come - self.owed).min((pace * seconds - wind).max(0.0));
            self.value = target.min(self.value + risen);
            if !self.is_pending {
                self.rise.earn(earned);
            }
            self.let_come(wanted, risen, is_due, situation.speed, now);
        }
        let air = self.air.given();
        let is_unknown = situation.is_pedalling.is_none() && target > 0.0;
        keep(&mut self.held_back_since, is_unknown, now);

        // A tenth of a percent: finer steps cannot be felt.
        let value = (self.value * 10.0).round() / 10.0;
        let wind = (self.wind_resistance(air) * 100.0).round() as i32;
        if self.told == Told::Value(value, wind) {
            return Decision::Unchanged;
        }
        self.told = Told::Value(value, wind);
        self.is_pending = true;
        Decision::Tell(Order::Hold(self.load(value, air)))
    }

    pub(super) fn alerts(&self, now: Instant, alerts: &mut Vec<Alert>) {
        let since = self.held_back_since;
        if since.is_some_and(|since| elapsed(since, now) >= HELD_BACK_ALERT) {
            alerts.push(Alert::LoadHeldBack);
        }
    }
}
