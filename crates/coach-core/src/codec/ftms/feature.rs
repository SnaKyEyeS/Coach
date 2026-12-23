//! What a machine supports: Fitness Machine Feature (`0x2ACC`) and Supported
//! Power Range (`0x2AD8`).

use super::super::{CodecError, Reader};
use crate::units::Watts;

const MACHINE: [&str; 17] = [
    "average speed",
    "cadence",
    "total distance",
    "inclination",
    "elevation gain",
    "pace",
    "step count",
    "resistance level",
    "stride count",
    "expended energy",
    "heart rate measurement",
    "metabolic equivalent",
    "elapsed time",
    "remaining time",
    "power measurement",
    "force on belt and power output",
    "user data retention",
];

const TARGETS: [&str; 17] = [
    "speed",
    "inclination",
    "resistance",
    "power",
    "heart rate",
    "expended energy",
    "step number",
    "stride number",
    "distance",
    "training time",
    "time in two heart rate zones",
    "time in three heart rate zones",
    "time in five heart rate zones",
    "indoor bike simulation",
    "wheel circumference",
    "spin down",
    "cadence",
];

const POWER_TARGET_BIT: u32 = 1 << 3;
const SIMULATION_BIT: u32 = 1 << 13;

fn set_names(bits: u32, names: &[&'static str]) -> Vec<&'static str> {
    names
        .iter()
        .enumerate()
        .filter(|(bit, _)| bits & (1 << bit) != 0)
        .map(|(_, &name)| name)
        .collect()
}

/// The two feature bit fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FitnessMachineFeature {
    /// What the machine reports.
    pub machine: u32,
    /// What can be commanded.
    pub target_settings: u32,
}

impl FitnessMachineFeature {
    /// Decodes the characteristic value.
    ///
    /// # Errors
    ///
    /// [`CodecError::Truncated`] if shorter than eight bytes.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        Ok(Self {
            machine: r.u32()?,
            target_settings: r.u32()?,
        })
    }

    /// Whether ERG mode is offered.
    #[must_use]
    pub fn supports_power_target(&self) -> bool {
        self.target_settings & POWER_TARGET_BIT != 0
    }

    /// Whether road simulation is offered.
    #[must_use]
    pub fn supports_simulation(&self) -> bool {
        self.target_settings & SIMULATION_BIT != 0
    }

    /// Names of the reported quantities.
    #[must_use]
    pub fn machine_features(&self) -> Vec<&'static str> {
        set_names(self.machine, &MACHINE)
    }

    /// Names of the commandable settings.
    #[must_use]
    pub fn target_features(&self) -> Vec<&'static str> {
        set_names(self.target_settings, &TARGETS)
    }
}

/// The range of target powers the machine accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedPowerRange {
    /// Smallest target.
    pub minimum: Watts,
    /// Largest target.
    pub maximum: Watts,
    /// Step between targets, in watts.
    pub increment: u16,
}

impl SupportedPowerRange {
    /// Decodes the characteristic value.
    ///
    /// # Errors
    ///
    /// [`CodecError::Truncated`] if shorter than six bytes.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader::new(data);
        Ok(Self {
            minimum: Watts(r.i16()?),
            maximum: Watts(r.i16()?),
            increment: r.u16()?,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn features() {
        let feature = FitnessMachineFeature::parse(&[0x02, 0x40, 0, 0, 0x08, 0x20, 0, 0]).unwrap();
        assert_eq!(feature.machine_features(), ["cadence", "power measurement"]);
        assert_eq!(
            feature.target_features(),
            ["power", "indoor bike simulation"]
        );
        assert!(feature.supports_power_target());
        assert!(feature.supports_simulation());
        assert!(FitnessMachineFeature::parse(&[0; 7]).is_err());
    }

    #[test]
    fn power_range() {
        let range = SupportedPowerRange::parse(&[0, 0, 0x08, 0x07, 1, 0]).unwrap();
        assert_eq!(
            range,
            SupportedPowerRange {
                minimum: Watts(0),
                maximum: Watts(1800),
                increment: 1
            }
        );
        assert!(SupportedPowerRange::parse(&[0; 5]).is_err());
    }
}
