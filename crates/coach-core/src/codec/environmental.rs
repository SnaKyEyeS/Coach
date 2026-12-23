//! Environmental Sensing: Temperature (`0x2A6E`).

use super::{CodecError, Reader};
use crate::sample::Reading;
use crate::units::Celsius;

/// Raw value meaning "not known".
const UNKNOWN: i16 = i16::MIN;

/// A decoded Temperature value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Temperature {
    /// Temperature in units of 0.01 °C; `0x8000` means not known.
    pub raw: i16,
}

impl Temperature {
    /// Decodes the characteristic value.
    ///
    /// # Errors
    ///
    /// [`CodecError::Truncated`] if shorter than two bytes.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        Reader::new(data).i16().map(|raw| Self { raw })
    }

    /// The temperature, if the sensor knows it.
    #[must_use]
    pub fn celsius(&self) -> Option<Celsius> {
        (self.raw != UNKNOWN).then(|| Celsius(f32::from(self.raw) / 100.0))
    }

    /// The value to record.
    #[must_use]
    pub fn readings(&self) -> Vec<Reading> {
        self.celsius()
            .map(Reading::Temperature)
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn hundredths_of_a_degree() {
        let t = Temperature::parse(&[0x66, 0x08]).unwrap();
        assert_eq!(t.celsius(), Some(Celsius(21.5)));
        let below = Temperature::parse(&(-550i16).to_le_bytes()).unwrap();
        assert_eq!(below.celsius(), Some(Celsius(-5.5)));
    }

    #[test]
    fn unknown_and_truncated() {
        let t = Temperature::parse(&[0x00, 0x80]).unwrap();
        assert_eq!(t.celsius(), None);
        assert!(t.readings().is_empty());
        assert!(Temperature::parse(&[1]).is_err());
    }
}
