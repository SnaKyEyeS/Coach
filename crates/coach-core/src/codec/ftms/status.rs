//! Fitness Machine Status (`0x2ADA`): what the machine reports on its own, or
//! after another client changed something.

use super::super::{CodecError, Reader};
use super::control_point::{SimulationParameters, StopOrPause};
use crate::units::Watts;

/// A decoded status notification. Events that do not concern an indoor bike
/// are kept as [`FitnessMachineStatus::Other`].
#[derive(Debug, Clone, PartialEq)]
pub enum FitnessMachineStatus {
    /// The control settings were reset.
    Reset,
    /// The user stopped or paused the session.
    StoppedOrPausedByUser(StopOrPause),
    /// The safety key stopped the machine.
    StoppedBySafetyKey,
    /// The user started or resumed the session.
    StartedOrResumedByUser,
    /// The target power changed.
    TargetPowerChanged(Watts),
    /// The simulation parameters changed.
    SimulationParametersChanged(SimulationParameters),
    /// Another client, or the user, took control away.
    ControlPermissionLost,
    /// Any other status.
    Other {
        /// Status op code.
        op_code: u8,
        /// Its parameter.
        parameter: Vec<u8>,
    },
}

impl FitnessMachineStatus {
    /// Decodes a notification.
    ///
    /// # Errors
    ///
    /// If empty, truncated, or a stop/pause parameter is out of range.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        Ok(match r.u8()? {
            0x01 => Self::Reset,
            0x02 => Self::StoppedOrPausedByUser(StopOrPause::from_code(r.u8()?)?),
            0x03 => Self::StoppedBySafetyKey,
            0x04 => Self::StartedOrResumedByUser,
            0x08 => Self::TargetPowerChanged(Watts(r.i16()?)),
            0x12 => Self::SimulationParametersChanged(SimulationParameters::read(&mut r)?),
            0xFF => Self::ControlPermissionLost,
            op_code => Self::Other {
                op_code,
                parameter: r.rest().to_vec(),
            },
        })
    }

    /// The bytes a machine notifies, used by the simulator.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Reset => vec![0x01],
            Self::StoppedOrPausedByUser(which) => vec![0x02, which.code()],
            Self::StoppedBySafetyKey => vec![0x03],
            Self::StartedOrResumedByUser => vec![0x04],
            Self::TargetPowerChanged(watts) => {
                let mut out = vec![0x08];
                out.extend(watts.0.to_le_bytes());
                out
            }
            Self::SimulationParametersChanged(parameters) => {
                let mut out = vec![0x12];
                parameters.encode_into(&mut out);
                out
            }
            Self::ControlPermissionLost => vec![0xFF],
            Self::Other { op_code, parameter } => {
                let mut out = vec![*op_code];
                out.extend_from_slice(parameter);
                out
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::units::{GradePercent, MetresPerSecond};

    #[test]
    fn round_trips() {
        use FitnessMachineStatus as S;
        let road = SimulationParameters {
            wind_speed: MetresPerSecond(1.0),
            grade: GradePercent(-3.5),
            rolling_resistance: 0.004,
            wind_resistance: 0.51,
        };
        let cases = [
            S::Reset,
            S::StoppedOrPausedByUser(StopOrPause::Pause),
            S::StoppedBySafetyKey,
            S::StartedOrResumedByUser,
            S::TargetPowerChanged(Watts(200)),
            S::SimulationParametersChanged(road),
            S::ControlPermissionLost,
            S::Other {
                op_code: 0x14,
                parameter: vec![2],
            },
        ];
        for status in cases {
            assert_eq!(S::parse(&status.encode()).unwrap(), status);
        }
    }

    #[test]
    fn truncated_payloads_are_errors() {
        for data in [&[][..], &[0x02], &[0x02, 9], &[0x08, 1], &[0x12, 0, 0, 0]] {
            assert!(FitnessMachineStatus::parse(data).is_err(), "{data:?}");
        }
    }
}
