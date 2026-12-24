//! Plans and workouts as files. The formats are described in
//! [`coach_core::model::PlanFile`]'s module and [`coach_core::workout::json`].

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::Path;

use coach_core::model::{Document, PlanFile};
use coach_core::workout::Workout;

use crate::Error;

/// Reads a plan or a workout, whichever the file holds, and checks it.
///
/// # Errors
/// [`Error::Io`], or [`Error::Document`] with everything that is wrong.
pub fn read(path: &Path) -> Result<Document, Error> {
    let text = fs::read_to_string(path).map_err(Error::io(path))?;
    Document::from_json(&text).map_err(|problems| Error::Document {
        path: path.to_owned(),
        problems,
    })
}

/// Writes a plan. A file that is there is replaced.
///
/// # Errors
/// [`Error::Io`].
pub fn write_plan(path: &Path, plan: &PlanFile) -> Result<(), Error> {
    write(path, plan.to_json()).map_err(Error::io(path))
}

/// Writes a workout. A file that is there is replaced.
///
/// # Errors
/// [`Error::Io`].
pub fn write_workout(path: &Path, workout: &Workout) -> Result<(), Error> {
    write(path, workout.to_json()).map_err(Error::io(path))
}

/// Puts the text at `path` such that the old or the new file is there, never part
/// of either.
fn write(path: &Path, mut text: String) -> io::Result<()> {
    text.push('\n');
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}
