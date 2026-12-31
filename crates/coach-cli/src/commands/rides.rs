//! What the commands about a ride share: where rides are kept, and its numbers.

use std::path::{Path, PathBuf};

use coach_app_core::DataDir;
use coach_record::RideSummary;
use coach_session::format::clock;

use super::last_word;
use crate::Result;

/// Where rides are kept: in `dir`, or in the user's data directory. Simulated
/// rides are kept apart from real ones.
pub(crate) fn rides_dir(dir: Option<&Path>, is_simulated: bool) -> Result<PathBuf> {
    if let Some(dir) = dir {
        return Ok(dir.to_owned());
    }
    let data = DataDir::of_user()?;
    Ok(if is_simulated {
        data.simulated_rides()
    } else {
        data.rides()
    })
}

/// The numbers of a ride and of its laps.
pub(crate) fn print_summary(summary: &RideSummary) {
    let whole = |value: Option<f64>| value.map_or_else(|| "-".to_owned(), |v| format!("{v:.0}"));
    let totals = &summary.totals;
    last_word(format_args!(
        "{} ridden in {}, average {} W, normalized {} W, load {}, {} bpm, {} rpm, {} km",
        clock(summary.timer),
        clock(summary.elapsed),
        whole(totals.average_power),
        whole(totals.normalized_power),
        whole(totals.load),
        whole(totals.average_heart_rate),
        whole(totals.average_cadence),
        summary
            .distance_m
            .map_or_else(|| "-".to_owned(), |m| format!("{:.1}", m / 1000.0)),
    ));
    for (number, lap) in (1..).zip(&summary.laps) {
        last_word(format_args!(
            "  lap {number:2}  {:>7}  {:>4} W  {:>3} bpm  {:>3} rpm",
            clock(lap.span.timer),
            whole(lap.metrics.average_power),
            whole(lap.metrics.average_heart_rate),
            whole(lap.metrics.average_cadence),
        ));
    }
}
