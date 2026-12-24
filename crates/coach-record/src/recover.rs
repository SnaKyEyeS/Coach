//! The end of a ride, whenever it comes: right after the last pedal stroke, or at
//! the next start of the app after a crash.
//!
//! Three steps, each of which can be done again:
//!
//! 1. [`close`] decides from the journal alone whether there is a ride to keep, and
//!    notes that nothing more will be recorded. This is the only place that decides
//!    it: whoever deletes a recording the rider did not discard asks here first, or
//!    [`examine`] if the ride may still go on.
//! 2. The ride is listed, from its journal. That is up to the caller.
//! 3. [`export`] makes the FIT file. If that fails the ride is none the worse.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};

use crate::fit::{self, FitError};
use crate::journal::{
    Body, Entry, FinishCause, JournalReader, JournalWriter, ReadError, ReadStats, WriteError,
};
use crate::replay::{Replay, ReplayError, Ride, Signs};
use crate::store::{RideDir, ends_mid_line, lock, write_atomically};
use crate::summary::RideSummary;

/// A ride that is over.
#[derive(Debug, Clone, PartialEq)]
pub struct Finalised {
    /// Its numbers.
    pub summary: RideSummary,
    /// What had to be left out of the journal.
    pub skipped: ReadStats,
}

/// What a recording holds. This is the one decision on whether a ride is kept.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// A ride.
    Ride(Box<Ride>),
    /// Nothing: not a second was ridden. Its files can be deleted.
    Nothing,
}

/// What a recording turned out to be at its end.
#[derive(Debug, Clone, PartialEq)]
pub enum Closed {
    /// A ride. It is marked as finished.
    Ride(Box<Finalised>),
    /// Nothing: not a second was ridden. Its files can be deleted.
    Nothing,
}

/// Why a ride could not be finalised.
#[derive(Debug, thiserror::Error)]
pub enum FinaliseError {
    /// The journal holds no ride: no header, or not one recorded second.
    #[error("there is nothing to recover")]
    NothingToRecover,
    /// Somebody rode, and what is left of the journal does not make a ride. It is not
    /// to be deleted.
    #[error("the recording is damaged: {0}")]
    Damaged(&'static str),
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

/// What is in a recording that nobody writes any more. Changes nothing.
///
/// # Errors
/// [`FinaliseError`], but never [`NothingToRecover`](FinaliseError::NothingToRecover):
/// a recording that cannot be read is not nothing.
pub fn examine(ride: &RideDir) -> Result<Content, FinaliseError> {
    let read = read(&open(ride)?)?;
    Ok(read.map_or(Content::Nothing, |read| Content::Ride(Box::new(read.ride))))
}

/// Ends a ride whose writer is gone, if there is one to keep. Can be repeated.
///
/// A journal that does not say the ride finished gets a `finished` entry at its
/// last entry's time. A journal without a ride is left as it is.
///
/// # Errors
/// As [`examine`]; and if the end cannot be written. The recording is to be kept
/// then, and can be tried again.
pub fn close(ride: &RideDir) -> Result<Closed, FinaliseError> {
    let mut file = open(ride)?;
    let Some(Read {
        ride: mut replayed,
        skipped,
    }) = read(&file)?
    else {
        return Ok(Closed::Nothing);
    };
    if replayed.finished.is_none() {
        let reason = FinishCause::Recovered;
        append(
            &mut file,
            &Entry::new(replayed.ended_at, Body::Finished { reason }),
        )?;
        replayed.finished = Some(reason);
    }
    let mut state = ride.state();
    if !state.finished {
        state.finished = true;
        ride.write_state(&state)?;
    }
    Ok(Closed::Ride(Box::new(Finalised {
        summary: replayed.summary(),
        skipped,
    })))
}

/// Makes the FIT file of a ride from its journal, and notes that it is there. Can be
/// repeated.
///
/// # Errors
/// [`FinaliseError`].
pub fn export(ride: &RideDir) -> Result<(), FinaliseError> {
    let Some(read) = read(&open(ride)?)? else {
        return Err(FinaliseError::NothingToRecover);
    };
    write_atomically(&ride.fit_path(), &fit::encode(&read.ride)?)?;
    let mut state = ride.state();
    state.exported = true;
    Ok(ride.write_state(&state)?)
}

/// [`close`] and [`export`] in one, for who has nothing to do in between. A recording
/// without a ride is marked as finished, so that it is not offered again; its files
/// are left alone.
///
/// # Errors
/// [`FinaliseError`].
pub fn finalise(ride: &RideDir) -> Result<Finalised, FinaliseError> {
    match close(ride)? {
        Closed::Ride(finalised) => {
            export(ride)?;
            Ok(*finalised)
        }
        Closed::Nothing => {
            let mut state = ride.state();
            state.finished = true;
            ride.write_state(&state)?;
            Err(FinaliseError::NothingToRecover)
        }
    }
}

/// Opens the journal, unless somebody writes it.
fn open(ride: &RideDir) -> Result<File, FinaliseError> {
    let file = OpenOptions::new()
        .read(true)
        .append(true)
        .open(ride.journal_path())?;
    lock(&file).map_err(|error| match error.kind() {
        io::ErrorKind::WouldBlock => FinaliseError::StillRecording,
        _ => FinaliseError::Io(error),
    })?;
    Ok(file)
}

fn from_the_start(mut file: &File) -> io::Result<BufReader<&File>> {
    file.seek(SeekFrom::Start(0))?;
    Ok(BufReader::new(file))
}

/// A journal read to its end.
struct Read {
    ride: Ride,
    skipped: ReadStats,
}

/// Replays a journal; `None` if there is no ride in it.
fn read(file: &File) -> Result<Option<Read>, FinaliseError> {
    let mut journal = match JournalReader::new(from_the_start(file)?) {
        Ok(journal) => journal,
        Err(ReadError::Io(error)) => return Err(error.into()),
        Err(ReadError::UnsupportedVersion(version)) => {
            return Err(FinaliseError::UnsupportedVersion(version));
        }
        Err(ReadError::NotAJournal) if has_riding(file)? => {
            return Err(FinaliseError::Damaged("its first line cannot be read"));
        }
        Err(ReadError::NotAJournal) => return Ok(None),
    };
    let mut replay = Replay::new(journal.header().clone());
    let mut signs = Signs::default();
    for entry in &mut journal {
        let entry = entry?;
        signs.take(&entry);
        replay.apply(&entry);
    }
    let skipped = journal.stats();
    match replay.finish() {
        Ok(ride) => Ok(Some(Read { ride, skipped })),
        Err(ReplayError::Io(error)) => Err(error.into()),
        Err(ReplayError::NothingRecorded) if signs.of_a_ride().is_some() => {
            Err(FinaliseError::Damaged("its timer never seems to run"))
        }
        Err(ReplayError::NothingRecorded) => Ok(None),
    }
}

/// Whether the lines of a journal without its header show somebody riding.
fn has_riding(file: &File) -> io::Result<bool> {
    let mut signs = Signs::default();
    for line in from_the_start(file)?.split(b'\n') {
        if let Ok(entry) = serde_json::from_slice::<Entry>(&line?) {
            signs.take(&entry);
        }
    }
    Ok(signs.of_a_ride().is_some())
}

/// Appends an entry to a journal that may end in a torn line.
fn append(file: &mut File, entry: &Entry) -> io::Result<()> {
    let is_line_open = ends_mid_line(file)?;
    let mut writer = JournalWriter::resume(file, entry.at, is_line_open);
    writer.append(entry).map_err(|error| match error {
        WriteError::Io(error) => error,
        WriteError::Unreadable => io::ErrorKind::InvalidInput.into(),
    })?;
    Ok(())
}
