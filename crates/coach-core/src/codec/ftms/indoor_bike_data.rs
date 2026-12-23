//! Indoor Bike Data (`0x2AD2`).

use super::super::{CodecError, Reader};
use crate::sample::Reading;
use crate::units::{Bpm, MetresPerSecond, Rpm, Watts};

/// Inverted: instantaneous speed is present when this bit is **clear**.
const MORE_DATA: u16 = 1 << 0;
const AVERAGE_SPEED: u16 = 1 << 1;
const CADENCE: u16 = 1 << 2;
const AVERAGE_CADENCE: u16 = 1 << 3;
const DISTANCE: u16 = 1 << 4;
const RESISTANCE: u16 = 1 << 5;
const POWER: u16 = 1 << 6;
const AVERAGE_POWER: u16 = 1 << 7;
const ENERGY: u16 = 1 << 8;
const HEART_RATE: u16 = 1 << 9;
const METABOLIC_EQUIVALENT: u16 = 1 << 10;
const ELAPSED_TIME: u16 = 1 << 11;
const REMAINING_TIME: u16 = 1 << 12;

/// Width of every optional field other than the resistance level.
const FIXED_WIDTHS: [(u16, usize); 12] = [
    (MORE_DATA, 2),
    (AVERAGE_SPEED, 2),
    (CADENCE, 2),
    (AVERAGE_CADENCE, 2),
    (DISTANCE, 3),
    (POWER, 2),
    (AVERAGE_POWER, 2),
    (ENERGY, 5),
    (HEART_RATE, 1),
    (METABOLIC_EQUIVALENT, 1),
    (ELAPSED_TIME, 2),
    (REMAINING_TIME, 2),
];

/// The expended energy triple. A value of all ones means not available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpendedEnergy {
    /// kcal since the start of the training session.
    pub total: u16,
    /// kcal per hour.
    pub per_hour: u16,
    /// kcal per minute.
    pub per_minute: u8,
}

/// A decoded Indoor Bike Data notification. A machine may spread one record
/// over several notifications, each with its own flags, so every field is
/// optional.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IndoorBikeData {
    /// The flags field as received.
    pub flags: u16,
    /// Speed in units of 0.01 km/h.
    pub instantaneous_speed: Option<u16>,
    /// Average speed, same unit.
    pub average_speed: Option<u16>,
    /// Cadence in units of 0.5 rpm.
    pub instantaneous_cadence: Option<u16>,
    /// Average cadence, same unit.
    pub average_cadence: Option<u16>,
    /// Distance in metres since the start of the session.
    pub total_distance: Option<u32>,
    /// Resistance level, raw.
    pub resistance_level: Option<i16>,
    /// Power in watts.
    pub instantaneous_power: Option<i16>,
    /// Average power in watts.
    pub average_power: Option<i16>,
    /// Expended energy.
    pub energy: Option<ExpendedEnergy>,
    /// Heart rate in bpm.
    pub heart_rate: Option<u8>,
    /// Metabolic equivalent in units of 0.1.
    pub metabolic_equivalent: Option<u8>,
    /// Elapsed time in seconds.
    pub elapsed_time: Option<u16>,
    /// Remaining time in seconds.
    pub remaining_time: Option<u16>,
}

/// Whether the resistance level takes one byte rather than two.
///
// UNVERIFIED: the current GATT Specification Supplement says uint8, the
// original definition (and, as far as known, the trainers on the market) sint16.
// Every other width is fixed, so the payload length settles it: exactly one
// byte left over for the resistance level means uint8.
fn resistance_is_one_byte(flags: u16, len: usize) -> bool {
    let others: usize = FIXED_WIDTHS
        .iter()
        .filter(|&&(bit, _)| (flags & bit != 0) != (bit == MORE_DATA))
        .map(|&(_, width)| width)
        .sum();
    len == 2 + others + 1
}

fn energy(reader: &mut Reader<'_>) -> Result<ExpendedEnergy, CodecError> {
    Ok(ExpendedEnergy {
        total: reader.u16()?,
        per_hour: reader.u16()?,
        per_minute: reader.u8()?,
    })
}

impl IndoorBikeData {
    /// Decodes a notification.
    ///
    /// # Errors
    ///
    /// [`CodecError::Truncated`] if a field announced by the flags is cut short.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        let flags = r.u16()?;
        let has = |bit: u16| flags & bit != 0;
        let one_byte = resistance_is_one_byte(flags, data.len());
        Ok(Self {
            flags,
            instantaneous_speed: r.optional(!has(MORE_DATA), Reader::u16)?,
            average_speed: r.optional(has(AVERAGE_SPEED), Reader::u16)?,
            instantaneous_cadence: r.optional(has(CADENCE), Reader::u16)?,
            average_cadence: r.optional(has(AVERAGE_CADENCE), Reader::u16)?,
            total_distance: r.optional(has(DISTANCE), Reader::u24)?,
            resistance_level: r.optional(has(RESISTANCE), |r| {
                if one_byte {
                    r.u8().map(i16::from)
                } else {
                    r.i16()
                }
            })?,
            instantaneous_power: r.optional(has(POWER), Reader::i16)?,
            average_power: r.optional(has(AVERAGE_POWER), Reader::i16)?,
            energy: r.optional(has(ENERGY), energy)?,
            heart_rate: r.optional(has(HEART_RATE), Reader::u8)?,
            metabolic_equivalent: r.optional(has(METABOLIC_EQUIVALENT), Reader::u8)?,
            elapsed_time: r.optional(has(ELAPSED_TIME), Reader::u16)?,
            remaining_time: r.optional(has(REMAINING_TIME), Reader::u16)?,
        })
    }

    /// Power, cadence, speed and heart rate, as present. A heart rate of zero
    /// means the machine has none to give.
    #[must_use]
    pub fn readings(&self) -> Vec<Reading> {
        let power = self.instantaneous_power.map(|w| Reading::Power(Watts(w)));
        let cadence = self
            .instantaneous_cadence
            .map(|raw| Reading::Cadence(Rpm(f32::from(raw) / 2.0)));
        let speed = self
            .instantaneous_speed
            .map(|raw| Reading::Speed(MetresPerSecond(f32::from(raw) / 360.0)));
        let heart_rate = self
            .heart_rate
            .filter(|&bpm| bpm > 0)
            .map(|bpm| Reading::HeartRate(Bpm(bpm.into())));
        [power, cadence, speed, heart_rate]
            .into_iter()
            .flatten()
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn parse(data: &[u8]) -> IndoorBikeData {
        IndoorBikeData::parse(data).unwrap()
    }

    #[test]
    fn typical_trainer_packet() {
        // Speed, cadence and power.
        let m = parse(&[0x44, 0x00, 0x10, 0x0E, 0xB4, 0x00, 0xFA, 0x00]);
        assert_eq!(
            m.readings(),
            [
                Reading::Power(Watts(250)),
                Reading::Cadence(Rpm(90.0)),
                Reading::Speed(MetresPerSecond(10.0)),
            ]
        );
    }

    #[test]
    fn more_data_bit_removes_the_speed() {
        let m = parse(&[0x41, 0x00, 0xFA, 0x00]);
        assert_eq!(m.instantaneous_speed, None);
        assert_eq!(m.instantaneous_power, Some(250));
    }

    /// Each field alone and all together, so that every offset is exercised.
    #[test]
    fn every_combination_of_optional_fields() {
        let fields: [(u16, &[u8]); 13] = [
            (MORE_DATA, &[0x10, 0x0E]),
            (AVERAGE_SPEED, &[0x08, 0x07]),
            (CADENCE, &[0xB4, 0x00]),
            (AVERAGE_CADENCE, &[0xAA, 0x00]),
            (DISTANCE, &[0x01, 0x02, 0x03]),
            (RESISTANCE, &[0x32, 0x00]),
            (POWER, &[0xFA, 0x00]),
            (AVERAGE_POWER, &[0xC8, 0x00]),
            (ENERGY, &[100, 0, 0x20, 0x03, 13]),
            (HEART_RATE, &[150]),
            (METABOLIC_EQUIVALENT, &[85]),
            (ELAPSED_TIME, &[0x3C, 0x00]),
            (REMAINING_TIME, &[0x78, 0x00]),
        ];
        for combination in 0..(1u32 << fields.len()) {
            let present = |i: usize| combination & (1 << i) != 0;
            // For bit 0 "present" refers to the field, not to the flag.
            let flags = fields
                .iter()
                .enumerate()
                .filter(|&(i, &(bit, _))| present(i) != (bit == MORE_DATA))
                .fold(0, |acc, (_, &(bit, _))| acc | bit);
            let mut data = flags.to_le_bytes().to_vec();
            for (i, (_, bytes)) in fields.iter().enumerate() {
                if present(i) {
                    data.extend_from_slice(bytes);
                }
            }
            let expected = IndoorBikeData {
                flags,
                instantaneous_speed: present(0).then_some(3600),
                average_speed: present(1).then_some(1800),
                instantaneous_cadence: present(2).then_some(180),
                average_cadence: present(3).then_some(170),
                total_distance: present(4).then_some(0x03_0201),
                resistance_level: present(5).then_some(50),
                instantaneous_power: present(6).then_some(250),
                average_power: present(7).then_some(200),
                energy: present(8).then_some(ExpendedEnergy {
                    total: 100,
                    per_hour: 800,
                    per_minute: 13,
                }),
                heart_rate: present(9).then_some(150),
                metabolic_equivalent: present(10).then_some(85),
                elapsed_time: present(11).then_some(60),
                remaining_time: present(12).then_some(120),
            };
            assert_eq!(parse(&data), expected, "flags {flags:#06x}");
        }
    }

    #[test]
    fn one_byte_resistance_level_is_told_apart_by_length() {
        let flags = (RESISTANCE | POWER | MORE_DATA).to_le_bytes();
        let m = parse(&[flags[0], flags[1], 40, 0xFA, 0x00]);
        assert_eq!(m.resistance_level, Some(40));
        assert_eq!(m.instantaneous_power, Some(250));
    }

    #[test]
    fn truncated_payloads_are_errors() {
        for data in [&[][..], &[0], &[0, 0], &[0x40, 0x00, 1, 2, 3]] {
            assert!(IndoorBikeData::parse(data).is_err(), "{data:?}");
        }
    }
}
