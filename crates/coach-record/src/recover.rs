//! Making the files of a ride from its journal, also after a crash.

use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Read, Seek, SeekFrom};

use crate::fit::{self, FitError};
use crate::journal::{
    Body, Entry, FinishCause, JournalReader, JournalWriter, ReadError, ReadStats, WriteError,
};
use crate::replay::{Replay, ReplayError, Ride};
use crate::store::{RideDir, lock, write_atomically};
use crate::summary::RideSummary;

/// A ride that has been made into a FIT file.
#[derive(Debug, Clone, PartialEq)]
pub struct Finalised {
    /// Its numbers.
    pub summary: RideSummary,
    /// What had to be left out of the journal.
    pub skipped: ReadStats,
}

/// Why a ride could not be finalised.
#[derive(Debug, thiserror::Error)]
pub enum FinaliseError {
    /// The journal holds no ride: no header, or not one recorded second.
    #[error("there is nothing to recover")]
    NothingToRecover,
    /// The ride is still being written.
    #[error("the ride is being recorded")]
    StillRecording,
    /// Written by a newer app.
    #[error("journal version {0} is newer than this app understands")]
    UnsupportedVersion(u32),
    /// The storage failed.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The FIT file could not be encoded.
    #[error(transparent)]
    Fit(#[from] FitError),
}

impl From<ReadError> for FinaliseError {
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::Io(error) => Self::Io(error),
            ReadError::NotAJournal => Self::NothingToRecover,
            ReadError::UnsupportedVersion(version) => Self::UnsupportedVersion(version),
        }
    }
}

impl From<ReplayError> for FinaliseError {
    fn from(error: ReplayError) -> Self {
        match error {
            ReplayError::Io(error) => Self::Io(error),
            ReplayError::NothingRecorded => Self::NothingToRecover,
        }
    }
}

/// Ends a ride and writes its FIT file. Use it at the end of a ride, after the
/// writer is dropped, and for the unfinished rides found at start-up; it can be
/// repeated.
///
/// A journal that does not say the ride finished gets a `finished` entry at its
/// last entry's time. A ride with nothing to recover is marked finished, so
/// that it is not offered again; its files are left alone.
///
/// # Errors
/// [`FinaliseError`].
pub fn finalise(ride: &RideDir) -> Result<Finalised, FinaliseError> {
    let mut file = OpenOptions::new()
        .read(true)
        .append(true)
        .open(ride.journal_path())?;
    lock(&file).map_err(|error| match error.kind() {
        io::ErrorKind::WouldBlock => FinaliseError::StillRecording,
        _ => FinaliseError::Io(error),
    })?;
    let result = export_locked(ride, &mut file);
    if matches!(result, Err(FinaliseError::NothingToRecover)) {
        let mut state = ride.state();
        state.finished = true;
        ride.write_state(&state)?;
    }
    result
}

fn export_locked(ride: &RideDir, file: &mut File) -> Result<Finalised, FinaliseError> {
    let mut journal = JournalReader::new(BufReader::new(&*file))?;
    let mut replay = Replay::new(journal.header().clone());
    let mut is_finished = false;
    for entry in &mut journal {
        let entry = entry?;
        is_finished |= matches!(entry.body, Body::Finished { .. });
        replay.apply(&entry);
    }
    let skipped = journal.stats();
    drop(journal);

    let finish = Entry::new(
        replay.now(),
        Body::Finished {
            reason: FinishCause::Recovered,
        },
    );
    if !is_finished {
        replay.apply(&finish);
    }
    let replayed: Ride = replay.finish()?;
    if !is_finished {
        append(file, &finish)?;
    }
    write_atomically(&ride.fit_path(), &fit::encode(&replayed)?)?;
    let mut state = ride.state();
    state.finished = true;
    state.exported = true;
    ride.write_state(&state)?;
    Ok(Finalised {
        summary: replayed.summary(),
        skipped,
    })
}

/// Appends an entry to a journal that may end in a torn line.
fn append(file: &mut File, entry: &Entry) -> io::Result<()> {
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    let mut writer = JournalWriter::resume(file, entry.at, last != *b"\n");
    writer.append(entry).map_err(|error| match error {
        WriteError::Io(error) => error,
        WriteError::Unreadable => io::ErrorKind::InvalidInput.into(),
    })?;
    Ok(())
}
