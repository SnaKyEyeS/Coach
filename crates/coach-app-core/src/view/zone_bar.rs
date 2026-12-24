//! The zone bar of the ride screen: where each zone and each power falls on a
//! horizontal scale from 0 W to a cap above the last boundary (decision 112). Its
//! other view, the time spent in each zone (decision 113), is a list of
//! [`ZoneTime`](crate::preview::ZoneTime).

use std::time::{Duration, Instant};

use coach_core::metrics::{PowerZones, ZONE_COUNT};
use coach_core::units::Watts;
use serde::{Deserialize, Serialize};

use super::strip::ZoneNumber;

/// The open-ended top zone is drawn up to this share of FTP, in percent.
pub const TOP_PERCENT: f64 = 180.0;

/// How long the marker takes to reach a new value: shorter than the 1 s between
/// values, so it is at rest part of the time.
pub const GLIDE: Duration = Duration::from_millis(300);

/// Time between two frames of a glide: 20 a second are smooth enough for a
/// needle and cost a third of the display's rate.
pub const FRAME: Duration = Duration::from_millis(50);

/// Moves smaller than this share of the bar (about 4 W at 190 W FTP) jump:
/// gliding over a few pixels is not worth the redraws.
const SNAP: f32 = 0.012;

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

/// A value that eases towards each new target instead of jumping to it.
#[derive(Debug, Clone, Copy)]
pub struct Glide {
    from: f32,
    to: f32,
    since: Instant,
}

impl Glide {
    /// A marker resting at `value`.
    #[must_use]
    pub fn at(value: f32, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            since: now.checked_sub(GLIDE).unwrap_or(now),
        }
    }

    /// Heads for `target` from wherever the marker is now. Returns whether
    /// there is a way to glide, which calls for animation frames.
    pub fn aim(&mut self, target: f32, now: Instant) -> bool {
        if (target - self.to).abs() <= f32::EPSILON {
            return false;
        }
        let here = self.value(now);
        let glides = (target - here).abs() >= SNAP;
        self.from = if glides { here } else { target };
        self.to = target;
        self.since = now;
        glides
    }

    /// Position now, eased out.
    #[must_use]
    pub fn value(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.since).as_secs_f32();
        let left = 1.0 - (elapsed / GLIDE.as_secs_f32()).min(1.0);
        self.to - (self.to - self.from) * left * left
    }

    /// Whether the marker still has way to go.
    #[must_use]
    pub fn is_moving(&self, now: Instant) -> bool {
        (self.to - self.from).abs() > f32::EPSILON
            && now.saturating_duration_since(self.since) < GLIDE
    }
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

    #[test]
    fn the_marker_eases_to_its_target_and_rests() {
        let start = Instant::now();
        let mut glide = Glide::at(0.2, start);
        assert!(!glide.is_moving(start));
        assert!(glide.aim(0.6, start));
        let midway = start + GLIDE / 2;
        assert!(glide.is_moving(midway));
        assert!((glide.value(midway) - 0.5).abs() < 1e-3);
        assert_eq!(glide.value(start + GLIDE), 0.6);
        assert!(!glide.is_moving(start + GLIDE));
    }

    #[test]
    fn small_moves_jump_and_unchanged_values_ask_for_nothing() {
        let start = Instant::now();
        let mut glide = Glide::at(0.5, start);
        assert!(!glide.aim(0.5, start));
        assert!(!glide.aim(0.505, start));
        assert_eq!(glide.value(start), 0.505);
        assert!(!glide.is_moving(start));
    }

    #[test]
    fn a_new_target_starts_from_where_the_marker_is() {
        let start = Instant::now();
        let mut glide = Glide::at(0.0, start);
        glide.aim(0.8, start);
        let midway = start + GLIDE / 2;
        let here = glide.value(midway);
        glide.aim(0.1, midway);
        assert!((glide.value(midway) - here).abs() < 1e-6);
    }
}
