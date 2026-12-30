//! The snapshot of a ride.

use std::sync::Arc;
use std::time::Duration;

use coach_core::control::MatchState;
use coach_core::engine::{PauseReason, Phase, Setpoint};
use coach_core::sample::Capability;
use coach_core::units::{MetresPerSecond, Watts};
use coach_core::workout::ResolvedWorkout;

use super::RideMachine;
use super::road::Road;
use crate::alert::Alert;
use crate::device::Device;
use crate::snapshot::{
    ControlStatus, DeviceStatus, HistorySample, Missing, PauseCause, PowerReading,
    ResistanceStatus, RideSnapshot, RideState,
};

impl RideMachine {
    /// The ride as of the last input.
    #[must_use]
    pub fn snapshot(&self) -> RideSnapshot {
        let engine = self.engine.snapshot();
        RideSnapshot {
            state: self.state(),
            workout_name: self.workout_name.clone(),
            steps: Arc::clone(&self.steps),
            step: self.step_position(),
            ftp: self.ftp(),
            assumed_ftp: self.assumed_ftp(),
            max_power: self
                .engine
                .workout()
                .map_or(Watts(i16::MAX), ResolvedWorkout::max_power),
            intensity_percent: engine.intensity,
            elapsed: engine.timer,
            remaining: engine.time_left,
            target: self.target(),
            power: PowerReading {
                source: self
                    .device(self.reference)
                    .map_or_else(|| "?".into(), |device| Arc::clone(&device.label)),
                is_trainer: self.trainer == Some(self.reference),
                watts: self.recent_power.latest(self.now),
            },
            second_power: self.second_power(),
            power_3s: self.recent_power.average(self.now),
            step_average: self
                .metrics
                .as_ref()
                .and_then(|metrics| metrics.current_lap().average_power)
                .map(Watts::rounded),
            time_in_zones: self
                .metrics
                .as_ref()
                .map_or_else(Default::default, |metrics| metrics.ride().time_in_zones),
            cadence: self.cadence(),
            heart_rate: self.heart_rate(),
            speed: self.road.as_ref().map(|road| {
                if engine.phase == Phase::Running {
                    road.speed()
                } else {
                    MetresPerSecond(0.0)
                }
            }),
            distance: self.road.as_ref().map(Road::distance),
            course: self.road.as_ref().and_then(Road::progress),
            race: self.road.as_ref().and_then(Road::race_status),
            temperature: self
                .devices
                .iter()
                .find_map(|device| device.temperature(self.now)),
            devices: self.devices.iter().map(|d| self.device_status(d)).collect(),
            resistance: self.trainer.map(|_| ResistanceStatus {
                aim: self.resistance.aim(&self.engine, self.road_load()),
                held: self.held,
            }),
            gears: self
                .trainer
                .and_then(|_| self.resistance.gear_status(&self.engine)),
            control: self.control_status(),
            alerts: self.alerts().into(),
            history: self.history.shared(),
            ridden: self.history.ridden(),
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
            Phase::Paused(PauseReason::Auto) => {
                let missing = Missing {
                    trainer: self.is_trainer_lost(),
                    power: self.lacks_race_power(),
                };
                RideState::Paused(match missing {
                    // It is what has stopped the ride, whatever is lost with it.
                    _ if self.has_slept => PauseCause::Slept(missing),
                    Missing { trainer: true, .. } => PauseCause::TrainerLost,
                    Missing { power: true, .. } => PauseCause::PowerLost,
                    _ => PauseCause::NotPedalling,
                })
            }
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
                is_trainer: self.trainer == Some(device.info.source),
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
        if !self.has_workout() {
            return None;
        }
        let matching = self.matching_mode();
        Some(self.resistance.diagnostics().map_or(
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
        } else if let Some(alert) = self.taken_alert() {
            alerts.push(alert);
        } else if self.is_trainer_taken() {
            // He misses nothing yet. That it does not do what it is told is no news.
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
        self.resistance.alerts(self.now, alerts);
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
