//! `coach demo`: example data to work on a front end with.

use std::path::PathBuf;

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_host::place::{STARTERS_VARIABLE, starters_directory};

use super::say;
use crate::Result;

/// Fills a directory with example data, or a new temporary one that stays.
pub(crate) fn run(directory: Option<PathBuf>) -> Result<()> {
    let directory = match directory {
        // What the app is told later has to be absolute.
        Some(directory) => std::path::absolute(directory)?,
        None => tempfile::Builder::new()
            .prefix("coach-demo-")
            .tempdir()?
            .keep(),
    };
    say("riding the example rides...")?;
    let mut options = Options::new(
        DataDir::at(&directory),
        DeviceSource::Simulated { seed: 0 },
    );
    // The demo is an app that starts for the first time: it has its starter workouts.
    options.starters = starters_directory(
        std::env::var_os(STARTERS_VARIABLE),
        std::env::current_exe().ok().as_deref(),
    );
    let app = App::launch(options)?;
    let made = app.fill_with_demo().wait()?;
    drop(app);
    let directory = directory.display();
    say(format_args!(
        "a plan, a rider, a course and {} rides are in {directory}",
        made.rides.len()
    ))?;
    say(format_args!("to use them: COACH_DATA_DIR={directory}"))?;
    Ok(())
}
