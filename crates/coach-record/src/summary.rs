//! The numbers of a ride, rebuilt from its journal through
//! [`coach_core::metrics`].

use std::io::BufRead;
use std::time::Duration;

use coach_core::metrics::{MetricsConfig, RideMetrics, Summary};
use coach_core::units::{Bpm, Instant, Rpm, Watts};
use jiff::Timestamp;

use crate::journal::{FinishCause, JournalReader};
use crate::replay::{Item, LapSpan, ReplayError, Ride, Second};

/// The numbers of one lap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LapSummary {
    /// Its extent.
    pub span: LapSpan,
    /// Power, heart rate and cadence figures over its whole seconds.
    pub metrics: Summary,
    /// Distance covered.
    pub distance_m: Option<f64>,
    /// Metres climbed, on a course.
    pub ascent_m: Option<f64>,
}

/// The numbers of a ride.
#[derive(Debug, Clone, PartialEq)]
pub struct RideSummary {
    /// Wall-clock start.
    pub started_at: Timestamp,
    /// Time from start to end.
    pub elapsed: Duration,
    /// Time ridden.
    pub timer: Duration,
    /// How it ended; `None` if the journal does not say.
    pub finished: Option<FinishCause>,
    /// Power, heart rate and cadence figures over its whole seconds.
    pub totals: Summary,
    /// Distance covered.
    pub distance_m: Option<f64>,
    /// Metres climbed, on a course.
    pub ascent_m: Option<f64>,
    /// The laps.
    pub laps: Vec<LapSummary>,
}

/// Replays a journal and returns its numbers.
///
/// # Errors
/// [`ReplayError`].
pub fn summarise<R: BufRead>(mut journal: JournalReader<R>) -> Result<RideSummary, ReplayError> {
    Ride::read(&mut journal).map(|ride| ride.summary())
}

impl Ride {
    /// The numbers of the ride.
    #[must_use]
    pub fn summary(&self) -> RideSummary {
        let config = MetricsConfig {
            // The seconds are already resolved: nothing is held a second time.
            hold_seconds: 0,
            ..MetricsConfig::new(Watts(self.ftp().unwrap_or(0)))
        };
        // The metrics are fed on the timer's clock, so they never pause.
        let mut metrics = RideMetrics::new(config, Instant(0));
        let mut clock = 0;
        let mut laps = Vec::new();
        let (mut distance, mut ascent) = (None, None);
        let (mut lap_distance, mut lap_ascent) = (0.0, 0.0);
        for item in &self.items {
            match item {
                Item::Second(second) => {
                    feed(&mut metrics, second, Instant(clock));
                    clock += 1000;
                    metrics.advance(Instant(clock));
                    distance = second.distance_m.or(distance);
                    ascent = second.ascent_m.or(ascent);
                }
                Item::Lap(span) => {
                    laps.push(LapSummary {
                        span: *span,
                        metrics: metrics.lap(Instant(clock)),
                        distance_m: distance.map(|d: f64| d - lap_distance),
                        ascent_m: ascent.map(|a: f64| a - lap_ascent),
                    });
                    lap_distance = distance.unwrap_or(0.0);
                    lap_ascent = ascent.unwrap_or(0.0);
                }
                Item::Timer(..) | Item::Rr(_) => {}
            }
        }
        RideSummary {
            started_at: Timestamp::from_millisecond(self.header.unix_ms(self.started_at))
                .unwrap_or(self.header.started_at),
            elapsed: self.elapsed(),
            timer: self.timer,
            finished: self.finished,
            totals: metrics.ride(),
            distance_m: distance,
            ascent_m: ascent,
            laps,
        }
    }
}

fn feed(metrics: &mut RideMetrics, second: &Second, at: Instant) {
    if let Some(watts) = second.power {
        metrics.power(Watts::rounded(watts), at);
    }
    if let Some(rpm) = second.cadence {
        metrics.cadence(Rpm(rpm as f32), at);
    }
    if let Some(bpm) = second.heart_rate {
        metrics.heart_rate(Bpm(bpm.round() as u16), at);
    }
}
