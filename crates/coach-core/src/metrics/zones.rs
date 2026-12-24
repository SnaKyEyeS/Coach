//! Power zones.

use serde::{Deserialize, Serialize};

use crate::units::Watts;

/// Number of power zones.
pub const ZONE_COUNT: usize = 7;

/// The boundaries of the seven power zones, in percent of FTP.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "[f64; ZONE_COUNT - 1]", into = "[f64; ZONE_COUNT - 1]")]
pub struct PowerZones {
    upper_percent: [f64; ZONE_COUNT - 1],
}

/// The boundaries do not ascend, or are not positive numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("zone boundaries must be positive and strictly ascending")]
pub struct InvalidZones;

impl Default for PowerZones {
    /// Coggan's zones: active recovery to 55 %, endurance to 75, tempo to 90,
    /// threshold to 105, VO2 max to 120, anaerobic capacity to 150,
    /// neuromuscular power above.
    fn default() -> Self {
        Self {
            upper_percent: [55.0, 75.0, 90.0, 105.0, 120.0, 150.0],
        }
    }
}

impl TryFrom<[f64; ZONE_COUNT - 1]> for PowerZones {
    type Error = InvalidZones;

    fn try_from(upper_percent: [f64; ZONE_COUNT - 1]) -> Result<Self, InvalidZones> {
        Self::new(upper_percent)
    }
}

impl From<PowerZones> for [f64; ZONE_COUNT - 1] {
    fn from(zones: PowerZones) -> Self {
        zones.upper_percent
    }
}

impl PowerZones {
    /// Zones with these upper bounds for zones 1 to 6, in percent of FTP.
    ///
    /// # Errors
    /// [`InvalidZones`].
    pub fn new(upper_percent: [f64; ZONE_COUNT - 1]) -> Result<Self, InvalidZones> {
        let ascends = upper_percent.windows(2).all(|pair| pair[0] < pair[1]);
        // `ascends` is false for NaN, so the ends are numbers here.
        if ascends && upper_percent[0] > 0.0 && upper_percent[ZONE_COUNT - 2].is_finite() {
            Ok(Self { upper_percent })
        } else {
            Err(InvalidZones)
        }
    }

    /// Upper bounds of zones 1 to 6, in percent of FTP. Zone 7 has none.
    #[must_use]
    pub fn upper_percent(&self) -> [f64; ZONE_COUNT - 1] {
        self.upper_percent
    }

    /// Position of the zone holding `watts`: 0 for zone 1, 6 for zone 7.
    ///
    /// The percentage is rounded to a whole number first and a bound belongs to
    /// the lower zone. That is how the published table reads (56 to 75 %, 76 to
    /// 90 %) and leaves no hole between 75 and 76.
    #[must_use]
    pub fn index_of(&self, watts: f64, ftp: Watts) -> usize {
        let percent = (watts / ftp.as_f64() * 100.0).round();
        self.upper_percent
            .iter()
            .position(|&upper| percent <= upper)
            .unwrap_or(ZONE_COUNT - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_belong_to_the_lower_zone() {
        let zones = PowerZones::default();
        for (percent, index) in [
            (0.0, 0),
            (55.0, 0),
            (55.4, 0),
            (56.0, 1),
            (75.0, 1),
            (76.0, 2),
            (90.0, 2),
            (91.0, 3),
            (105.0, 3),
            (106.0, 4),
            (120.0, 4),
            (121.0, 5),
            (150.0, 5),
            (151.0, 6),
        ] {
            assert_eq!(
                zones.index_of(percent * 2.0, Watts(200)),
                index,
                "{percent}"
            );
        }
    }

    #[test]
    fn custom_bounds_must_ascend() {
        assert!(PowerZones::new([50.0, 70.0, 85.0, 100.0, 115.0, 140.0]).is_ok());
        for invalid in [
            [50.0, 50.0, 85.0, 100.0, 115.0, 140.0],
            [0.0, 70.0, 85.0, 100.0, 115.0, 140.0],
            [50.0, 70.0, f64::NAN, 100.0, 115.0, 140.0],
            [50.0, 70.0, 85.0, 100.0, 115.0, f64::INFINITY],
        ] {
            assert_eq!(PowerZones::new(invalid), Err(InvalidZones));
        }
    }
}
