//! The commands of the Fitness Machine control point: those of the core, and
//! the target resistance level, which the core does not know yet.

use coach_core::codec::ftms::ControlPointCommand;

use super::load::ResistanceLevel;

/// Op code of "Set Target Resistance Level".
pub(crate) const SET_RESISTANCE: u8 = 0x04;

/// A command as it is written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Command {
    /// One that the core encodes.
    Standard(ControlPointCommand),
    /// Set the target resistance level.
    Resistance(Tenths),
}

/// A resistance level in the trainer's own unit, in tenths.
///
/// Its width on the wire is not settled: published clients of the standard
/// write one unsigned byte or a signed 16-bit number. It is sent as a byte
/// where the trainer's highest level fits in one, else as 16 bits. Unverified
/// on a real trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tenths {
    pub(crate) value: i16,
    is_wide: bool,
}

impl From<ControlPointCommand> for Command {
    fn from(command: ControlPointCommand) -> Self {
        Self::Standard(command)
    }
}

impl Command {
    /// The op code, which the response repeats.
    pub(crate) fn op_code(self) -> u8 {
        match self {
            Self::Standard(command) => command.op_code(),
            Self::Resistance(_) => SET_RESISTANCE,
        }
    }

    /// The bytes to write.
    pub(crate) fn encode(self) -> Vec<u8> {
        match self {
            Self::Standard(command) => command.encode(),
            Self::Resistance(Tenths { value, is_wide }) => {
                let mut out = vec![SET_RESISTANCE];
                match u8::try_from(value) {
                    Ok(byte) if !is_wide => out.push(byte),
                    _ => out.extend(value.to_le_bytes()),
                }
                out
            }
        }
    }

    /// Decodes a written command: what a machine does, used by the simulator.
    pub(crate) fn parse(data: &[u8]) -> Option<Self> {
        match *data {
            [SET_RESISTANCE, level] => Some(Self::Resistance(Tenths {
                value: level.into(),
                is_wide: false,
            })),
            [SET_RESISTANCE, low, high] => Some(Self::Resistance(Tenths {
                value: i16::from_le_bytes([low, high]),
                is_wide: true,
            })),
            _ => ControlPointCommand::parse(data).ok().map(Self::Standard),
        }
    }
}

/// The resistance levels a trainer accepts, in tenths of its unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResistanceRange {
    pub(crate) minimum: i16,
    pub(crate) maximum: i16,
    increment: i16,
}

impl Default for ResistanceRange {
    /// For a trainer that does not say. Kept low: too light is only useless.
    fn default() -> Self {
        Self {
            minimum: 0,
            maximum: 100,
            increment: 1,
        }
    }
}

impl ResistanceRange {
    /// Decodes the Supported Resistance Level Range (`0x2AD6`), which exists
    /// with fields of 16 bits and of 8 bits. `None` if it makes no sense.
    pub(crate) fn parse(data: &[u8]) -> Option<Self> {
        let (minimum, maximum, increment) = match *data {
            [a, b, c, d, e, f, ..] => (
                i16::from_le_bytes([a, b]),
                i16::from_le_bytes([c, d]),
                i16::from_le_bytes([e, f]),
            ),
            [minimum, maximum, increment] => (minimum.into(), maximum.into(), increment.into()),
            _ => return None,
        };
        (minimum < maximum).then_some(Self {
            minimum,
            maximum,
            increment: increment.max(1),
        })
    }

    /// The command for a level.
    pub(crate) fn command(self, level: ResistanceLevel) -> Command {
        let span = f32::from(self.maximum) - f32::from(self.minimum);
        let increment = f32::from(self.increment);
        let steps = (span * level.as_percent() / 100.0 / increment).floor();
        let value = f32::from(self.minimum) + steps * increment;
        Command::Resistance(Tenths {
            value: value as i16,
            is_wide: self.minimum < 0 || self.maximum > u8::MAX.into(),
        })
    }

    /// The inverse, for the simulator.
    pub(crate) fn level(self, tenths: Tenths) -> Option<ResistanceLevel> {
        (self.minimum..=self.maximum)
            .contains(&tenths.value)
            .then(|| {
                let span = f32::from(self.maximum) - f32::from(self.minimum);
                let above = f32::from(tenths.value) - f32::from(self.minimum);
                ResistanceLevel::percent(above / span * 100.0)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_translated_to_the_trainers_scale() {
        let narrow = ResistanceRange::parse(&[0, 0, 200, 0, 10, 0]);
        let wide = ResistanceRange::parse(&[0, 0, 0xE8, 0x03, 1, 0]);
        let short = ResistanceRange::parse(&[10, 110, 1]);
        for (range, percent, bytes) in [
            (narrow, 50.0, &[0x04, 100][..]),
            // Between two steps: the lighter one.
            (narrow, 54.0, &[0x04, 100]),
            (narrow, 100.0, &[0x04, 200]),
            (wide, 50.0, &[0x04, 0xF4, 0x01]),
            (short, 0.0, &[0x04, 10]),
            (Some(ResistanceRange::default()), 100.0, &[0x04, 100]),
        ] {
            let command = range.map(|range| range.command(ResistanceLevel::percent(percent)));
            assert_eq!(command.map(Command::encode).as_deref(), Some(bytes));
            assert_eq!(Command::parse(bytes), command);
        }
    }

    #[test]
    fn nonsense_is_refused() {
        assert_eq!(ResistanceRange::parse(&[]), None);
        assert_eq!(ResistanceRange::parse(&[5, 0, 5, 0, 1, 0]), None);
        assert_eq!(Command::parse(&[SET_RESISTANCE]), None);
        let range = ResistanceRange::default();
        let too_much = Tenths {
            value: 101,
            is_wide: false,
        };
        assert_eq!(range.level(too_much), None);
    }
}
