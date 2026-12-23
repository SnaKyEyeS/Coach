//! Battery Level (`0x2A19`).

use super::{CodecError, Reader};

/// Battery charge in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryLevel {
    /// 0 to 100.
    pub percent: u8,
}

impl BatteryLevel {
    /// Decodes the characteristic value.
    ///
    /// # Errors
    ///
    /// If empty, or above 100 %.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let percent = Reader::new(data).u8()?;
        if percent > 100 {
            return Err(CodecError::Invalid {
                field: "battery level",
                value: percent.into(),
            });
        }
        Ok(Self { percent })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range() {
        assert_eq!(BatteryLevel::parse(&[87]), Ok(BatteryLevel { percent: 87 }));
        assert!(BatteryLevel::parse(&[101]).is_err());
        assert!(BatteryLevel::parse(&[]).is_err());
    }
}
