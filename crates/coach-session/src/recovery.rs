//! Rides that the app did not finish.

use std::io;

use coach_record::recover::{FinaliseError, Finalised, finalise};
use coach_record::store::{RideDir, RideStore};

/// A ride found unfinished, and what came of it.
#[derive(Debug)]
pub struct Recovered {
    /// Its directory.
    pub dir: RideDir,
    /// Its numbers, or why there are none.
    pub result: Result<Finalised, FinaliseError>,
}

/// Finalises every ride that a crash or a power cut left unfinished. A ride
/// being recorded now is left alone.
///
/// # Errors
/// If the rides cannot be listed.
pub fn recover_unfinished(store: &RideStore) -> io::Result<Vec<Recovered>> {
    Ok(store
        .unfinished()?
        .into_iter()
        .map(|dir| Recovered {
            result: finalise(&dir),
            dir,
        })
        .collect())
}
