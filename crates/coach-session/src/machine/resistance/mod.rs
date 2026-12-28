//! What the trainer is asked to do, from one of several sources. The machine
//! only sees decisions; which source takes them is chosen once, at the start.

mod direct;
mod erg;
mod geared;

use coach_core::control::{ConfigError, Diagnostics, Matching, PowerMatchConfig};
use coach_core::engine::{self, Engine};
use coach_core::gears::{GearStatus, GearsConfig, ShiftMode};
use coach_core::road_load::RoadLoad;
use coach_core::units::{GradePercent, Instant, MetresPerSecond, Rpm, Watts};
use coach_devices::control::Load;
use coach_record::journal::{Body, ControllerRecord, GearRecord, Setpoint};

use super::Order;
use crate::alert::Alert;
use crate::config::ResistanceConfig;
use crate::mode::ResistanceSource;
use crate::refusal::Refusal;
use direct::{Direct, Scale};
use erg::Erg;
use geared::Geared;

/// How often a decision is taken when nothing special happens: the pace the
/// controller was tuned for.
const PERIOD_MS: u64 = 1000;

/// A shelter that has changed by so much since the last decision is not made to wait for the
/// next: a wheel is lost within a second, and the wind is back as fast.
const SUDDEN_SHELTER: f64 = 0.05;

/// Whether the wind has changed too much since a decision for the shelter `before` to wait for
/// the next one. More of it does wait for a trainer that has not answered yet: until then the
/// load does not rise.
fn is_sudden(road: RoadLoad, before: f64, is_pending: bool) -> bool {
    let change = road.shelter() - before;
    change >= SUDDEN_SHELTER || (change <= -SUDDEN_SHELTER && !is_pending)
}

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
    pub(super) is_trainer_away: bool,
    /// The load of the road here; its gradient is that of the course.
    pub(super) road: RoadLoad,
    /// Speed of the simulated bicycle.
    pub(super) speed: MetresPerSecond,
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
    Direct(Box<Direct>),
    Geared(Box<Geared>),
    None,
}

impl Resistance {
    pub(super) fn new(
        source: &ResistanceSource,
        config: &ResistanceConfig,
        gears: Option<GearsConfig>,
        riding: &coach_core::physics::RidingParameters,
        power_match: PowerMatchConfig,
        matching: Matching,
        now: Instant,
    ) -> Result<Self, ConfigError> {
        let direct = |scale, wish| Direct::new(scale, wish, *config, riding, now);
        let geared = |road, gears| Geared::new(road, gears, config.trainer, riding, now);
        let road = |wish| match gears.clone() {
            Some(gears) => Self::Geared(Box::new(geared(direct(Scale::Slope, wish), gears))),
            None => Self::Direct(Box::new(direct(Scale::Slope, wish))),
        };
        Ok(match *source {
            ResistanceSource::Workout(_) => {
                let free = gears.clone();
                let free = free.map(|gears| geared(direct(Scale::Slope, None), gears));
                Self::Erg(Box::new(Erg::new(power_match, matching, free, now)?))
            }
            ResistanceSource::Slope(gradient) => road(Some(gradient.0)),
            ResistanceSource::Course => road(None),
            ResistanceSource::Level(level) => {
                Self::Direct(Box::new(direct(Scale::Level, Some(level.as_percent()))))
            }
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
            Self::Geared(geared) => geared.decide(engine, situation, force),
            Self::None => Decision::NotDue,
        }
    }

    /// Something to put in the journal about the last decision, if it is worth
    /// it. `is_told`: whether it went to the trainer.
    pub(super) fn report(&mut self, is_told: bool) -> Option<ControllerRecord> {
        match self {
            Self::Erg(erg) => erg.report(is_told),
            Self::Direct(_) | Self::Geared(_) | Self::None => None,
        }
    }

    /// The trainer may not have got what it was told: it is to be told again.
    pub(super) fn forget_command(&mut self) {
        match self {
            Self::Erg(erg) => {
                erg.controller.forget_command();
                if let Some(free) = erg.free.as_mut().filter(|free| free.is_engaged()) {
                    free.forget_command();
                }
            }
            Self::Direct(direct) => direct.forget_command(),
            Self::Geared(geared) => geared.forget_command(),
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
            (Self::Erg(erg), Order::Hold(Load::Road(_))) => {
                if let Some(free) = &mut erg.free {
                    free.command_taken();
                }
            }
            (Self::Direct(direct), Order::Hold(_)) => direct.command_taken(),
            (Self::Geared(geared), Order::Hold(_)) => geared.command_taken(),
            _ => {}
        }
    }

    /// The trainer was gone, and its control has just told it what was wanted last. That is a
    /// step up by itself, so the next one is a second away from it. (A power target grows from the
    /// moment in which the trainer is known to be back anyway.)
    pub(super) fn holds_again(&mut self, now: Instant) {
        match self {
            Self::Erg(erg) => erg.holds_again(now),
            Self::Direct(direct) => direct.holds_again(now),
            Self::Geared(geared) => geared.holds_again(now),
            Self::None => {}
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

    // ---- Virtual gears ---------------------------------------------------------------

    /// The virtual gears of the ride, whether or not they are ridden now.
    fn all_gears(&mut self) -> Option<&mut Geared> {
        match self {
            Self::Erg(erg) => erg.free.as_mut(),
            Self::Geared(geared) => Some(geared),
            Self::Direct(_) | Self::None => None,
        }
    }

    /// The same where they mean something: not in a step with a power target.
    pub(super) fn gears(&mut self, engine: &Engine) -> Option<&mut Geared> {
        let is_road = !self.follows_workout()
            || engine.planned_setpoint() == Some(engine::Setpoint::FreeRide);
        self.all_gears().filter(|_| is_road)
    }

    pub(super) fn gear_status(&self, engine: &Engine) -> Option<GearStatus> {
        match self {
            Self::Erg(erg) => erg
                .free
                .as_ref()
                .filter(|_| engine.planned_setpoint() == Some(engine::Setpoint::FreeRide))
                .map(Geared::status),
            Self::Geared(geared) => Some(geared.status()),
            Self::Direct(_) | Self::None => None,
        }
    }

    pub(super) fn set_shift_mode(&mut self, mode: ShiftMode) -> Result<(), Refusal> {
        self.all_gears().ok_or(Refusal::NoGears)?.set_mode(mode);
        Ok(())
    }

    pub(super) fn restore_gear(&mut self, record: GearRecord) {
        if let Some(geared) = self.all_gears() {
            geared.restore(record);
        }
    }

    /// What the gears have for the journal.
    pub(super) fn gear_records(&mut self) -> Vec<Body> {
        self.all_gears()
            .map(Geared::take_records)
            .unwrap_or_default()
    }

    /// What the ride has newly shown of the trainer's flywheel ([`Geared::take_flywheel`]).
    pub(super) fn take_flywheel(&mut self) -> Option<f64> {
        self.all_gears().and_then(Geared::take_flywheel)
    }

    /// The power that counts for the ride, whichever meter it is from.
    pub(super) fn effort(&mut self, watts: Watts, at: Instant) {
        if let Self::Direct(direct) = self {
            direct.effort(watts, at);
        }
        if let Some(geared) = self.all_gears() {
            geared.gears.effort(watts, at);
        }
    }

    /// The power that counts for the ride, from the meter that was chosen.
    pub(super) fn ride_power(&mut self, watts: Watts, at: Instant) {
        if let Some(geared) = self.all_gears() {
            geared.gears.power(watts, at);
        }
    }

    /// The cadence that counts for the ride.
    pub(super) fn ride_cadence(&mut self, rpm: Rpm, at: Instant) {
        if let Self::Direct(direct) = self {
            direct.cadence(rpm, at);
        }
        if let Some(geared) = self.all_gears() {
            geared.gears.cadence(rpm, at);
        }
    }

    /// The speed of the trainer's wheel.
    pub(super) fn trainer_speed(&mut self, speed: MetresPerSecond, at: Instant) {
        if let Self::Direct(direct) = self {
            direct.trainer_speed(speed, at);
        }
        if let Some(geared) = self.all_gears() {
            geared.gears.trainer_speed(speed, at);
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
            Self::Geared(geared) => geared.road.adjust(scale, by),
            Self::Erg(_) | Self::None => Err(Refusal::NotUpToTheRider),
        }
    }

    /// The slope chosen for the road; flat if it is not up to the rider.
    pub(super) fn slope(&self) -> GradePercent {
        match self {
            Self::Direct(direct) => direct.slope(),
            Self::Geared(geared) => geared.road.slope(),
            Self::Erg(_) | Self::None => GradePercent(0.0),
        }
    }

    /// The target as the journal has it, from what the engine says.
    pub(super) fn setpoint(&self, engine: Option<engine::Setpoint>) -> Setpoint {
        match (self, engine) {
            (Self::Direct(direct), Some(_)) => direct.setpoint(),
            (Self::Geared(geared), Some(_)) => geared.road.setpoint(),
            (_, engine) => engine.into(),
        }
    }

    /// Takes up the rider's wish from a journal.
    pub(super) fn restore(&mut self, setpoint: Setpoint) {
        match self {
            Self::Direct(direct) => direct.restore(setpoint),
            Self::Geared(geared) => geared.road.restore(setpoint),
            Self::Erg(_) | Self::None => {}
        }
    }

    /// What it aims at now, whether or not the timer runs.
    pub(super) fn aim(&self, engine: &Engine, road: RoadLoad) -> Option<Load> {
        match self {
            Self::Erg(erg) => match engine.planned_setpoint()? {
                engine::Setpoint::Power(watts) => Some(Load::Power(watts)),
                engine::Setpoint::FreeRide => Some(erg.free.as_ref()?.aim(road)),
            },
            Self::Direct(direct) => Some(direct.aim(road)),
            Self::Geared(geared) => Some(geared.aim(road)),
            Self::None => None,
        }
    }

    pub(super) fn diagnostics(&self) -> Option<Diagnostics> {
        match self {
            Self::Erg(erg) => erg.diagnostics,
            Self::Direct(_) | Self::Geared(_) | Self::None => None,
        }
    }

    pub(super) fn alerts(&self, now: Instant, alerts: &mut Vec<Alert>) {
        match self {
            Self::Erg(erg) => erg.alerts(now, alerts),
            Self::Direct(direct) => direct.alerts(now, alerts),
            Self::Geared(geared) => geared.alerts(now, alerts),
            Self::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relief waits for nothing, and more wind for a trainer that has not answered: the load
    /// could not rise, and the time that it earns meanwhile would be spent for nothing.
    #[test]
    fn a_sudden_wind_waits_only_for_an_answer() {
        let sudden = |shelter: f64, is_pending| {
            is_sudden(RoadLoad::new(GradePercent(0.0), shelter), 0.35, is_pending)
        };
        assert!(sudden(0.41, false) && sudden(0.41, true));
        assert!(sudden(0.29, false) && !sudden(0.29, true));
        assert!(!sudden(0.32, false) && !sudden(0.38, false));
        // What is no number is no shelter, and that is a change.
        assert!(sudden(f64::NAN, false));
    }
}
