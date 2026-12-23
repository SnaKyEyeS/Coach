//! Geometry of the zone bar, free of any drawing: where each zone and each
//! power falls on a horizontal scale from 0 W to a cap above the last boundary.

use std::time::{Duration, Instant};

use coach_core::units::Watts;
use coach_session::Zone;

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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    /// The zone.
    pub zone: Zone,
    /// Left edge.
    pub start: f32,
    /// Right edge.
    pub end: f32,
    /// Highest power of the zone; `None` for the open-ended top one.
    pub upper: Option<Watts>,
}

/// The seven zones, widths proportional to their share of FTP.
#[must_use]
pub fn segments(ftp: Watts) -> [Segment; 7] {
    let mut lower = 0.0;
    Zone::ALL.map(|zone| {
        let limit = zone.upper_percent();
        let upper = limit.unwrap_or(TOP_PERCENT);
        let segment = Segment {
            zone,
            start: (lower / TOP_PERCENT) as f32,
            end: (upper / TOP_PERCENT) as f32,
            upper: limit.map(|percent| Watts::rounded(ftp.as_f64() * percent / 100.0)),
        };
        lower = upper;
        segment
    })
}

/// Where a power falls on the bar, held at the ends when off the scale.
#[must_use]
pub fn position(power: Watts, ftp: Watts) -> f32 {
    if ftp.0 <= 0 {
        return 0.0;
    }
    let percent = power.as_f64() / ftp.as_f64() * 100.0;
    (percent / TOP_PERCENT).clamp(0.0, 1.0) as f32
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

    #[test]
    fn segments_cover_the_bar_in_proportion() {
        let bar = segments(FTP);
        assert_eq!(bar[0].start, 0.0);
        assert_eq!(bar[6].end, 1.0);
        assert!(bar.windows(2).all(|pair| pair[0].end == pair[1].start));
        assert_eq!(bar[0].end, 55.0 / 180.0);
        assert_eq!(bar[6].start, 150.0 / 180.0);
    }

    #[test]
    fn boundaries_are_in_watts_at_the_ftp() {
        let upper: Vec<_> = segments(FTP).iter().map(|s| s.upper.map(|w| w.0)).collect();
        let expected = [105, 143, 171, 200, 228, 285].map(Some);
        assert_eq!(upper[..6], expected);
        assert_eq!(upper[6], None);
    }

    #[test]
    fn a_power_sits_in_the_segment_of_its_zone() {
        for watts in [1, 100, 120, 160, 180, 210, 260, 320] {
            let at = position(Watts(watts), FTP);
            let zone = Zone::of(f64::from(watts), FTP);
            let segment = segments(FTP)[zone.index()];
            assert!(segment.start <= at && at <= segment.end, "{watts} W");
        }
    }

    #[test]
    fn powers_off_the_scale_are_held_at_the_ends() {
        assert_eq!(position(Watts(1000), FTP), 1.0);
        assert_eq!(position(Watts(-5), FTP), 0.0);
        assert_eq!(position(Watts(100), Watts(0)), 0.0);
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
