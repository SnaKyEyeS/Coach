//! What a trainer can be asked to do.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::units::Watts;

/// How hard a trainer brakes, in percent of what it can do: 0 is the least,
/// 100 the most. Trainers count levels in units of their own; the control
/// protocol translates.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct ResistanceLevel(f32);

impl ResistanceLevel {
    /// The level nearest to `percent` that exists; the least for NaN.
    #[must_use]
    pub fn percent(percent: f32) -> Self {
        Self(if percent.is_nan() {
            0.0
        } else {
            percent.clamp(0.0, 100.0)
        })
    }

    /// From 0 to 100.
    #[must_use]
    pub fn as_percent(self) -> f32 {
        self.0
    }
}

/// Something for a trainer to hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Load {
    /// A power, whatever the cadence (ERG).
    Power(Watts),
    /// A road: gradient, wind, rolling and air resistance. The power follows
    /// from the speed of the wheel.
    Road(SimulationParameters),
    /// A fixed setting of the brake.
    Level(ResistanceLevel),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_stay_within_the_scale() {
        for (given, kept) in [
            (-3.0, 0.0),
            (f32::NAN, 0.0),
            (42.5, 42.5),
            (f32::INFINITY, 100.0),
        ] {
            assert_eq!(ResistanceLevel::percent(given).as_percent(), kept);
        }
    }
}
