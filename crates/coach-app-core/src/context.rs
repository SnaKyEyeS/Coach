//! What a ride was started as, beside its journal: enough to carry it on after a
//! crash, and to know afterwards which session it was for.
//!
//! The journal has the workout in watts, laid out; this has it as it was planned,
//! and what the journal does not know of: the session, the course, the world.

use std::fs;
use std::io;

use coach_core::model::{CourseInfo, Id, LastRace, PlannedSession};
use coach_core::workout::Workout;
use coach_record::store::RideDir;
use serde::{Deserialize, Serialize};

/// Its file in the directory of the ride.
const FILE: &str = "started-as.json";

/// What made the ride hard.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Resistance {
    /// The workout's targets.
    Workout,
    /// A slope, in percent.
    Slope(f32),
    /// A level of the brake, in percent.
    Level(f32),
    /// The course.
    Course,
}

/// A course.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CourseChoice {
    /// One of the library.
    Library(Id<CourseInfo>),
    /// Stretches of road, each a length in metres and a gradient in percent.
    MadeUp(Vec<(f64, f32)>),
}

/// What a ride was started as.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RideContext {
    pub(crate) resistance: Resistance,
    #[serde(default)]
    pub(crate) session: Option<Id<PlannedSession>>,
    #[serde(default)]
    pub(crate) workout: Option<Workout>,
    #[serde(default)]
    pub(crate) course: Option<CourseChoice>,
    #[serde(default)]
    pub(crate) world: Option<String>,
    /// The race as it was prepared, if it is one. As it was ridden it is in the journal.
    #[serde(default)]
    pub(crate) race: Option<LastRace>,
}

impl RideContext {
    /// What is written beside a ride; `None` if nothing is, as for rides of other
    /// recorders.
    pub(crate) fn of(dir: &RideDir) -> Option<Self> {
        let bytes = fs::read(dir.path().join(FILE)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub(crate) fn write(&self, dir: &RideDir) -> io::Result<()> {
        let path = dir.path().join(FILE);
        // Whole or not at all: it is needed after a crash.
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::File::open(&temporary)?.sync_all()?;
        fs::rename(temporary, path)
    }

    /// Deletes it, and the directory if that was the last file in it.
    pub(crate) fn delete(dir: &RideDir) -> io::Result<()> {
        match fs::remove_file(dir.path().join(FILE)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        match fs::remove_dir(dir.path()) {
            // The ride itself is still there, or nothing is.
            Err(error)
                if !matches!(
                    error.kind(),
                    io::ErrorKind::DirectoryNotEmpty | io::ErrorKind::NotFound
                ) =>
            {
                Err(error)
            }
            _ => Ok(()),
        }
    }
}
