//! What marks a ride as imported.
//!
//! An imported ride has a directory like any other: a journal, from which its
//! numbers are made, and `state.json`. Beside them it has the file it came from,
//! untouched, which is its master record (the journal was made from it), and
//! `import.json`, an [`ImportNote`]. The note is what tells the index, also when
//! it is made anew, that the ride was not recorded by the app.

use std::fs;
use std::io;

use coach_core::model::{PlannedSession, Ride, RideOrigin};
use coach_record::store::RideDir;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// File name of the note.
pub const NOTE_FILE: &str = "import.json";
/// File name of what was imported.
pub const ORIGINAL_FILE: &str = "original.fit";

/// Where an imported ride came from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportNote {
    /// What the file was called.
    pub file_name: String,
    /// A hash of the file, to know it again.
    pub hash: String,
    /// What recorded the ride, if the file says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorder: Option<String>,
    /// The platform it was fetched from, if the app fetched it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came_from: Option<String>,
    /// What to call the ride until the rider names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// When it was imported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported_at: Option<Timestamp>,
}

impl ImportNote {
    /// Whether the ride came from this platform: the app fetched it there, or the file was
    /// written by it, as intervals.icu writes those of an archive anew and says so. A file
    /// that a platform gives back as it was uploaded does not tell.
    #[must_use]
    pub fn is_from(&self, platform: &str) -> bool {
        let names = [&self.came_from, &self.recorder];
        let mut names = names.into_iter().flatten();
        names.any(|name| name.trim().eq_ignore_ascii_case(platform))
    }

    /// The note in a ride's directory; `None` if the app recorded the ride. A
    /// damaged note still says that the ride was imported.
    #[must_use]
    pub fn of(dir: &RideDir) -> Option<Self> {
        let bytes = fs::read(dir.path().join(NOTE_FILE)).ok()?;
        Some(serde_json::from_slice(&bytes).unwrap_or_default())
    }
}

/// What the file of an imported ride called it.
#[must_use]
pub fn file_title(dir: &RideDir, ride: &Ride) -> Option<String> {
    let is_import = ride.origin == RideOrigin::Import;
    is_import.then(|| ImportNote::of(dir)?.title).flatten()
}

/// What a ride that is a planned session goes by: the name it has of its own, or else the
/// session's. The name of the file it came from does not count as its own.
#[must_use]
pub fn name_in_session<'a>(dir: &RideDir, ride: &'a Ride, session: &'a PlannedSession) -> &'a str {
    let title = ride.annotations.title.as_deref();
    title
        .filter(|title| file_title(dir, ride).as_deref() != Some(*title))
        .unwrap_or(&session.title)
}

/// Deletes what an imported ride has besides the files of every ride.
pub(crate) fn delete(dir: &RideDir) -> io::Result<()> {
    for name in [ORIGINAL_FILE, NOTE_FILE] {
        match fs::remove_file(dir.path().join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}
