//! The zone bar of the ride screen: where each zone and each power falls on a
//! horizontal scale from 0 W to a cap above the last boundary (decision 112). Its
//! other view, the time spent in each zone (decision 113), is a list of
//! [`ZoneTime`](crate::preview::ZoneTime).

use coach_core::metrics::{PowerZones, ZONE_COUNT};
use coach_core::units::Watts;
use serde::{Deserialize, Serialize};

use super::strip::ZoneNumber;

/// The open-ended top zone is drawn up to this share of FTP, in percent.
pub const TOP_PERCENT: f64 = 180.0;

/// One zone on the bar. Positions are fractions of the bar's width.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    /// The zone.
    pub zone: ZoneNumber,
    /// Left edge.
    pub start: f32,
    /// Right edge.
    pub end: f32,
    /// Highest power of the zone; `None` for the open-ended top one.
    pub upper_w: Option<i16>,
}

/// The seven zones, widths proportional to their share of FTP.
#[must_use]
pub fn segments(ftp: Watts, zones: &PowerZones) -> [Segment; ZONE_COUNT] {
    let bounds = zones.upper_percent();
    // A rider's own zones may reach further than the usual scale.
    let top = top_percent(zones);
    let mut lower = 0.0;
    core::array::from_fn(|index| {
        let limit = bounds.get(index).copied();
        let upper = limit.unwrap_or(top);
        let segment = Segment {
            zone: index as ZoneNumber + 1,
            start: (lower / top) as f32,
            end: (upper / top) as f32,
            upper_w: limit.map(|percent| Watts::rounded(ftp.as_f64() * percent / 100.0).0),
        };
        lower = upper;
        segment
    })
}

fn top_percent(zones: &PowerZones) -> f64 {
    let [.., last] = zones.upper_percent();
    TOP_PERCENT.max(last * 1.2)
}

/// Where a power falls on the bar, held at the ends when off the scale.
#[must_use]
pub fn position(power: Watts, ftp: Watts, zones: &PowerZones) -> f32 {
    if ftp.0 <= 0 {
        return 0.0;
    }
    let percent = power.as_f64() / ftp.as_f64() * 100.0;
    (percent / top_percent(zones)).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const FTP: Watts = Watts(190);

    fn segments_at_ftp() -> [Segment; ZONE_COUNT] {
        segments(FTP, &PowerZones::default())
    }

    fn at(watts: i16, ftp: Watts) -> f32 {
        position(Watts(watts), ftp, &PowerZones::default())
    }

    #[test]
    fn segments_cover_the_bar_in_proportion() {
        let bar = segments_at_ftp();
        assert_eq!(bar[0].start, 0.0);
        assert_eq!(bar[6].end, 1.0);
        assert!(bar.windows(2).all(|pair| pair[0].end == pair[1].start));
        assert_eq!(bar[0].end, 55.0 / 180.0);
        assert_eq!(bar[6].start, 150.0 / 180.0);
    }

    #[test]
    fn boundaries_are_in_watts_at_the_ftp() {
        let upper: Vec<_> = segments_at_ftp().iter().map(|s| s.upper_w).collect();
        let expected = [105, 143, 171, 200, 228, 285].map(Some);
        assert_eq!(upper[..6], expected);
        assert_eq!(upper[6], None);
    }

    #[test]
    fn a_power_sits_in_the_segment_of_its_zone() {
        for watts in [1, 100, 120, 160, 180, 210, 260, 320] {
            let at = at(watts, FTP);
            let zone = PowerZones::default().index_of(f64::from(watts), FTP);
            let segment = segments_at_ftp()[zone];
            assert!(segment.start <= at && at <= segment.end, "{watts} W");
        }
    }

    #[test]
    fn powers_off_the_scale_are_held_at_the_ends() {
        assert_eq!(at(1000, FTP), 1.0);
        assert_eq!(at(-5, FTP), 0.0);
        assert_eq!(at(100, Watts(0)), 0.0);
    }
}
