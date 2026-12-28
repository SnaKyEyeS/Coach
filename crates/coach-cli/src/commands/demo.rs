//! `coach demo`: example data to work on a front end with.

use std::path::PathBuf;

use coach_app_core::{App, DataDir, DeviceSource, Options};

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
    let app = App::launch(Options::new(
        DataDir::at(&directory),
        DeviceSource::Simulated { seed: 0 },
    ))?;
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
