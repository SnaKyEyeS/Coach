//! What the trainer is asked to do, from one of several sources. The machine
//! only sees decisions; which source takes them is chosen once, at the start.

mod direct;
mod erg;

use coach_core::control::{ConfigError, Diagnostics, Matching, PowerMatchConfig};
use coach_core::engine::{self, Engine};
use coach_core::units::{GradePercent, Instant, Rpm, Watts};
use coach_devices::control::Load;
use coach_record::journal::{ControllerRecord, Setpoint};

use super::Order;
use crate::alert::Alert;
use crate::config::ResistanceConfig;
use crate::mode::ResistanceSource;
use crate::refusal::Refusal;
use direct::{Direct, Scale};
use erg::Erg;

/// How often a decision is taken when nothing special happens: the pace the
/// controller was tuned for.
const PERIOD_MS: u64 = 1000;

/// Which meter a value comes from, as far as resistance is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Meter {
    Trainer,
    /// The reference, when that is not the trainer.
    Reference,
}

/// What a source may look at.
#[derive(Debug, Clone, Copy)]
pub(super) struct Situation {
    /// Whether the cranks turn; `None` if nobody knows.
    pub(super) is_pedalling: Option<bool>,
    pub(super) is_trainer_lost: bool,
    /// Gradient of the course here.
    pub(super) gradient: GradePercent,
    pub(super) now: Instant,
}

/// What a source has decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Decision {
    /// Nothing: it is not time yet.
    NotDue,
    /// The trainer goes on as it is.
    Unchanged,
    /// The trainer is to be told this.
    Tell(Order),
}

/// The source in use.
#[derive(Debug, Clone)]
pub(super) enum Resistance {
    Erg(Box<Erg>),
    Direct(Direct),
    None,
}

impl Resistance {
    pub(super) fn new(
        source: &ResistanceSource,
        config: &ResistanceConfig,
        riding: &coach_core::physics::RidingParameters,
        power_match: PowerMatchConfig,
        matching: Matching,
        now: Instant,
    ) -> Result<Self, ConfigError> {
        let direct = |scale, wish| Self::Direct(Direct::new(scale, wish, *config, riding, now));
        Ok(match *source {
            ResistanceSource::Workout(_) => {
                Self::Erg(Box::new(Erg::new(power_match, matching, now)?))
            }
            ResistanceSource::Slope(gradient) => direct(Scale::Slope, Some(gradient.0)),
            ResistanceSource::Course => direct(Scale::Slope, None),
            ResistanceSource::Level(level) => direct(Scale::Level, Some(level.as_percent())),
            ResistanceSource::None => Self::None,
        })
    }

    /// Decides what to tell the trainer, at its own pace or at once when the ride
    /// has changed or `force` says so.
    pub(super) fn decide(
        &mut self,
        engine: &Engine,
        situation: &Situation,
        force: bool,
    ) -> Decision {
        match self {
            Self::Erg(erg) => erg.decide(engine, situation, force),
            Self::Direct(direct) => direct.decide(engine, situation, force),
            Self::None => Decision::NotDue,
        }
    }

    /// Something to put in the journal about the last decision, if it is worth
    /// it. `is_told`: whether it went to the trainer.
    pub(super) fn report(&mut self, is_told: bool) -> Option<ControllerRecord> {
        match self {
            Self::Erg(erg) => erg.report(is_told),
            Self::Direct(_) | Self::None => None,
        }
    }

    /// The trainer may not have got what it was told: it is to be told again.
    pub(super) fn forget_command(&mut self) {
        match self {
            Self::Erg(erg) => erg.controller.forget_command(),
            Self::Direct(direct) => direct.forget_command(),
            Self::None => {}
        }
    }

    /// The trainer holds what it was told, or will as soon as it is back. The load
    /// grows from there.
    pub(super) fn command_taken(&mut self, order: Order) {
        match (self, order) {
            (Self::Erg(erg), Order::Hold(Load::Power(watts))) => {
                erg.controller.command_taken(watts);
            }
            (Self::Direct(direct), Order::Hold(_)) => direct.command_taken(),
            _ => {}
        }
    }

    pub(super) fn power(&mut self, from: Meter, watts: Watts, at: Instant) {
        if let Self::Erg(erg) = self {
            match from {
                Meter::Trainer => erg.controller.trainer_power(watts, at),
                Meter::Reference => erg.controller.reference_power(watts, at),
            }
        }
    }

    pub(super) fn cadence(&mut self, from: Meter, rpm: Rpm, at: Instant) {
        if let Self::Erg(erg) = self {
            match from {
                Meter::Trainer => erg.controller.trainer_cadence(rpm, at),
                Meter::Reference => erg.controller.reference_cadence(rpm, at),
            }
        }
    }

    pub(super) fn set_matching(&mut self, matching: Matching) {
        if let Self::Erg(erg) = self {
            erg.controller.set_matching(matching);
        }
    }

    /// Whether there is a workout whose intensity can be changed.
    pub(super) fn follows_workout(&self) -> bool {
        matches!(self, Self::Erg(_))
    }

    pub(super) fn adjust_slope(&mut self, by: f32) -> Result<(), Refusal> {
        self.adjust(Scale::Slope, by)
    }

    pub(super) fn adjust_level(&mut self, by: f32) -> Result<(), Refusal> {
        self.adjust(Scale::Level, by)
    }

    fn adjust(&mut self, scale: Scale, by: f32) -> Result<(), Refusal> {
        match self {
            Self::Direct(direct) => direct.adjust(scale, by),
            Self::Erg(_) | Self::None => Err(Refusal::NotUpToTheRider),
        }
    }

    /// The slope chosen for the road; flat if it is not up to the rider.
    pub(super) fn slope(&self) -> GradePercent {
        match self {
            Self::Direct(direct) => direct.slope(),
            Self::Erg(_) | Self::None => GradePercent(0.0),
        }
    }

    /// The target as the journal has it, from what the engine says.
    pub(super) fn setpoint(&self, engine: Option<engine::Setpoint>) -> Setpoint {
        match (self, engine) {
            (Self::Direct(direct), Some(_)) => direct.setpoint(),
            (_, engine) => engine.into(),
        }
    }

    /// Takes up the rider's wish from a journal.
    pub(super) fn restore(&mut self, setpoint: Setpoint) {
        if let Self::Direct(direct) = self {
            direct.restore(setpoint);
        }
    }

    /// What it aims at now, whether or not the timer runs.
    pub(super) fn aim(&self, engine: &Engine, gradient: GradePercent) -> Option<Load> {
        match self {
            Self::Erg(_) => match engine.planned_setpoint()? {
                engine::Setpoint::Power(watts) => Some(Load::Power(watts)),
                engine::Setpoint::FreeRide => None,
            },
            Self::Direct(direct) => Some(direct.aim(gradient)),
            Self::None => None,
        }
    }

    pub(super) fn diagnostics(&self) -> Option<Diagnostics> {
        match self {
            Self::Erg(erg) => erg.diagnostics,
            Self::Direct(_) | Self::None => None,
        }
    }

    pub(super) fn alerts(&self, now: Instant, alerts: &mut Vec<Alert>) {
        match self {
            Self::Erg(erg) => erg.alerts(now, alerts),
            Self::Direct(direct) => direct.alerts(now, alerts),
            Self::None => {}
        }
    }
}
