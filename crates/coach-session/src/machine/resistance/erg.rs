//! The workout's power targets, corrected by the power-match controller.

use std::time::Duration;

use coach_core::control::{
    Command, ConfigError, Demand, Diagnostics, FreezeReason, MatchState, Matching, PowerMatch,
    PowerMatchConfig,
};
use coach_core::engine::{Engine, Setpoint};
use coach_core::units::Instant;
use coach_devices::control::Load;
use coach_record::journal::ControllerRecord;

use super::geared::Geared;
use super::{Decision, Order, PERIOD_MS, Situation};
use crate::alert::Alert;
use crate::device::elapsed;

/// How long the reference must not have followed the trainer before the rider is
/// told. What passes by itself is not worth a warning.
const NOT_FOLLOWING_ALERT: Duration = Duration::from_secs(10);
/// How long the load must have been held back without a known cadence before the
/// rider is told. Every start does so for some seconds.
const HELD_BACK_ALERT: Duration = Duration::from_secs(10);

/// Since when something has been true.
pub(super) fn keep(since: &mut Option<Instant>, is_true: bool, now: Instant) {
    if is_true {
        since.get_or_insert(now);
    } else {
        *since = None;
    }
}

/// Whether it has been true for so long.
fn lasts(since: Option<Instant>, limit: Duration, now: Instant) -> bool {
    since.is_some_and(|since| elapsed(since, now) >= limit)
}

/// Tells the rider that the load is held back if it has been for long, whatever holds it back.
pub(super) fn tell_held_back(since: Option<Instant>, now: Instant, alerts: &mut Vec<Alert>) {
    if lasts(since, HELD_BACK_ALERT, now) {
        alerts.push(Alert::LoadHeldBack);
    }
}

#[derive(Debug, Clone)]
pub(in crate::machine) struct Erg {
    pub(super) controller: PowerMatch,
    pub(super) diagnostics: Option<Diagnostics>,
    /// The state recorded last.
    reported: Option<MatchState>,
    segment: Option<u32>,
    due: Instant,
    not_following_since: Option<Instant>,
    held_back_since: Option<Instant>,
    /// The road of the free steps, with virtual gears. Without them such a step releases
    /// the trainer (decision 61).
    pub(super) free: Option<Geared>,
}

impl Erg {
    pub(super) fn new(
        config: PowerMatchConfig,
        matching: Matching,
        free: Option<Geared>,
        now: Instant,
    ) -> Result<Self, ConfigError> {
        Ok(Self {
            controller: PowerMatch::new(config, matching)?,
            diagnostics: None,
            reported: None,
            segment: None,
            due: now,
            not_following_since: None,
            held_back_since: None,
            free,
        })
    }

    pub(super) fn decide(
        &mut self,
        engine: &Engine,
        situation: &Situation,
        force: bool,
    ) -> Decision {
        let now = situation.now;
        let demand = Demand::from_engine(engine);
        let segment = demand.map(|demand| demand.segment);
        if !force && segment == self.segment && now < self.due {
            // In a free step the road does not wait where it would not without a workout.
            let is_free = engine.snapshot().setpoint == Some(Setpoint::FreeRide);
            let road = self.free.as_mut().filter(|_| is_free);
            return match road.filter(|road| road.is_due_at_once(situation)) {
                Some(road) => road.decide(engine, situation, true),
                None => Decision::NotDue,
            };
        }
        self.segment = segment;
        self.due = Instant(now.0 + PERIOD_MS);
        self.controller.set_trainer_lost(situation.is_trainer_away);
        let decision = self.controller.update(demand, now);
        let diagnostics = decision.diagnostics;
        self.diagnostics = Some(diagnostics);
        let is_stuck = diagnostics.state == MatchState::Frozen(FreezeReason::TrainerNotFollowing);
        keep(&mut self.not_following_since, is_stuck, now);
        let is_held_back = diagnostics.easing < 1.0 && diagnostics.cadence.is_none();
        keep(&mut self.held_back_since, is_held_back, now);
        let decision = match decision.command {
            Command::Hold => Decision::Unchanged,
            Command::SetPower(watts) => Decision::Tell(Order::Hold(Load::Power(watts))),
            Command::Release => Decision::Tell(Order::Release),
        };
        let Some(free) = &mut self.free else {
            return decision;
        };
        if engine.snapshot().setpoint == Some(Setpoint::FreeRide) {
            // The controller has let go; the road takes its place.
            return free.decide(engine, situation, true);
        }
        if demand.is_none() {
            // A power target needs no wheel. A free step that was paused does: how soon its load is
            // back hangs on how fast the wheel is known to be.
            free.gears.roll_on(now);
        }
        if free.is_engaged() && free.let_go() && decision == Decision::Unchanged {
            return Decision::Tell(Order::Release);
        }
        decision
    }

    /// See [`Resistance::holds_again`](super::Resistance::holds_again).
    pub(super) fn holds_again(&mut self, now: Instant) {
        self.due = Instant(now.0 + PERIOD_MS);
        if let Some(free) = &mut self.free {
            free.holds_again(now);
        }
    }

    /// The controller's view: at every decision while it matches, else when it
    /// commands or changes state.
    pub(super) fn report(&mut self, is_told: bool) -> Option<ControllerRecord> {
        let diagnostics = self.diagnostics.as_ref()?;
        let state = diagnostics.state;
        let is_matching = !matches!(state, MatchState::Idle | MatchState::PassThrough);
        let has_changed = self.reported.replace(state) != Some(state);
        (is_matching || is_told || has_changed).then(|| diagnostics.into())
    }

    pub(super) fn alerts(&self, now: Instant, alerts: &mut Vec<Alert>) {
        if lasts(self.not_following_since, NOT_FOLLOWING_ALERT, now) {
            alerts.push(Alert::TrainerNotFollowing);
        }
        if self.diagnostics.map(|d| d.state) == Some(MatchState::ReferenceImplausible) {
            alerts.push(Alert::ReferenceImplausible);
        }
        tell_held_back(self.held_back_since, now, alerts);
        if let Some(free) = &self.free {
            free.alerts(now, alerts);
        }
    }
}
