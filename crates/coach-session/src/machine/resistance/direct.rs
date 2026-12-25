//! A slope or a level of the brake, passed on without a controller: the power is
//! what the rider makes of it.
//!
//! # Safety of the legs
//!
//! As with a power target, nothing heavy meets legs at rest. Unless something
//! shows that the cranks turn, and while the trainer is gone, no more than a
//! level road is asked for: what its control puts back after an outage is
//! therefore light. From there the load grows at a limited pace. Less load is
//! given at once.
//!
//! The slope's pace is a force, so many percent a second, and at speed that is worth many watts:
//! 190 a second at 40 km/h, and more where a descent ends, for what goes down is given back at
//! once. It is not held to a bound in watts, for this is what a hill does: its force slows the
//! wheel, as fast as it slows the bicycle on the road, and the legs meet it as the cadence falls.
//! At 60 W a second a climb at speed would come up to 17 s late (`tests/shelter/hills.rs`).
//!
//! The wind that comes back when a wheel is lost weighs most at high speed, where a force is
//! worth many watts, and has the bound of [`coach_core::rise`], in watts. The two share: the
//! wind waits for what the slope takes of its watts, and the slope for what the wind has just
//! risen by. They are worked out at the speed of the trainer's wheel, for it is with that speed
//! that it turns the coefficient into a force, and the legs meet that force there; with real
//! gears the cadence says nothing about it.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::engine::{Engine, Phase};
use coach_core::physics::{RidingParameters, air_left};
use coach_core::rise::{Air, Legs, Rise, Wheel};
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
/// Of the wheel of somebody who rides on the flat, in m/s: 36 km/h.
const USUAL_SPEED: f64 = 10.0;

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
            air: Air::default(),
            rise: Rise::default(),
            earned_at: now,
            wind_risen: 0.0,
            is_pending: false,
            told: Told::Unknown,
            is_running: false,
            decided_at: now,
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
        self.wheel.turn(speed, at);
    }

    pub(super) fn effort(&mut self, watts: Watts, at: Instant) {
        self.legs.push(watts, at);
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

    /// Reckons the trainer's wheel on with the road that it has had until now.
    fn roll_the_wheel(&mut self, now: Instant) {
        let slope = f64::from(self.value) / 100.0 + self.riding.rolling_resistance;
        let slope = self.config.trainer.mass * GRAVITY * slope;
        let wind = 0.5 * self.wind_resistance(self.air.given().unwrap_or(1.0));
        let power = self.legs.power(now);
        self.wheel
            .roll(power, |speed| slope + wind * speed * speed, now);
    }

    /// The speed of the trainer's wheel. If nothing is known of it, it is taken for a usual one,
    /// or for that of the bicycle if that is faster: without a power the bicycle rolls to a
    /// stop.
    fn wheel_speed(&self, bicycle: MetresPerSecond, now: Instant) -> f64 {
        let speed = self.wheel.speed(now);
        speed.unwrap_or(f64::from(bicycle.0).max(USUAL_SPEED))
    }

    /// The share of the wind to tell now that the slope has risen by so many percent.
    fn grown_air(
        &mut self,
        wanted: f64,
        risen: f32,
        bicycle: MetresPerSecond,
        now: Instant,
    ) -> f64 {
        let speed = self.wheel_speed(bicycle, now);
        let slope = self.config.trainer.mass * GRAVITY * f64::from(risen) / 100.0;
        self.rise.spend(slope, speed);
        // The cadence falls with a harder gear, too: it counts only if the wheel is silent.
        let slows = self.wheel.is_slowing(now);
        let slows = slows.unwrap_or_else(|| self.legs.are_slowing(now));
        if self.is_pending || slows || self.legs.are_resting(now) {
            return self.air.hold(wanted);
        }
        let before = self.air.hold(wanted);
        let whole = 0.5 * self.wind_resistance(1.0) * speed * speed;
        let given = self.air.grow(wanted, whole * wanted, speed, &mut self.rise);
        self.wind_risen += whole * (given - before);
        given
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
            if self.told == Told::Released {
                return Decision::Unchanged;
            }
            self.told = Told::Released;
            return Decision::Tell(Order::Release);
        }

        self.roll_the_wheel(now);
        let target = road.gradient.0;
        let is_light = situation.is_trainer_lost || situation.is_pedalling != Some(true);
        let wanted = air_left(road.shelter());
        let air = if has_begun || is_light {
            self.value = target.min(0.0);
            self.rise.forfeit();
            self.wind_risen = 0.0;
            self.air.hold(wanted)
        } else {
            let rise = match self.scale {
                Scale::Slope => self.config.gradient_rise,
                Scale::Level => self.config.level_rise,
            };
            let seconds = if self.is_pending || !is_due {
                0.0
            } else {
                passed.min(LONGEST_STEP_MS) as f32 / 1000.0
            };
            let before = self.value.max(target.min(0.0));
            // What the wind has risen by since the slope last did comes off it.
            let wind = if is_due {
                core::mem::take(&mut self.wind_risen)
            } else {
                0.0
            };
            let wind = (wind / (self.config.trainer.mass * GRAVITY) * 100.0) as f32;
            self.value = target.min(before + (rise * seconds - wind).max(0.0));
            if !self.is_pending {
                self.rise.earn(earned);
            }
            self.grown_air(wanted, self.value - before, situation.speed, now)
        };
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
