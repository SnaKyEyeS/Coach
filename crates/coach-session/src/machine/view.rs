//! The snapshot of a ride.

use std::sync::Arc;
use std::time::Duration;

use coach_core::control::MatchState;
use coach_core::engine::{PauseReason, Phase, Setpoint};
use coach_core::sample::Capability;
use coach_core::units::{MetresPerSecond, Watts};

use super::{HELD_BACK_ALERT, NOT_FOLLOWING_ALERT, RideMachine};
use crate::alert::Alert;
use crate::device::{Device, elapsed};
use crate::snapshot::{
    ControlStatus, DeviceStatus, HistorySample, PauseCause, PowerReading, RideSnapshot, RideState,
};

impl RideMachine {
    /// The ride as of the last input.
    #[must_use]
    pub fn snapshot(&self) -> RideSnapshot {
        let engine = self.engine.snapshot();
        let workout = self.engine.workout();
        RideSnapshot {
            state: self.state(),
            workout_name: Arc::clone(&self.workout_name),
            steps: Arc::clone(&self.steps),
            step: self.step_position(),
            ftp: workout.ftp(),
            max_power: workout.max_power(),
            intensity_percent: engine.intensity,
            elapsed: engine.timer,
            remaining: engine.time_left,
            target: self.target(),
            power: PowerReading {
                source: self
                    .device(self.reference)
                    .map_or_else(|| "?".into(), |device| Arc::clone(&device.label)),
                watts: self.recent_power.latest(self.now),
            },
            second_power: self.second_power(),
            power_3s: self.recent_power.average(self.now),
            step_average: self
                .metrics
                .as_ref()
                .and_then(|metrics| metrics.current_lap().average_power)
                .map(Watts::rounded),
            cadence: self.cadence(),
            heart_rate: self.heart_rate(),
            speed: if engine.phase == Phase::Running {
                self.road.speed()
            } else {
                MetresPerSecond(0.0)
            },
            distance: self.road.distance(),
            course: self.road.progress(),
            temperature: self
                .devices
                .iter()
                .find_map(|device| device.temperature(self.now)),
            devices: self.devices.iter().map(|d| self.device_status(d)).collect(),
            control: self.control_status(),
            alerts: self.alerts().into(),
            history: self.history.shared(),
        }
    }

    fn state(&self) -> RideState {
        if self.end.is_some() {
            return RideState::Finished;
        }
        match self.engine.snapshot().phase {
            Phase::Ready => RideState::Ready,
            Phase::Running => RideState::Riding,
            Phase::Paused(PauseReason::User) => RideState::Paused(PauseCause::Rider),
            Phase::Paused(PauseReason::Auto) if self.is_trainer_lost() => {
                RideState::Paused(PauseCause::TrainerLost)
            }
            Phase::Paused(PauseReason::Auto) => RideState::Paused(PauseCause::NotPedalling),
            Phase::Finished(_) => RideState::Finished,
        }
    }

    fn target(&self) -> Option<Watts> {
        match self.engine.planned_setpoint()? {
            Setpoint::Power(watts) => Some(watts),
            Setpoint::FreeRide => None,
        }
    }

    /// The meter to compare the reference with: the trainer, or the meter that
    /// should be the reference, or any other.
    fn second_power(&self) -> Option<PowerReading> {
        self.power_meters()
            .find(|&source| source != self.reference)
            .and_then(|source| self.device(source))
            .map(|device| PowerReading {
                source: Arc::clone(&device.label),
                watts: device.power.at(self.now),
            })
    }

    pub(super) fn history_sample(&self, timer: Duration) -> HistorySample {
        HistorySample {
            at: Duration::from_secs(timer.as_secs()),
            power: self.recent_power.latest(self.now),
            target: self.target(),
            heart_rate: self.heart_rate(),
        }
    }

    fn device_status(&self, device: &Device) -> DeviceStatus {
        let source = device.info.source;
        let is_trainer = Some(source) == self.trainer;
        let can = |capability| device.info.can(capability);
        let mut roles = Vec::new();
        if is_trainer {
            roles.push("trainer");
        }
        if source == self.chosen || (can(Capability::Power) && !is_trainer) {
            roles.push("power");
        }
        if can(Capability::Cadence) && !is_trainer {
            roles.push("cadence");
        }
        if can(Capability::HeartRate) && !is_trainer {
            roles.push("heart rate");
        }
        if roles.is_empty() && can(Capability::Temperature) {
            roles.push("temperature");
        }
        DeviceStatus {
            name: Arc::clone(&device.name),
            role: roles.join(" · ").into(),
            link: device.link_state(),
            battery: device.battery,
        }
    }

    fn control_status(&self) -> Option<ControlStatus> {
        self.trainer?;
        let matching = self.matching_mode();
        Some(self.diagnostics.map_or(
            ControlStatus {
                matching,
                state: MatchState::Idle,
                correction: 0.0,
                easing: 1.0,
                commanded: None,
            },
            |diagnostics| ControlStatus {
                matching,
                state: diagnostics.state,
                correction: diagnostics.correction,
                easing: diagnostics.easing,
                commanded: diagnostics.commanded,
            },
        ))
    }

    fn alerts(&self) -> Vec<Alert> {
        let mut alerts = Vec::new();
        if self.end.is_none() {
            self.ride_alerts(&mut alerts);
        }
        if let Some(reason) = &self.journal_failure {
            alerts.push(Alert::NotRecording {
                reason: Arc::clone(reason),
            });
        }
        alerts
    }

    fn ride_alerts(&self, alerts: &mut Vec<Alert>) {
        if let Some(trainer) = self.trainer_device().filter(|trainer| trainer.is_lost()) {
            alerts.push(Alert::TrainerLost {
                name: Arc::clone(&trainer.name),
            });
        } else if let Some(reason) = &self.refusal {
            alerts.push(Alert::TrainerNotObeying {
                reason: Arc::clone(reason),
            });
        }
        if self.reference != self.chosen {
            alerts.push(Alert::ReferenceFallback {
                lost: self.name_of(self.chosen),
                using: self.name_of(self.reference),
            });
        } else if !self.has_power(self.reference) {
            alerts.push(Alert::NoPower {
                lost: self.name_of(self.reference),
            });
        }
        let state = self.diagnostics.map(|diagnostics| diagnostics.state);
        if self
            .not_following_since
            .is_some_and(|since| elapsed(since, self.now) >= NOT_FOLLOWING_ALERT)
        {
            alerts.push(Alert::TrainerNotFollowing);
        }
        if state == Some(MatchState::ReferenceImplausible) {
            alerts.push(Alert::ReferenceImplausible);
        }
        if self
            .held_back_since
            .is_some_and(|since| elapsed(since, self.now) >= HELD_BACK_ALERT)
        {
            alerts.push(Alert::LoadHeldBack);
        }
        let mut straps = self
            .heart_rate_devices()
            .filter(|device| Some(device.info.source) != self.trainer)
            .peekable();
        if straps.peek().is_some()
            && self.heart_rate().is_none()
            && straps.all(|device| device.lacks(Capability::HeartRate))
        {
            alerts.push(Alert::HeartRateLost);
        }
    }
}
