//! Fitness Machine Control Point (`0x2AD9`): commands written to the machine
//! and the responses it indicates.

use super::super::{CodecError, Reader};
use super::resistance::TargetResistance;
use crate::units::{GradePercent, MetresPerSecond, Watts};

/// Op codes of the control point.
pub mod op_code {
    /// Request control.
    pub const REQUEST_CONTROL: u8 = 0x00;
    /// Reset.
    pub const RESET: u8 = 0x01;
    /// Set target resistance level.
    pub const SET_TARGET_RESISTANCE: u8 = 0x04;
    /// Set target power.
    pub const SET_TARGET_POWER: u8 = 0x05;
    /// Start or resume.
    pub const START_OR_RESUME: u8 = 0x07;
    /// Stop or pause.
    pub const STOP_OR_PAUSE: u8 = 0x08;
    /// Set indoor bike simulation parameters.
    pub const SET_SIMULATION: u8 = 0x11;
    /// Response code.
    pub const RESPONSE: u8 = 0x80;
}

/// Parameter of the stop or pause procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopOrPause {
    /// End the training session.
    Stop,
    /// Pause it.
    Pause,
}

impl StopOrPause {
    pub(super) fn code(self) -> u8 {
        match self {
            Self::Stop => 0x01,
            Self::Pause => 0x02,
        }
    }

    pub(super) fn from_code(code: u8) -> Result<Self, CodecError> {
        match code {
            0x01 => Ok(Self::Stop),
            0x02 => Ok(Self::Pause),
            other => Err(CodecError::Invalid {
                field: "stop or pause parameter",
                value: other.into(),
            }),
        }
    }
}

/// The road to simulate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SimulationParameters {
    /// Head wind; resolution 0.001 m/s.
    pub wind_speed: MetresPerSecond,
    /// Gradient; resolution 0.01 %.
    pub grade: GradePercent,
    /// Coefficient of rolling resistance; resolution 0.0001, at most 0.0255.
    pub rolling_resistance: f32,
    /// Wind resistance coefficient in kg/m; resolution 0.01, at most 2.55.
    pub wind_resistance: f32,
}

/// Rounds to the wire resolution. Out-of-range values saturate (the behaviour
/// of float to integer casts) instead of wrapping into something dangerous.
fn scaled_i16(value: f32, per_unit: f32) -> i16 {
    (value * per_unit).round() as i16
}

fn scaled_u8(value: f32, per_unit: f32) -> u8 {
    (value * per_unit).round() as u8
}

impl SimulationParameters {
    pub(super) fn encode_into(&self, out: &mut Vec<u8>) {
        out.extend(scaled_i16(self.wind_speed.0, 1000.0).to_le_bytes());
        out.extend(scaled_i16(self.grade.0, 100.0).to_le_bytes());
        out.push(scaled_u8(self.rolling_resistance, 10_000.0));
        out.push(scaled_u8(self.wind_resistance, 100.0));
    }

    pub(super) fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        Ok(Self {
            wind_speed: MetresPerSecond(f32::from(reader.i16()?) / 1000.0),
            grade: GradePercent(f32::from(reader.i16()?) / 100.0),
            rolling_resistance: f32::from(reader.u8()?) / 10_000.0,
            wind_resistance: f32::from(reader.u8()?) / 100.0,
        })
    }
}

/// A command for the control point. Coach uses this subset of the standard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ControlPointCommand {
    /// Ask for the right to control the machine.
    RequestControl,
    /// Return every control setting to its default. Ends control permission.
    Reset,
    /// Brake at this level.
    SetTargetResistance(TargetResistance),
    /// Hold this power (ERG mode).
    SetTargetPower(Watts),
    /// Start or resume the training session.
    StartOrResume,
    /// Stop or pause it.
    StopOrPause(StopOrPause),
    /// Simulate a road.
    SetSimulation(SimulationParameters),
}

impl ControlPointCommand {
    /// The op code, which the response repeats.
    #[must_use]
    pub fn op_code(&self) -> u8 {
        match self {
            Self::RequestControl => op_code::REQUEST_CONTROL,
            Self::Reset => op_code::RESET,
            Self::SetTargetResistance(_) => op_code::SET_TARGET_RESISTANCE,
            Self::SetTargetPower(_) => op_code::SET_TARGET_POWER,
            Self::StartOrResume => op_code::START_OR_RESUME,
            Self::StopOrPause(_) => op_code::STOP_OR_PAUSE,
            Self::SetSimulation(_) => op_code::SET_SIMULATION,
        }
    }

    /// The bytes to write.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![self.op_code()];
        match self {
            Self::RequestControl | Self::Reset | Self::StartOrResume => {}
            Self::SetTargetResistance(level) => level.encode_into(&mut out),
            Self::SetTargetPower(watts) => out.extend(watts.0.to_le_bytes()),
            Self::StopOrPause(which) => out.push(which.code()),
            Self::SetSimulation(parameters) => parameters.encode_into(&mut out),
        }
        out
    }

    /// Decodes a written command: what a machine does, used by the simulator.
    ///
    /// # Errors
    ///
    /// If truncated, or the op code or parameter is not one Coach knows.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        Ok(match r.u8()? {
            op_code::REQUEST_CONTROL => Self::RequestControl,
            op_code::RESET => Self::Reset,
            op_code::SET_TARGET_RESISTANCE => {
                Self::SetTargetResistance(TargetResistance::read(&mut r)?)
            }
            op_code::SET_TARGET_POWER => Self::SetTargetPower(Watts(r.i16()?)),
            op_code::START_OR_RESUME => Self::StartOrResume,
            op_code::STOP_OR_PAUSE => Self::StopOrPause(StopOrPause::from_code(r.u8()?)?),
            op_code::SET_SIMULATION => Self::SetSimulation(SimulationParameters::read(&mut r)?),
            other => {
                return Err(CodecError::Invalid {
                    field: "control point op code",
                    value: other.into(),
                });
            }
        })
    }
}

/// Outcome of a control point procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultCode {
    /// Done.
    Success,
    /// The machine does not implement the op code.
    NotSupported,
    /// The parameter is malformed or out of range.
    InvalidParameter,
    /// The machine could not do it.
    OperationFailed,
    /// Control has not been granted to this client.
    ControlNotPermitted,
    /// A value the standard reserves.
    Reserved(u8),
}

impl ResultCode {
    fn from_code(code: u8) -> Self {
        match code {
            0x01 => Self::Success,
            0x02 => Self::NotSupported,
            0x03 => Self::InvalidParameter,
            0x04 => Self::OperationFailed,
            0x05 => Self::ControlNotPermitted,
            other => Self::Reserved(other),
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::Success => 0x01,
            Self::NotSupported => 0x02,
            Self::InvalidParameter => 0x03,
            Self::OperationFailed => 0x04,
            Self::ControlNotPermitted => 0x05,
            Self::Reserved(code) => code,
        }
    }
}

/// A response indicated on the control point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlPointResponse {
    /// Op code of the command being answered.
    pub request: u8,
    /// Outcome.
    pub result: ResultCode,
    /// Extra bytes, used by procedures Coach does not call.
    pub parameter: Vec<u8>,
}

impl ControlPointResponse {
    /// Decodes an indication.
    ///
    /// # Errors
    ///
    /// If truncated or not a response.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        let code = r.u8()?;
        if code != op_code::RESPONSE {
            return Err(CodecError::Invalid {
                field: "response op code",
                value: code.into(),
            });
        }
        Ok(Self {
            request: r.u8()?,
            result: ResultCode::from_code(r.u8()?),
            parameter: r.rest().to_vec(),
        })
    }

    /// The bytes a machine indicates, used by the simulator.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![op_code::RESPONSE, self.request, self.result.code()];
        out.extend_from_slice(&self.parameter);
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn road() -> SimulationParameters {
        SimulationParameters {
            wind_speed: MetresPerSecond(-2.5),
            grade: GradePercent(5.25),
            rolling_resistance: 0.004,
            wind_resistance: 0.51,
        }
    }

    #[test]
    fn encodings() {
        use ControlPointCommand as C;
        let cases: [(C, &[u8]); 7] = [
            (C::RequestControl, &[0x00]),
            (C::Reset, &[0x01]),
            (C::SetTargetPower(Watts(250)), &[0x05, 0xFA, 0x00]),
            (C::StartOrResume, &[0x07]),
            (C::StopOrPause(StopOrPause::Stop), &[0x08, 0x01]),
            (C::StopOrPause(StopOrPause::Pause), &[0x08, 0x02]),
            (
                C::SetSimulation(road()),
                &[0x11, 0x3C, 0xF6, 0x0D, 0x02, 40, 51],
            ),
        ];
        for (command, bytes) in cases {
            assert_eq!(command.encode(), bytes);
            assert_eq!(C::parse(bytes).unwrap(), command);
        }
    }

    #[test]
    fn out_of_range_values_saturate() {
        let extreme = SimulationParameters {
            wind_speed: MetresPerSecond(1000.0),
            grade: GradePercent(-1000.0),
            rolling_resistance: 1.0,
            wind_resistance: -1.0,
        };
        let bytes = ControlPointCommand::SetSimulation(extreme).encode();
        assert_eq!(bytes, [0x11, 0xFF, 0x7F, 0x00, 0x80, 0xFF, 0x00]);
    }

    #[test]
    fn responses_round_trip() {
        for code in 0..=7u8 {
            let bytes = [0x80, 0x05, code];
            let response = ControlPointResponse::parse(&bytes).unwrap();
            assert_eq!(response.request, op_code::SET_TARGET_POWER);
            assert_eq!(response.encode(), bytes);
        }
        assert_eq!(
            ControlPointResponse::parse(&[0x80, 0x00, 0x05])
                .unwrap()
                .result,
            ResultCode::ControlNotPermitted
        );
        assert!(ControlPointResponse::parse(&[0x05, 0, 1]).is_err());
        assert!(ControlPointResponse::parse(&[0x80, 0]).is_err());
    }

    #[test]
    fn bad_commands_are_errors() {
        for data in [&[][..], &[0x05, 1], &[0x08, 3], &[0x11, 0, 0], &[0x42]] {
            assert!(ControlPointCommand::parse(data).is_err(), "{data:?}");
        }
    }
}
