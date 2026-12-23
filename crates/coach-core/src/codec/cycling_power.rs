//! Cycling Power Measurement (`0x2A63`) and Feature (`0x2A65`), laid out as in
//! the GATT Specification Supplement.

use super::{CodecError, Reader};
use crate::sample::{PowerBalance, Reading};
use crate::units::Watts;

pub use crate::sample::BalanceReference;

const BALANCE_PRESENT: u16 = 1 << 0;
const BALANCE_REFERENCE_LEFT: u16 = 1 << 1;
const TORQUE_PRESENT: u16 = 1 << 2;
const TORQUE_FROM_CRANK: u16 = 1 << 3;
const WHEEL_PRESENT: u16 = 1 << 4;
const CRANK_PRESENT: u16 = 1 << 5;
const EXTREME_FORCE_PRESENT: u16 = 1 << 6;
const EXTREME_TORQUE_PRESENT: u16 = 1 << 7;
const EXTREME_ANGLES_PRESENT: u16 = 1 << 8;
const TOP_DEAD_SPOT_PRESENT: u16 = 1 << 9;
const BOTTOM_DEAD_SPOT_PRESENT: u16 = 1 << 10;
const ENERGY_PRESENT: u16 = 1 << 11;
const OFFSET_COMPENSATION: u16 = 1 << 12;

/// What the accumulated torque is measured on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TorqueSource {
    /// Wheel.
    Wheel,
    /// Crank.
    Crank,
}

/// Cumulative wheel revolutions and the time of the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheelRevolutionData {
    /// Revolutions since an arbitrary origin.
    pub cumulative_revolutions: u32,
    /// Time of the last revolution, in units of 1/2048 s, wrapping.
    pub last_event_time: u16,
}

/// Cumulative crank revolutions and the time of the last one. Feed it to a
/// [`CadenceTracker`](super::cadence::CadenceTracker).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrankRevolutionData {
    /// Revolutions since an arbitrary origin, wrapping.
    pub cumulative_revolutions: u16,
    /// Time of the last revolution, in units of 1/1024 s, wrapping.
    pub last_event_time: u16,
}

/// Largest and smallest value over a revolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extremes {
    /// Maximum (force in N, torque in 1/32 N m).
    pub maximum: i16,
    /// Minimum, same unit.
    pub minimum: i16,
}

/// Crank angles of the extremes, in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtremeAngles {
    /// Angle of the maximum.
    pub maximum: u16,
    /// Angle of the minimum.
    pub minimum: u16,
}

/// A decoded Cycling Power Measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CyclingPowerMeasurement {
    /// The flags field as received.
    pub flags: u16,
    /// Power in watts.
    pub instantaneous_power: i16,
    /// Balance in units of 0.5 %.
    pub pedal_power_balance: Option<u8>,
    /// Which leg the balance refers to.
    pub balance_reference: BalanceReference,
    /// Accumulated torque in units of 1/32 N m, wrapping.
    pub accumulated_torque: Option<u16>,
    /// What the torque is measured on.
    pub torque_source: TorqueSource,
    /// Wheel revolutions.
    pub wheel: Option<WheelRevolutionData>,
    /// Crank revolutions.
    pub crank: Option<CrankRevolutionData>,
    /// Extreme forces, in newtons.
    pub extreme_force: Option<Extremes>,
    /// Extreme torques, in 1/32 N m.
    pub extreme_torque: Option<Extremes>,
    /// Angles of the extremes.
    pub extreme_angles: Option<ExtremeAngles>,
    /// Top dead spot angle, degrees.
    pub top_dead_spot_angle: Option<u16>,
    /// Bottom dead spot angle, degrees.
    pub bottom_dead_spot_angle: Option<u16>,
    /// Accumulated energy in kJ.
    pub accumulated_energy: Option<u16>,
    /// The offset compensation indicator flag.
    pub offset_compensation_indicator: bool,
}

fn wheel(reader: &mut Reader<'_>) -> Result<WheelRevolutionData, CodecError> {
    Ok(WheelRevolutionData {
        cumulative_revolutions: reader.u32()?,
        last_event_time: reader.u16()?,
    })
}

fn crank(reader: &mut Reader<'_>) -> Result<CrankRevolutionData, CodecError> {
    Ok(CrankRevolutionData {
        cumulative_revolutions: reader.u16()?,
        last_event_time: reader.u16()?,
    })
}

fn extremes(reader: &mut Reader<'_>) -> Result<Extremes, CodecError> {
    Ok(Extremes {
        maximum: reader.i16()?,
        minimum: reader.i16()?,
    })
}

/// Two 12-bit values packed in three bytes, the maximum in the low bits.
fn angles(reader: &mut Reader<'_>) -> Result<ExtremeAngles, CodecError> {
    let packed = reader.u24()?;
    Ok(ExtremeAngles {
        maximum: (packed & 0x0FFF) as u16,
        minimum: ((packed >> 12) & 0x0FFF) as u16,
    })
}

impl CyclingPowerMeasurement {
    /// Decodes a notification.
    ///
    /// # Errors
    ///
    /// [`CodecError::Truncated`] if a field announced by the flags is cut short.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        let flags = r.u16()?;
        let has = |bit: u16| flags & bit != 0;
        // Field order is the order of the standard: every offset depends on
        // the fields before it.
        Ok(Self {
            flags,
            instantaneous_power: r.i16()?,
            pedal_power_balance: r.optional(has(BALANCE_PRESENT), Reader::u8)?,
            balance_reference: if has(BALANCE_REFERENCE_LEFT) {
                BalanceReference::Left
            } else {
                BalanceReference::Unknown
            },
            accumulated_torque: r.optional(has(TORQUE_PRESENT), Reader::u16)?,
            torque_source: if has(TORQUE_FROM_CRANK) {
                TorqueSource::Crank
            } else {
                TorqueSource::Wheel
            },
            wheel: r.optional(has(WHEEL_PRESENT), wheel)?,
            crank: r.optional(has(CRANK_PRESENT), crank)?,
            extreme_force: r.optional(has(EXTREME_FORCE_PRESENT), extremes)?,
            extreme_torque: r.optional(has(EXTREME_TORQUE_PRESENT), extremes)?,
            extreme_angles: r.optional(has(EXTREME_ANGLES_PRESENT), angles)?,
            top_dead_spot_angle: r.optional(has(TOP_DEAD_SPOT_PRESENT), Reader::u16)?,
            bottom_dead_spot_angle: r.optional(has(BOTTOM_DEAD_SPOT_PRESENT), Reader::u16)?,
            accumulated_energy: r.optional(has(ENERGY_PRESENT), Reader::u16)?,
            offset_compensation_indicator: has(OFFSET_COMPENSATION),
        })
    }

    /// The balance with the leg it refers to, so that an unknown reference is
    /// recorded as such rather than guessed or dropped.
    #[must_use]
    pub fn balance(&self) -> Option<PowerBalance> {
        self.pedal_power_balance.map(|raw| PowerBalance {
            percent: f32::from(raw) / 2.0,
            reference: self.balance_reference,
        })
    }

    /// Power and balance; no balance when there is no power to split (the
    /// pedals seen report 0 % left then). Cadence needs two measurements and comes from a
    /// [`CadenceTracker`](super::cadence::CadenceTracker).
    #[must_use]
    pub fn readings(&self) -> Vec<Reading> {
        let mut readings = vec![Reading::Power(Watts(self.instantaneous_power))];
        if self.instantaneous_power != 0 {
            readings.extend(self.balance().map(Reading::Balance));
        }
        readings
    }
}

/// The Cycling Power Feature bit field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CyclingPowerFeature(pub u32);

impl CyclingPowerFeature {
    const NAMES: [&'static str; 20] = [
        "pedal power balance",
        "accumulated torque",
        "wheel revolution data",
        "crank revolution data",
        "extreme magnitudes",
        "extreme angles",
        "top and bottom dead spot angles",
        "accumulated energy",
        "offset compensation indicator",
        "offset compensation",
        "measurement content masking",
        "multiple sensor locations",
        "crank length adjustment",
        "chain length adjustment",
        "chain weight adjustment",
        "span length adjustment",
        "torque based (else force based)",
        "instantaneous measurement direction",
        "factory calibration date",
        "enhanced offset compensation",
    ];

    /// Decodes the characteristic value.
    ///
    /// # Errors
    ///
    /// [`CodecError::Truncated`] if shorter than four bytes.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        Reader::new(data).u32().map(Self)
    }

    /// Names of the features whose bit is set.
    #[must_use]
    pub fn supported(&self) -> Vec<&'static str> {
        Self::NAMES
            .iter()
            .enumerate()
            .filter(|(bit, _)| self.0 & (1 << bit) != 0)
            .map(|(_, &name)| name)
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn parse(data: &[u8]) -> CyclingPowerMeasurement {
        CyclingPowerMeasurement::parse(data).unwrap()
    }

    /// Every optional field with its flag and its bytes, in wire order.
    fn fields() -> [(u16, Vec<u8>); 10] {
        [
            (BALANCE_PRESENT, vec![99]),
            (TORQUE_PRESENT, vec![0x40, 0x01]),
            (WHEEL_PRESENT, vec![1, 2, 3, 4, 5, 6]),
            (CRANK_PRESENT, vec![0x0A, 0x00, 0x00, 0x08]),
            (EXTREME_FORCE_PRESENT, vec![0x2C, 0x01, 0xF6, 0xFF]),
            (EXTREME_TORQUE_PRESENT, vec![0x40, 0x06, 0xC0, 0xFF]),
            (EXTREME_ANGLES_PRESENT, vec![0xBC, 0x3A, 0x12]),
            (TOP_DEAD_SPOT_PRESENT, vec![0x05, 0x00]),
            (BOTTOM_DEAD_SPOT_PRESENT, vec![0xB9, 0x00]),
            (ENERGY_PRESENT, vec![0x58, 0x02]),
        ]
    }

    fn check(flags: u16, m: &CyclingPowerMeasurement) {
        let on = |bit| flags & bit != 0;
        assert_eq!(m.instantaneous_power, -2);
        assert_eq!(m.pedal_power_balance, on(BALANCE_PRESENT).then_some(99));
        assert_eq!(m.accumulated_torque, on(TORQUE_PRESENT).then_some(320));
        assert_eq!(
            m.wheel,
            on(WHEEL_PRESENT).then_some(WheelRevolutionData {
                cumulative_revolutions: 0x0403_0201,
                last_event_time: 0x0605
            })
        );
        assert_eq!(
            m.crank,
            on(CRANK_PRESENT).then_some(CrankRevolutionData {
                cumulative_revolutions: 10,
                last_event_time: 2048
            })
        );
        assert_eq!(
            m.extreme_force,
            on(EXTREME_FORCE_PRESENT).then_some(Extremes {
                maximum: 300,
                minimum: -10
            })
        );
        assert_eq!(
            m.extreme_torque,
            on(EXTREME_TORQUE_PRESENT).then_some(Extremes {
                maximum: 1600,
                minimum: -64
            })
        );
        // The specification's own example: maximum 0xABC, minimum 0x123.
        assert_eq!(
            m.extreme_angles,
            on(EXTREME_ANGLES_PRESENT).then_some(ExtremeAngles {
                maximum: 0xABC,
                minimum: 0x123
            })
        );
        assert_eq!(
            m.top_dead_spot_angle,
            on(TOP_DEAD_SPOT_PRESENT).then_some(5)
        );
        assert_eq!(
            m.bottom_dead_spot_angle,
            on(BOTTOM_DEAD_SPOT_PRESENT).then_some(185)
        );
        assert_eq!(m.accumulated_energy, on(ENERGY_PRESENT).then_some(600));
    }

    #[test]
    fn every_combination_of_optional_fields() {
        let fields = fields();
        for combination in 0..(1u32 << fields.len()) {
            let chosen = fields
                .iter()
                .enumerate()
                .filter(|(i, _)| combination & (1 << i) != 0);
            let flags = chosen.clone().fold(0, |acc, (_, (bit, _))| acc | bit);
            let mut data = flags.to_le_bytes().to_vec();
            data.extend((-2i16).to_le_bytes());
            data.extend(chosen.flat_map(|(_, (_, bytes))| bytes.clone()));

            check(flags, &parse(&data));
            // Any missing byte is reported, not read past.
            for len in 0..data.len() {
                assert!(CyclingPowerMeasurement::parse(&data[..len]).is_err());
            }
        }
    }

    #[test]
    fn typical_pedal_packet_gives_power_and_left_balance() {
        let m = parse(&[0x23, 0x00, 0xFA, 0x00, 99, 0x0A, 0x00, 0x00, 0x04]);
        assert_eq!(
            m.readings(),
            [
                Reading::Power(Watts(250)),
                Reading::Balance(PowerBalance {
                    percent: 49.5,
                    reference: BalanceReference::Left
                })
            ]
        );
    }

    /// Consecutive notifications of a real power meter (Assioma PRO RS, left
    /// pedal, captured 2026-12-23): both cranks turned by hand, then stopped.
    #[test]
    fn a_real_pedal_capture() {
        use super::super::cadence::CadenceTracker;
        use crate::units::Instant;

        let packets: [(u64, [u8; 9]); 7] = [
            (22_478, [0x23, 0, 0x3c, 0, 0x96, 0x0a, 0x00, 0xd6, 0x2f]),
            (23_497, [0x23, 0, 0x48, 0, 0x7a, 0x0a, 0x00, 0xd6, 0x2f]),
            (24_456, [0x23, 0, 0x3e, 0, 0x6e, 0x0b, 0x00, 0xac, 0x38]),
            (25_507, [0x23, 0, 0x38, 0, 0x62, 0x0b, 0x00, 0xac, 0x38]),
            (26_468, [0x23, 0, 0x2f, 0, 0x5e, 0x0c, 0x00, 0x09, 0x41]),
            (34_477, [0x23, 0, 0x14, 0, 0x62, 0x0f, 0x00, 0xc0, 0x5a]),
            (35_468, [0x23, 0, 0x00, 0, 0x00, 0x10, 0x00, 0x65, 0x63]),
        ];
        let mut tracker = CadenceTracker::default();
        let mut watts = Vec::new();
        let mut shares = Vec::new();
        let mut cadences = Vec::new();
        for (at, packet) in packets {
            let m = parse(&packet);
            for reading in m.readings() {
                match reading {
                    Reading::Power(power) => watts.push(power.0),
                    Reading::Balance(balance) => {
                        assert_eq!(balance.reference, BalanceReference::Left);
                        shares.push(balance.percent);
                    }
                    other => assert_eq!(other, Reading::Power(Watts(0))),
                }
            }
            cadences.extend(
                tracker
                    .update(m.crank.unwrap(), Instant(at))
                    .map(|c| c.0.round()),
            );
        }
        assert_eq!(watts, [60, 72, 62, 56, 47, 20, 0]);
        // Nothing for the last packet: no power, no split.
        assert_eq!(shares, [75.0, 61.0, 55.0, 49.0, 47.0, 49.0]);
        assert_eq!(cadences, [27.0, 27.0, 29.0, 28.0, 28.0]);
    }

    #[test]
    fn the_feature_of_a_real_pedal() {
        let feature = CyclingPowerFeature::parse(&[0x09, 0x12, 0x11, 0x00]).unwrap();
        assert_eq!(
            feature.supported(),
            [
                "pedal power balance",
                "crank revolution data",
                "offset compensation",
                "crank length adjustment",
                "torque based (else force based)"
            ]
        );
    }

    #[test]
    fn balance_with_unknown_reference_is_kept_but_not_attributed() {
        let m = parse(&[0x01, 0x00, 100, 0, 104]);
        assert_eq!(m.pedal_power_balance, Some(104));
        let balance = m.balance().unwrap();
        assert_eq!(balance.reference, BalanceReference::Unknown);
        assert_eq!(balance.percent, 52.0);
        assert_eq!(balance.left(), None);
    }

    #[test]
    fn indicator_flags() {
        let m = parse(&[0x08, 0x10, 0, 0]);
        assert_eq!(m.torque_source, TorqueSource::Crank);
        assert!(m.offset_compensation_indicator);
    }

    #[test]
    fn feature_bits_are_named() {
        let feature = CyclingPowerFeature::parse(&[0x09, 0, 0, 0]).unwrap();
        assert_eq!(
            feature.supported(),
            ["pedal power balance", "crank revolution data"]
        );
        assert!(CyclingPowerFeature::parse(&[1, 2, 3]).is_err());
    }
}
