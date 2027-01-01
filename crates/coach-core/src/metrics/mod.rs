//! What a ride amounts to, computed as it happens.
//!
//! [`RideMetrics`] takes samples whenever they arrive and keeps the numbers of
//! the ride and of the current lap. [`power_summary`], [`best_averages`] and
//! [`Fitness`] look at what is already a series: a finished ride, a planned one,
//! or many of them.
//!
//! # From samples to seconds
//!
//! Every definition here is on a series with one value per second of *active*
//! time (pauses cut out), because that is what the published formulas assume.
//! Sensors do not report so regularly; the series is made like this:
//!
//! - The value of a second is the average of the samples received in it.
//! - A second without a sample repeats the previous value, for up to
//!   [`MetricsConfig::hold_seconds`] in a row, never across a pause.
//! - After that the second is a *gap*: it counts in the duration, and nowhere
//!   else. It is not zero: a lost sensor is not a coasting rider.

mod curve;
mod fitness;
mod normalized;
mod ride;
mod series;
mod zones;

pub use curve::{BestAverage, CURVE_SECONDS, best_averages, mean, stretches};
pub use fitness::{
    FATIGUE_DAYS, FITNESS_DAYS, FORM_ZONES, Fitness, FormBand, FormRun, FormZone, form_band,
    form_runs,
};
pub use ride::{DEFAULT_HOLD_SECONDS, MetricsConfig, RideMetrics, Summary, power_summary};
pub use zones::{InvalidZones, PowerZones, ZONE_COUNT};
