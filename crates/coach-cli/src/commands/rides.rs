//! `coach rides`, `coach export` and `coach recover`: the rides on disk.

use std::path::{Path, PathBuf};

use clap::Subcommand;
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_record::RideSummary;
use coach_record::recover::finalise;
use coach_record::store::{RideDir, RideStore};
use coach_session::format::clock;

use super::{last_word, say};
use crate::Result;

/// The commands about recorded rides. They only read and write files.
#[derive(Subcommand)]
pub(crate) enum FilesCommand {
    /// List the recorded rides.
    Rides {
        /// Where rides are kept.
        #[arg(long)]
        rides_dir: Option<PathBuf>,
    },
    /// Make the FIT file of a ride again from its journal.
    Export {
        /// Its directory, the beginning of its name, or "last".
        ride: String,
        /// Where rides are kept.
        #[arg(long)]
        rides_dir: Option<PathBuf>,
    },
    /// Save the rides that a crash or a power cut left unfinished.
    Recover {
        /// Where rides are kept.
        #[arg(long)]
        rides_dir: Option<PathBuf>,
    },
}

/// Carries out one of them.
pub(crate) fn run(command: &FilesCommand, is_simulated: bool) -> Result<()> {
    let dir = |dir: &Option<PathBuf>| rides_dir(dir.as_deref(), is_simulated);
    let store = |given: &Option<PathBuf>| dir(given).map(RideStore::new);
    match command {
        FilesCommand::Rides { rides_dir } => list(&store(rides_dir)?),
        FilesCommand::Export { ride, rides_dir } => export(&store(rides_dir)?, ride),
        FilesCommand::Recover { rides_dir } => recover(dir(rides_dir)?),
    }
}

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

fn name(ride: &RideDir) -> String {
    ride.path().file_name().map_or_else(
        || ride.path().display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Lists the rides, oldest first.
fn list(store: &RideStore) -> Result<()> {
    let rides = store.rides()?;
    for ride in &rides {
        let state = ride.state();
        let status = if ride.is_being_recorded().unwrap_or(false) {
            "being recorded"
        } else if !state.finished {
            "unfinished"
        } else if !state.exported {
            "no FIT file"
        } else if state.uploads.is_empty() {
            "saved"
        } else {
            "uploaded"
        };
        let workout = match ride.read_journal() {
            Ok(journal) => journal
                .header()
                .workout
                .as_ref()
                .map_or_else(|| "free ride".to_owned(), |workout| workout.name.clone()),
            Err(error) => error.to_string(),
        };
        say(format_args!("{}  {status:14}  {workout}", name(ride)))?;
    }
    say(format_args!("{} ride(s)", rides.len()))?;
    Ok(())
}

/// The ride meant by `selector`: a directory, the beginning of a name, or
/// `last`.
fn find(store: &RideStore, selector: &str) -> Result<RideDir> {
    let direct = RideDir::open(selector);
    if direct.journal_path().is_file() {
        return Ok(direct);
    }
    let mut rides = store.rides()?;
    if selector == "last" {
        return rides.pop().ok_or_else(|| "there are no rides".into());
    }
    rides.retain(|ride| name(ride).starts_with(selector));
    // The exact name wins over one that only begins like it.
    if let Some(exact) = rides.iter().find(|ride| name(ride) == selector) {
        return Ok(exact.clone());
    }
    match rides.as_slice() {
        [] => Err(format!("no ride \"{selector}\" (see `coach rides`)").into()),
        [only] => Ok(only.clone()),
        several => {
            let names: Vec<String> = several.iter().map(name).collect();
            Err(format!("\"{selector}\" may be any of {}", names.join(", ")).into())
        }
    }
}

/// Makes the FIT file of a ride again from its journal.
fn export(store: &RideStore, selector: &str) -> Result<()> {
    let ride = find(store, selector)?;
    let finalised = finalise(&ride).map_err(|error| format!("{}: {error}", name(&ride)))?;
    print_summary(&finalised.summary);
    let skipped = finalised.skipped;
    if skipped.corrupt_lines > 0 || skipped.unknown_kinds > 0 {
        last_word(format_args!(
            "left out: {} damaged lines, {} entries of an unknown kind",
            skipped.corrupt_lines, skipped.unknown_kinds
        ));
    }
    say(ride.fit_path().display())?;
    Ok(())
}

/// Saves the rides that were not finished, as the app does it.
fn recover(rides: PathBuf) -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let app = App::launch(Options {
        index_rides: false,
        ..Options::new(
            DataDir::at(scratch.path()).with_rides(rides),
            // None is remembered, so none is looked for.
            DeviceSource::Simulated { seed: 0 },
        )
    })?;
    let unfinished = app.launched().latest().unfinished.clone();
    let mut failures = 0;
    for ride in unfinished.iter().rev() {
        let name = &ride.directory;
        match app.save_unfinished(name).wait() {
            Ok(_) => say(format_args!("{name}: saved, {}", ride.ridden.text))?,
            Err(error) => {
                failures += 1;
                say(format_args!("{name}: {error}"))?;
            }
        }
    }
    // Those that cannot even be read.
    for notice in app.notices().latest().notices.iter() {
        say(&notice.text)?;
    }
    say(format_args!("{} unfinished ride(s)", unfinished.len()))?;
    if failures > 0 {
        return Err(format!("{failures} ride(s) could not be saved").into());
    }
    Ok(())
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
