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
//! The same pace holds for the wind that comes back when a wheel is lost: at the speed of
//! the trainer's wheel its force is worth so much of a slope, and slope and wind together
//! rise no faster than a slope alone.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::engine::{Engine, Phase};
use coach_core::physics::RidingParameters;
use coach_core::road_load::RoadLoad;
use coach_core::units::{GradePercent, Instant, MetresPerSecond};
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
    /// Speed of the trainer's wheel when it last told it.
    wheel: Option<MetresPerSecond>,
    /// How far the load has grown.
    value: f32,
    /// How far it had grown when the trainer last took it.
    taken: f32,
    /// How far the shelter has fallen, and how far when the trainer last took it.
    shelter: f64,
    shelter_taken: f64,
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
            wheel: None,
            value: 0.0,
            taken: 0.0,
            shelter: 0.0,
            shelter_taken: 0.0,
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
        RoadLoad {
            gradient: GradePercent(self.target(course.gradient)),
            shelter: match self.scale {
                Scale::Slope => course.shelter,
                Scale::Level => 0.0,
            },
        }
    }

    pub(super) fn trainer_speed(&mut self, speed: MetresPerSecond) {
        self.wheel = Some(speed);
    }

    fn target(&self, gradient: GradePercent) -> f32 {
        self.wish
            .unwrap_or_else(|| self.limited(gradient.0 * self.config.gradient_share))
    }

    fn load(&self, value: f32, shelter: f64) -> Load {
        match self.scale {
            Scale::Slope => Load::Road(SimulationParameters {
                wind_speed: MetresPerSecond(0.0),
                grade: GradePercent(value),
                rolling_resistance: self.riding.rolling_resistance as f32,
                wind_resistance: self.wind_resistance(shelter) as f32,
            }),
            Scale::Level => Load::Level(ResistanceLevel::percent(value)),
        }
    }

    /// Drag area times density of the air, in kg/m, behind this shelter.
    fn wind_resistance(&self, shelter: f64) -> f64 {
        let load = RoadLoad {
            shelter,
            ..RoadLoad::default()
        };
        let riding = load.sheltered(&self.riding);
        riding.drag_area * riding.air_density
    }

    pub(super) fn aim(&self, road: RoadLoad) -> Load {
        self.load(self.target(road.gradient), road.shelter)
    }

    /// The shelter that the wind may be told with after a load that grew by `risen` percent of
    /// slope of the `rise` it may.
    fn grown_wind(&self, wanted: f64, speed: MetresPerSecond, risen: f32, rise: f32) -> f64 {
        let speed = f64::from(self.wheel.unwrap_or(speed).0);
        let all_wind = 0.5 * self.wind_resistance(0.0) * speed * speed;
        let as_slope = all_wind / (self.riding.mass * GRAVITY) * 100.0;
        let left = f64::from((rise - risen).max(0.0));
        wanted.max(self.shelter - left / as_slope.max(1e-3))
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
        self.shelter = self.shelter.max(self.shelter_taken);
        self.is_pending = false;
    }

    pub(super) fn command_taken(&mut self) {
        self.taken = self.value;
        self.shelter_taken = self.shelter;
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
        let is_early = passed < PERIOD_MS && !is_sudden(road, self.decided_for, self.is_pending);
        if !force && is_running == self.is_running && is_early {
            return Decision::NotDue;
        }
        let has_begun = is_running && !self.is_running;
        self.is_running = is_running;
        self.decided_at = now;
        self.decided_for = road.shelter;
        if !is_running {
            self.held_back_since = None;
            self.is_pending = false;
            if self.told == Told::Released {
                return Decision::Unchanged;
            }
            self.told = Told::Released;
            return Decision::Tell(Order::Release);
        }

        let (target, shelter) = (road.gradient.0, road.shelter);
        let is_light = situation.is_trainer_lost || situation.is_pedalling != Some(true);
        (self.value, self.shelter) = if has_begun || is_light {
            (target.min(0.0), self.shelter.max(shelter))
        } else {
            let rise = match self.scale {
                Scale::Slope => self.config.gradient_rise,
                Scale::Level => self.config.level_rise,
            };
            let seconds = if self.is_pending {
                0.0
            } else {
                passed.min(LONGEST_STEP_MS) as f32 / 1000.0
            };
            let before = self.value.max(target.min(0.0));
            let value = target.min(before + rise * seconds);
            let risen = (value - before).max(0.0);
            let shelter = self.grown_wind(shelter, situation.speed, risen, rise * seconds);
            (value, shelter)
        };
        let is_unknown = situation.is_pedalling.is_none() && target > 0.0;
        keep(&mut self.held_back_since, is_unknown, now);

        // A tenth of a percent: finer steps cannot be felt.
        let value = (self.value * 10.0).round() / 10.0;
        let wind = (self.wind_resistance(self.shelter) * 100.0).round() as i32;
        if self.told == Told::Value(value, wind) {
            return Decision::Unchanged;
        }
        self.told = Told::Value(value, wind);
        self.is_pending = true;
        Decision::Tell(Order::Hold(self.load(value, self.shelter)))
    }

    pub(super) fn alerts(&self, now: Instant, alerts: &mut Vec<Alert>) {
        let since = self.held_back_since;
        if since.is_some_and(|since| elapsed(since, now) >= HELD_BACK_ALERT) {
            alerts.push(Alert::LoadHeldBack);
        }
    }
}
