//! Cadence from cumulative crank revolution data.
//!
//! A sensor reports how many revolutions it has counted and when the last one
//! happened. Cadence is the ratio of the differences between two reports.

use core::time::Duration;

use super::cycling_power::CrankRevolutionData;
use crate::units::{Instant, Rpm};

/// Default delay without a new revolution after which cadence reads zero.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(3);

/// The event time is a `u16` in 1/1024 s: it wraps after 64 s. Two reports
/// further apart than this cannot be compared.
const WRAP_GUARD: Duration = Duration::from_secs(60);

/// Above this a difference is taken to be a counter reset, not pedalling.
const MAX_PLAUSIBLE_RPM: f32 = 300.0;

#[derive(Debug, Clone, Copy)]
struct Baseline {
    data: CrankRevolutionData,
    /// When the revolution in `data` was first seen.
    event_at: Instant,
    /// When the last report arrived.
    report_at: Instant,
}

/// Turns successive [`CrankRevolutionData`] into a cadence.
#[derive(Debug, Clone)]
pub struct CadenceTracker {
    timeout: Duration,
    baseline: Option<Baseline>,
    current: Option<Rpm>,
}

impl Default for CadenceTracker {
    fn default() -> Self {
        Self::new(DEFAULT_TIMEOUT)
    }
}

fn elapsed(now: Instant, earlier: Instant) -> Duration {
    Duration::from_millis(now.millis_since(earlier))
}

impl CadenceTracker {
    /// A tracker that reads zero after `timeout` without a new revolution.
    #[must_use]
    pub fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            baseline: None,
            current: None,
        }
    }

    /// Forgets everything. Call after a reconnection.
    pub fn reset(&mut self) {
        self.baseline = None;
        self.current = None;
    }

    /// Takes a report received at `now`. Returns `None` while there is not yet
    /// enough to tell the cadence.
    pub fn update(&mut self, data: CrankRevolutionData, now: Instant) -> Option<Rpm> {
        let Some(baseline) = self.baseline else {
            self.rebase(data, now);
            return None;
        };
        if elapsed(now, baseline.report_at) >= WRAP_GUARD {
            // A silent gap: what was last shown is stale too.
            self.current = None;
            self.rebase(data, now);
            return None;
        }

        let revolutions = data
            .cumulative_revolutions
            .wrapping_sub(baseline.data.cumulative_revolutions);
        let ticks = data
            .last_event_time
            .wrapping_sub(baseline.data.last_event_time);

        // No revolution since the baseline.
        if ticks == 0 || revolutions == 0 {
            self.baseline = Some(Baseline {
                report_at: now,
                ..baseline
            });
            if elapsed(now, baseline.event_at) >= self.timeout {
                self.current = Some(Rpm(0.0));
            }
            return self.current;
        }

        // The first revolution after a long stop: the event time may have
        // wrapped since the baseline, so only take the new one.
        if elapsed(now, baseline.event_at) >= WRAP_GUARD {
            self.rebase(data, now);
            return self.current;
        }

        let rpm = f32::from(revolutions) * 61_440.0 / f32::from(ticks);
        self.rebase(data, now);
        if rpm <= MAX_PLAUSIBLE_RPM {
            self.current = Some(Rpm(rpm));
        }
        self.current
    }

    fn rebase(&mut self, data: CrankRevolutionData, now: Instant) {
        self.baseline = Some(Baseline {
            data,
            event_at: now,
            report_at: now,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crank(revolutions: u16, time: u16) -> CrankRevolutionData {
        CrankRevolutionData {
            cumulative_revolutions: revolutions,
            last_event_time: time,
        }
    }

    #[test]
    fn needs_two_reports() {
        let mut tracker = CadenceTracker::default();
        assert_eq!(tracker.update(crank(10, 1000), Instant(0)), None);
        // One revolution in one second.
        assert_eq!(
            tracker.update(crank(11, 2024), Instant(1000)),
            Some(Rpm(60.0))
        );
    }

    #[test]
    fn both_counters_wrap() {
        let mut tracker = CadenceTracker::default();
        tracker.update(crank(u16::MAX, u16::MAX - 511), Instant(0));
        // Two revolutions in 1024 ticks, across both wraps.
        assert_eq!(
            tracker.update(crank(1, 512), Instant(1000)),
            Some(Rpm(120.0))
        );
    }

    #[test]
    fn holds_then_reads_zero_without_new_events() {
        let mut tracker = CadenceTracker::default();
        tracker.update(crank(1, 0), Instant(0));
        tracker.update(crank(2, 1024), Instant(1000));
        assert_eq!(
            tracker.update(crank(2, 1024), Instant(2000)),
            Some(Rpm(60.0))
        );
        assert_eq!(
            tracker.update(crank(2, 1024), Instant(3999)),
            Some(Rpm(60.0))
        );
        assert_eq!(
            tracker.update(crank(2, 1024), Instant(4000)),
            Some(Rpm(0.0))
        );
    }

    #[test]
    fn stopped_from_the_start_reads_zero_after_the_timeout() {
        let mut tracker = CadenceTracker::default();
        tracker.update(crank(5, 100), Instant(0));
        assert_eq!(tracker.update(crank(5, 100), Instant(1000)), None);
        assert_eq!(tracker.update(crank(5, 100), Instant(3000)), Some(Rpm(0.0)));
    }

    #[test]
    fn first_revolution_after_a_long_stop_is_not_computed_across_the_wrap() {
        let mut tracker = CadenceTracker::default();
        tracker.update(crank(1, 0), Instant(0));
        for second in 1..=70 {
            tracker.update(crank(1, 0), Instant(second * 1000));
        }
        // 71 s later the event time has wrapped once and reads 7 s.
        assert_eq!(
            tracker.update(crank(2, 7168), Instant(71_000)),
            Some(Rpm(0.0))
        );
        assert_eq!(
            tracker.update(crank(3, 8192), Instant(72_000)),
            Some(Rpm(60.0))
        );
    }

    #[test]
    fn a_silent_gap_starts_over() {
        let mut tracker = CadenceTracker::default();
        tracker.update(crank(1, 0), Instant(0));
        tracker.update(crank(2, 1024), Instant(1000));
        assert_eq!(tracker.update(crank(3, 2048), Instant(100_000)), None);
    }

    #[test]
    fn a_counter_reset_is_not_reported_as_cadence() {
        let mut tracker = CadenceTracker::default();
        tracker.update(crank(500, 0), Instant(0));
        tracker.update(crank(501, 1024), Instant(1000));
        assert_eq!(
            tracker.update(crank(0, 2048), Instant(2000)),
            Some(Rpm(60.0))
        );
        assert_eq!(
            tracker.update(crank(1, 3072), Instant(3000)),
            Some(Rpm(60.0))
        );
    }

    #[test]
    fn reset_forgets_the_baseline() {
        let mut tracker = CadenceTracker::default();
        tracker.update(crank(1, 0), Instant(0));
        tracker.reset();
        assert_eq!(tracker.update(crank(9, 1024), Instant(1000)), None);
    }
}
