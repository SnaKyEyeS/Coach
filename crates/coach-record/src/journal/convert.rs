//! From the core's types to journal records.

use coach_core::control::Diagnostics;
use coach_core::engine;
use coach_core::sample::{BalanceReference, Reading, Sample};
use coach_core::workout::{ResolvedTarget, ResolvedWorkout};

use super::entry::{
    Body, ControllerRecord, Entry, FinishCause, LapEndCause, Leg, PauseCause, Setpoint,
};
use super::header::{StepRecord, TargetRecord, WorkoutRecord};

impl Entry {
    /// The record of a device's sample. `None` if it holds a value that is not a
    /// finite number.
    #[must_use]
    pub fn from_sample(sample: &Sample) -> Option<Self> {
        let src = sample.source.0;
        let body = match &sample.reading {
            Reading::Power(watts) => Body::Power { src, w: watts.0 },
            Reading::Balance(balance) => Body::Balance {
                src,
                percent: balance.percent,
                leg: match balance.reference {
                    BalanceReference::Left => Leg::Left,
                    BalanceReference::Right => Leg::Right,
                    BalanceReference::Unknown => Leg::Unknown,
                },
            },
            Reading::Cadence(rpm) => Body::Cadence { src, rpm: rpm.0 },
            Reading::HeartRate(bpm) => Body::HeartRate { src, bpm: bpm.0 },
            Reading::RrIntervals(ms) => Body::Rr {
                src,
                ms: ms.clone(),
            },
            Reading::Speed(speed) => Body::Speed { src, mps: speed.0 },
            Reading::Temperature(celsius) => Body::Temperature { src, c: celsius.0 },
        };
        body.is_finite().then(|| Self::new(sample.at, body))
    }

    /// The record of an engine event, at the event's own time.
    #[must_use]
    pub fn from_event(event: &engine::Event) -> Self {
        use engine::EventKind as Kind;
        let body = match event.kind {
            Kind::Started => Body::Start,
            Kind::StepStarted(step) => Body::StepStarted { step },
            Kind::LapCompleted(lap) => Body::Lap {
                index: lap.index,
                step: lap.step,
                timer_ms: millis(lap.timer),
                elapsed_ms: millis(lap.elapsed),
                end: match lap.end {
                    engine::LapEnd::Completed => LapEndCause::Completed,
                    engine::LapEnd::Skipped => LapEndCause::Skipped,
                    engine::LapEnd::Abandoned => LapEndCause::Abandoned,
                    engine::LapEnd::Stopped => LapEndCause::Stopped,
                },
            },
            Kind::Paused(reason) => Body::Pause {
                reason: match reason {
                    engine::PauseReason::User => PauseCause::User,
                    engine::PauseReason::Auto => PauseCause::Auto,
                },
            },
            Kind::Resumed => Body::Resume,
            Kind::IntensityChanged(percent) => Body::Intensity { percent },
            Kind::StepExtended(by) => Body::StepExtended { ms: millis(by) },
            Kind::Finished(reason) => Body::Finished {
                reason: match reason {
                    engine::FinishReason::Completed => FinishCause::Completed,
                    engine::FinishReason::Stopped => FinishCause::Stopped,
                },
            },
        };
        Self::new(event.at, body)
    }
}

fn millis(duration: core::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl From<Option<engine::Setpoint>> for Setpoint {
    fn from(setpoint: Option<engine::Setpoint>) -> Self {
        match setpoint {
            Some(engine::Setpoint::Power(watts)) => Self::Erg { watts: watts.0 },
            Some(engine::Setpoint::FreeRide) => Self::FreeRide,
            None => Self::None,
        }
    }
}

impl From<&Diagnostics> for ControllerRecord {
    fn from(d: &Diagnostics) -> Self {
        let finite = |v: Option<f64>| v.filter(|v| v.is_finite());
        Self {
            state: d.state.name().to_owned(),
            target: d.target.map(|watts| watts.0),
            command_average: finite(d.command_average),
            reference_average: finite(d.reference_average),
            trainer_average: finite(d.trainer_average),
            cadence_rpm: d.cadence.map(|c| c.0).filter(|c| c.is_finite()),
            gain: finite(Some(d.calibration.gain)),
            offset_w: finite(Some(d.calibration.offset)),
            uncertainty_w: finite(Some(d.uncertainty)),
            response_ms: d.response_time.map(millis),
            correction: d.correction,
            easing: d.easing,
            commanded: d.commanded.map(|watts| watts.0),
        }
    }
}

impl From<&ResolvedWorkout> for WorkoutRecord {
    fn from(workout: &ResolvedWorkout) -> Self {
        let steps = workout
            .steps()
            .iter()
            .map(|step| StepRecord {
                duration_ms: millis(step.duration),
                target: match step.target {
                    ResolvedTarget::Steady(watts) => TargetRecord::Steady { watts: watts.0 },
                    ResolvedTarget::Range { low, high } => TargetRecord::Range {
                        low: low.0,
                        high: high.0,
                    },
                    ResolvedTarget::Ramp { from, to } => TargetRecord::Ramp {
                        from: from.0,
                        to: to.0,
                    },
                    ResolvedTarget::FreeRide => TargetRecord::FreeRide,
                },
                cue: step.cue.clone(),
                cadence_rpm: step.cadence.map(|c| (c.low.0, c.high.0)),
            })
            .collect();
        Self {
            name: workout.name().to_owned(),
            ftp_w: workout.ftp().0,
            steps,
        }
    }
}
