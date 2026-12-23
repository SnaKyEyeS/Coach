//! The zone of a power, for display.

use coach_core::metrics::PowerZones;
use coach_core::units::Watts;

/// A power zone. The boundaries are those of the metrics
/// ([`PowerZones::default`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Zone {
    /// Active recovery.
    Z1,
    /// Endurance.
    Z2,
    /// Tempo.
    Z3,
    /// Threshold.
    Z4,
    /// VO2 max.
    Z5,
    /// Anaerobic capacity.
    Z6,
    /// Neuromuscular power.
    Z7,
}

impl Zone {
    /// All zones, easiest first.
    pub const ALL: [Self; 7] = [
        Self::Z1,
        Self::Z2,
        Self::Z3,
        Self::Z4,
        Self::Z5,
        Self::Z6,
        Self::Z7,
    ];

    /// The zone of a power. A meaningless FTP puts everything in the first.
    #[must_use]
    pub fn of(watts: f64, ftp: Watts) -> Self {
        if ftp.0 <= 0 {
            return Self::Z1;
        }
        Self::ALL[PowerZones::default().index_of(watts, ftp)]
    }

    /// Highest share of FTP in the zone, in percent; `None` for the last one.
    #[must_use]
    pub fn upper_percent(self) -> Option<f64> {
        PowerZones::default()
            .upper_percent()
            .get(self.index())
            .copied()
    }

    /// Short label, "Z1" to "Z7".
    #[must_use]
    pub fn label(self) -> &'static str {
        ["Z1", "Z2", "Z3", "Z4", "Z5", "Z6", "Z7"][self.index()]
    }

    /// Position from 0 (Z1) to 6 (Z7).
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundaries_belong_to_the_lower_zone() {
        let ftp = Watts(100);
        for (watts, zone) in [
            (0.0, Zone::Z1),
            (55.0, Zone::Z1),
            (56.0, Zone::Z2),
            (75.0, Zone::Z2),
            (90.0, Zone::Z3),
            (105.0, Zone::Z4),
            (120.0, Zone::Z5),
            (150.0, Zone::Z6),
            (151.0, Zone::Z7),
        ] {
            assert_eq!(Zone::of(watts, ftp), zone, "{watts}");
        }
        assert_eq!(Zone::of(200.0, Watts(0)), Zone::Z1);
    }

    #[test]
    fn every_zone_has_its_label_and_bound() {
        assert_eq!(Zone::Z1.label(), "Z1");
        assert_eq!(Zone::Z7.label(), "Z7");
        assert_eq!(Zone::Z4.upper_percent(), Some(105.0));
        assert_eq!(Zone::Z7.upper_percent(), None);
    }
}
