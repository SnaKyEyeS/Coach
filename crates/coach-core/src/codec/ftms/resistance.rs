//! Resistance levels: how far the brake of a machine is closed, in a unit of
//! its own.

use super::super::{CodecError, Reader};

/// Parameter of "Set Target Resistance Level", in tenths of the machine's unit.
///
/// Its width on the wire is not settled: published clients of the standard
/// write one unsigned byte or a signed 16-bit number. Unverified on a real
/// trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetResistance {
    /// The level, in tenths.
    pub tenths: i16,
    /// Whether it is written with 16 bits.
    pub is_wide: bool,
}

impl TargetResistance {
    pub(super) fn encode_into(self, out: &mut Vec<u8>) {
        match u8::try_from(self.tenths) {
            Ok(byte) if !self.is_wide => out.push(byte),
            _ => out.extend(self.tenths.to_le_bytes()),
        }
    }

    pub(super) fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        let is_wide = reader.remaining() > 1;
        Ok(Self {
            tenths: if is_wide {
                reader.i16()?
            } else {
                reader.u8()?.into()
            },
            is_wide,
        })
    }
}

/// The resistance levels a machine accepts, in tenths of its unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedResistanceRange {
    /// Lightest level.
    pub minimum: i16,
    /// Heaviest level.
    pub maximum: i16,
    /// Step between levels.
    pub increment: i16,
}

impl Default for SupportedResistanceRange {
    /// For a machine that does not say. Kept low: too light is only useless.
    fn default() -> Self {
        Self {
            minimum: 0,
            maximum: 100,
            increment: 1,
        }
    }
}

impl SupportedResistanceRange {
    /// Decodes the Supported Resistance Level Range (`0x2AD6`), which exists
    /// with fields of 16 bits and of 8 bits.
    ///
    /// # Errors
    /// If it is truncated, or the range is empty.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        let (minimum, maximum, increment) = if data.len() == 3 {
            (r.u8()?.into(), r.u8()?.into(), r.u8()?.into())
        } else {
            (r.i16()?, r.i16()?, r.i16()?)
        };
        if minimum >= maximum {
            return Err(CodecError::Invalid {
                field: "highest resistance level",
                value: maximum.unsigned_abs().into(),
            });
        }
        Ok(Self {
            minimum,
            maximum,
            increment: increment.max(1),
        })
    }

    /// The level that is `share` (0 to 1) of the way from the lightest to the
    /// heaviest; between two steps, the lighter. It is written as a byte where
    /// every level of the machine fits in one.
    #[must_use]
    pub fn at(self, share: f32) -> TargetResistance {
        let increment = f32::from(self.increment);
        let steps = (self.span() * share.clamp(0.0, 1.0) / increment).floor();
        TargetResistance {
            tenths: (f32::from(self.minimum) + steps * increment) as i16,
            is_wide: self.minimum < 0 || self.maximum > u8::MAX.into(),
        }
    }

    /// The inverse of [`at`](Self::at): what a machine makes of a level. `None`
    /// if it is out of the range.
    #[must_use]
    pub fn share_of(self, target: TargetResistance) -> Option<f32> {
        (self.minimum..=self.maximum)
            .contains(&target.tenths)
            .then(|| (f32::from(target.tenths) - f32::from(self.minimum)) / self.span())
    }

    fn span(self) -> f32 {
        f32::from(self.maximum) - f32::from(self.minimum)
    }
}

#[cfg(test)]
mod tests {
    use super::super::ControlPointCommand;
    use super::*;

    #[test]
    fn a_share_is_translated_to_the_machines_scale() -> Result<(), CodecError> {
        let narrow = SupportedResistanceRange::parse(&[0, 0, 200, 0, 10, 0])?;
        let wide = SupportedResistanceRange::parse(&[0, 0, 0xE8, 0x03, 1, 0])?;
        let short = SupportedResistanceRange::parse(&[10, 110, 1])?;
        for (range, share, bytes) in [
            (narrow, 0.5, &[0x04, 100][..]),
            // Between two steps: the lighter one.
            (narrow, 0.54, &[0x04, 100]),
            (narrow, 1.0, &[0x04, 200]),
            (wide, 0.5, &[0x04, 0xF4, 0x01]),
            (short, 0.0, &[0x04, 10]),
            (SupportedResistanceRange::default(), 1.0, &[0x04, 100]),
        ] {
            let command = ControlPointCommand::SetTargetResistance(range.at(share));
            assert_eq!(command.encode(), bytes);
            assert_eq!(ControlPointCommand::parse(bytes)?, command);
        }
        Ok(())
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(SupportedResistanceRange::parse(&[]).is_err());
        assert!(SupportedResistanceRange::parse(&[5, 0, 5, 0, 1, 0]).is_err());
        assert!(ControlPointCommand::parse(&[0x04]).is_err());
        let too_much = TargetResistance {
            tenths: 101,
            is_wide: false,
        };
        let range = SupportedResistanceRange::default();
        assert_eq!(range.share_of(too_much), None);
        assert_eq!(range.share_of(range.at(0.5)), Some(0.5));
    }
}
