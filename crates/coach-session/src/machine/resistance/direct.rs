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

use coach_core::codec::ftms::SimulationParameters;
use coach_core::engine::{Engine, Phase};
use coach_core::physics::RidingParameters;
use coach_core::units::{GradePercent, Instant, MetresPerSecond};
use coach_devices::control::{Load, ResistanceLevel};
use coach_record::journal::Setpoint;

use super::erg::{HELD_BACK_ALERT, keep};
use super::{Decision, Order, PERIOD_MS, Situation};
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

/// Longest time that one decision may account for: after a stall the load goes
/// on from where it was.
const LONGEST_STEP_MS: u64 = 2000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Told {
    /// Nothing yet, or it may have been lost.
    Unknown,
    Released,
    Value(f32),
}

#[derive(Debug, Clone)]
pub(in crate::machine) struct Direct {
    scale: Scale,
    /// The rider's choice; `None` follows the course.
    wish: Option<f32>,
    config: ResistanceConfig,
    rolling_resistance: f32,
    /// Drag area times density of the air, in kg/m.
    wind_resistance: f32,
    /// How far the load has grown.
    value: f32,
    /// How far it had grown when the trainer last took it.
    taken: f32,
    /// The trainer has not answered to the last load yet: until it does, no more
    /// is asked for.
    is_pending: bool,
    told: Told,
    is_running: bool,
    decided_at: Instant,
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
            rolling_resistance: riding.rolling_resistance as f32,
            wind_resistance: (riding.drag_area * riding.air_density) as f32,
            value: 0.0,
            taken: 0.0,
            is_pending: false,
            told: Told::Unknown,
            is_running: false,
            decided_at: now,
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

    /// The gradient to be felt where the course has this one.
    pub(super) fn gradient(&self, course: GradePercent) -> GradePercent {
        GradePercent(self.target(course))
    }

    fn target(&self, gradient: GradePercent) -> f32 {
        self.wish
            .unwrap_or_else(|| self.limited(gradient.0 * self.config.gradient_share))
    }

    fn load(&self, value: f32) -> Load {
        match self.scale {
            Scale::Slope => Load::Road(SimulationParameters {
                wind_speed: MetresPerSecond(0.0),
                grade: GradePercent(value),
                rolling_resistance: self.rolling_resistance,
                wind_resistance: self.wind_resistance,
            }),
            Scale::Level => Load::Level(ResistanceLevel::percent(value)),
        }
    }

    pub(super) fn aim(&self, gradient: GradePercent) -> Load {
        self.load(self.target(gradient))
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
        self.is_pending = false;
    }

    pub(super) fn command_taken(&mut self) {
        self.taken = self.value;
        self.is_pending = false;
    }

    pub(super) fn decide(
        &mut self,
        engine: &Engine,
        situation: &Situation,
        force: bool,
    ) -> Decision {
        let now = situation.now;
        let is_running = engine.snapshot().phase == Phase::Running;
        let passed = now.millis_since(self.decided_at);
        if !force && is_running == self.is_running && passed < PERIOD_MS {
            return Decision::NotDue;
        }
        let has_begun = is_running && !self.is_running;
        self.is_running = is_running;
        self.decided_at = now;
        if !is_running {
            self.held_back_since = None;
            self.is_pending = false;
            if self.told == Told::Released {
                return Decision::Unchanged;
            }
            self.told = Told::Released;
            return Decision::Tell(Order::Release);
        }

        let target = self.target(situation.gradient);
        let is_light = situation.is_trainer_lost || situation.is_pedalling != Some(true);
        self.value = if has_begun || is_light {
            target.min(0.0)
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
            target.min(self.value.max(target.min(0.0)) + rise * seconds)
        };
        let is_unknown = situation.is_pedalling.is_none() && target > 0.0;
        keep(&mut self.held_back_since, is_unknown, now);

        // A tenth of a percent: finer steps cannot be felt.
        let value = (self.value * 10.0).round() / 10.0;
        if self.told == Told::Value(value) {
            return Decision::Unchanged;
        }
        self.told = Told::Value(value);
        self.is_pending = true;
        Decision::Tell(Order::Hold(self.load(value)))
    }

    pub(super) fn alerts(&self, now: Instant, alerts: &mut Vec<Alert>) {
        let since = self.held_back_since;
        if since.is_some_and(|since| elapsed(since, now) >= HELD_BACK_ALERT) {
            alerts.push(Alert::LoadHeldBack);
        }
    }
}
