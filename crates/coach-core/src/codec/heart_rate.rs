//! Heart Rate Measurement (`0x2A37`).

use super::{CodecError, Reader};
use crate::sample::Reading;
use crate::units::Bpm;

const FORMAT_U16: u8 = 1 << 0;
const CONTACT_DETECTED: u8 = 1 << 1;
const CONTACT_SUPPORTED: u8 = 1 << 2;
const ENERGY_PRESENT: u8 = 1 << 3;
const RR_PRESENT: u8 = 1 << 4;

/// Whether the sensor touches the skin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensorContact {
    /// The sensor cannot tell.
    NotSupported,
    /// No skin contact.
    NotDetected,
    /// Skin contact.
    Detected,
}

/// A decoded Heart Rate Measurement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeartRateMeasurement {
    /// The flags byte as received.
    pub flags: u8,
    /// Heart rate in beats per minute.
    pub bpm: u16,
    /// Skin contact.
    pub contact: SensorContact,
    /// Accumulated energy expended, raw.
    // UNVERIFIED: the GATT Specification Supplement YAML gives the unit as
    // joule, the Heart Rate Service text is remembered as kilojoule. Coach
    // does not use the value.
    pub energy_expended: Option<u16>,
    /// Beat-to-beat intervals in units of 1/1024 s, oldest first.
    pub rr_intervals: Vec<u16>,
}

impl HeartRateMeasurement {
    /// Decodes a notification.
    ///
    /// # Errors
    ///
    /// [`CodecError::Truncated`] if a field announced by the flags is cut short.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut reader = Reader::new(data);
        let flags = reader.u8()?;
        let bpm = if flags & FORMAT_U16 != 0 {
            reader.u16()?
        } else {
            u16::from(reader.u8()?)
        };
        let contact = match (flags & CONTACT_SUPPORTED, flags & CONTACT_DETECTED) {
            (0, _) => SensorContact::NotSupported,
            (_, 0) => SensorContact::NotDetected,
            _ => SensorContact::Detected,
        };
        let energy_expended = reader.optional(flags & ENERGY_PRESENT != 0, Reader::u16)?;
        let mut rr_intervals = Vec::new();
        if flags & RR_PRESENT != 0 {
            while reader.remaining() > 0 {
                rr_intervals.push(reader.u16()?);
            }
        }
        Ok(Self {
            flags,
            bpm,
            contact,
            energy_expended,
            rr_intervals,
        })
    }

    /// The beat-to-beat intervals in milliseconds, oldest first.
    #[must_use]
    pub fn rr_intervals_ms(&self) -> Vec<f32> {
        self.rr_intervals
            .iter()
            .map(|&raw| f32::from(raw) * 1000.0 / 1024.0)
            .collect()
    }

    /// The values to record. A strap that reports no skin contact, or a rate
    /// of zero, has not measured anything: nothing is returned for it.
    #[must_use]
    pub fn readings(&self) -> Vec<Reading> {
        if self.bpm == 0 || self.contact == SensorContact::NotDetected {
            return Vec::new();
        }
        let mut readings = vec![Reading::HeartRate(Bpm(self.bpm))];
        if !self.rr_intervals.is_empty() {
            readings.push(Reading::RrIntervals(self.rr_intervals_ms()));
        }
        readings
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn parse(data: &[u8]) -> HeartRateMeasurement {
        HeartRateMeasurement::parse(data).unwrap()
    }

    #[test]
    fn eight_bit_rate_without_extras() {
        let m = parse(&[0x00, 142]);
        assert_eq!(m.bpm, 142);
        assert_eq!(m.contact, SensorContact::NotSupported);
        assert_eq!(m.energy_expended, None);
        assert!(m.rr_intervals.is_empty());
        assert_eq!(m.readings(), [Reading::HeartRate(Bpm(142))]);
    }

    #[test]
    fn sixteen_bit_rate_with_energy_and_intervals() {
        let m = parse(&[0x1F, 0x2C, 0x01, 0x10, 0x27, 0x00, 0x04, 0x00, 0x02]);
        assert_eq!(m.bpm, 300);
        assert_eq!(m.contact, SensorContact::Detected);
        assert_eq!(m.energy_expended, Some(10_000));
        assert_eq!(m.rr_intervals, [1024, 512]);
        assert_eq!(m.rr_intervals_ms(), [1000.0, 500.0]);
    }

    #[test]
    fn intervals_follow_the_rate_directly_without_energy() {
        let m = parse(&[0x16, 60, 0x00, 0x04]);
        assert_eq!(m.rr_intervals, [1024]);
        assert_eq!(
            m.readings(),
            [
                Reading::HeartRate(Bpm(60)),
                Reading::RrIntervals(vec![1000.0])
            ]
        );
    }

    #[test]
    fn lost_contact_and_zero_rate_give_no_reading() {
        let m = parse(&[0x04, 80]);
        assert_eq!(m.contact, SensorContact::NotDetected);
        assert!(m.readings().is_empty());
        assert!(parse(&[0x00, 0]).readings().is_empty());
    }

    #[test]
    fn truncated_payloads_are_errors() {
        for data in [
            &[][..],
            &[0x00],
            &[0x01, 1],
            &[0x08, 60, 1],
            &[0x10, 60, 1],
            &[0x10, 60, 0, 4, 1],
        ] {
            assert!(
                matches!(
                    HeartRateMeasurement::parse(data),
                    Err(CodecError::Truncated { .. })
                ),
                "{data:?}"
            );
        }
    }
}
