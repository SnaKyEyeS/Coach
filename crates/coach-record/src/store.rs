//! Where rides live: one directory per ride, named by its UTC start time.
//!
//! ```text
//! <root>/2026-12-22T17-00-00Z/
//!     journal.jsonl   the master record
//!     ride.fit        made from it
//!     state.json      what has been done with it
//! ```
//!
//! The writer of a ride holds an advisory lock on its journal, so that a ride
//! in progress, in this process or another, is never taken for a crashed one.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use coach_core::units::Instant;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::journal::{Body, Entry, Header, JournalReader, JournalWriter, ReadError, WriteError};

/// File name of the journal.
pub const JOURNAL: &str = "journal.jsonl";
/// File name of the FIT file.
pub const FIT_FILE: &str = "ride.fit";
/// File name of the state.
pub const STATE: &str = "state.json";

/// What has been done with a ride.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RideState {
    /// Nothing more will be recorded.
    pub finished: bool,
    /// `ride.fit` has been written.
    pub exported: bool,
    /// The platforms it was uploaded to, by name.
    pub uploads: BTreeMap<String, Upload>,
}

/// One upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Upload {
    /// When.
    pub at: Timestamp,
    /// The platform's identifier of the ride, if it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
}

/// The directory holding all rides.
#[derive(Debug, Clone)]
pub struct RideStore {
    root: PathBuf,
}

/// The directory of one ride.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RideDir {
    path: PathBuf,
}

impl RideStore {
    /// The rides under `root`, which need not exist yet.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Makes the directory of a new ride and starts its journal.
    ///
    /// # Errors
    /// [`WriteError`].
    pub fn create(&self, header: &Header) -> Result<(RideDir, JournalWriter<File>), WriteError> {
        fs::create_dir_all(&self.root)?;
        let ride = self.new_dir(header.started_at)?;
        let file = OpenOptions::new()
            .append(true)
            .create_new(true)
            .open(ride.journal_path())?;
        lock(&file)?;
        let writer = JournalWriter::create(file, header)?;
        ride.write_state(&RideState::default())?;
        sync_dir(&ride.path)?;
        sync_dir(&self.root)?;
        Ok((ride, writer))
    }

    /// Every ride, oldest first.
    ///
    /// # Errors
    /// If the root exists and cannot be listed.
    pub fn rides(&self) -> io::Result<Vec<RideDir>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut rides = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.join(JOURNAL).is_file() {
                rides.push(RideDir { path });
            }
        }
        rides.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(rides)
    }

    /// The rides that were never finished and are not being recorded now: what
    /// crash recovery has to look at.
    ///
    /// # Errors
    /// As [`rides`](Self::rides).
    pub fn unfinished(&self) -> io::Result<Vec<RideDir>> {
        let mut rides = self.rides()?;
        // A ride that cannot even be opened is left for the caller to find out.
        rides.retain(|ride| !ride.state().finished && !ride.is_being_recorded().unwrap_or(false));
        Ok(rides)
    }

    fn new_dir(&self, started_at: Timestamp) -> io::Result<RideDir> {
        let name = started_at.strftime("%Y-%m-%dT%H-%M-%SZ").to_string();
        let mut path = self.root.join(&name);
        let mut number = 1;
        loop {
            match fs::create_dir(&path) {
                Ok(()) => return Ok(RideDir { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    number += 1;
                    path = self.root.join(format!("{name}-{number}"));
                }
                Err(error) => return Err(error),
            }
        }
    }
}

/// A ride that was interrupted, opened to be carried on. It counts as being
/// recorded for as long as the writer lives.
#[derive(Debug)]
pub struct Reopened {
    /// The journal's header.
    pub header: Header,
    /// Everything recorded so far, in order.
    pub entries: Vec<Entry>,
    /// Appends to the journal.
    pub writer: JournalWriter<File>,
}

/// An interrupted ride cannot be carried on. Its files are as they were.
#[derive(Debug, thiserror::Error)]
pub enum ReopenError {
    /// It has been ended.
    #[error("the ride is finished")]
    Finished,
    /// Someone is recording it.
    #[error("the ride is being recorded")]
    StillRecording,
    /// Its journal cannot be read.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// The storage failed.
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl RideDir {
    /// Opens the journal of an interrupted ride to go on with it.
    ///
    /// # Errors
    /// [`ReopenError`].
    pub fn reopen(&self) -> Result<Reopened, ReopenError> {
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .open(self.journal_path())?;
        lock(&file).map_err(|error| match error.kind() {
            io::ErrorKind::WouldBlock => ReopenError::StillRecording,
            _ => ReopenError::Io(error),
        })?;
        let mut journal = JournalReader::new(BufReader::new(&file))?;
        let entries = (&mut journal).collect::<io::Result<Vec<Entry>>>()?;
        let header = journal.header().clone();
        drop(journal);
        let is_finished = |entry: &Entry| matches!(entry.body, Body::Finished { .. });
        if self.state().finished || entries.iter().any(is_finished) {
            return Err(ReopenError::Finished);
        }
        let latest = entries.iter().map(|entry| entry.at).max();
        let latest = latest.unwrap_or(Instant(header.origin_ms));
        let is_line_open = ends_mid_line(&mut file)?;
        Ok(Reopened {
            header,
            entries,
            writer: JournalWriter::resume(file, latest, is_line_open),
        })
    }

    /// The ride in this directory.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The directory.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The journal's path.
    #[must_use]
    pub fn journal_path(&self) -> PathBuf {
        self.path.join(JOURNAL)
    }

    /// The FIT file's path.
    #[must_use]
    pub fn fit_path(&self) -> PathBuf {
        self.path.join(FIT_FILE)
    }

    /// Opens the journal for reading.
    ///
    /// # Errors
    /// [`ReadError`].
    pub fn read_journal(&self) -> Result<JournalReader<BufReader<File>>, ReadError> {
        JournalReader::new(BufReader::new(File::open(self.journal_path())?))
    }

    /// Whether a writer holds the journal.
    ///
    /// # Errors
    /// If the journal cannot be opened.
    pub fn is_being_recorded(&self) -> io::Result<bool> {
        let file = File::open(self.journal_path())?;
        // The lock taken by a successful try ends when the file is closed.
        match file.try_lock() {
            Ok(()) => Ok(false),
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    /// What has been done with the ride. A missing or damaged state file reads
    /// as nothing done, so that recovery looks at the ride again.
    #[must_use]
    pub fn state(&self) -> RideState {
        fs::read(self.path.join(STATE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Replaces the state.
    ///
    /// # Errors
    /// If it cannot be written.
    pub fn write_state(&self, state: &RideState) -> io::Result<()> {
        let mut bytes = serde_json::to_vec_pretty(state)?;
        bytes.push(b'\n');
        write_atomically(&self.path.join(STATE), &bytes)
    }

    /// Deletes the ride: its files, then its directory unless something else was
    /// put there.
    ///
    /// # Errors
    /// If a file cannot be deleted. A missing one is fine.
    pub fn delete(self) -> io::Result<()> {
        // The journal last: without it this is no longer a ride.
        for name in [FIT_FILE, STATE, JOURNAL] {
            match fs::remove_file(self.path.join(name)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        match fs::remove_dir(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::DirectoryNotEmpty => Err(error),
            _ => Ok(()),
        }
    }

    /// Notes that the ride was uploaded to `target`.
    ///
    /// # Errors
    /// If the state cannot be written.
    pub fn mark_uploaded(&self, target: &str, upload: Upload) -> io::Result<()> {
        let mut state = self.state();
        state.uploads.insert(target.to_owned(), upload);
        self.write_state(&state)
    }
}

/// Whether the last line of a journal was cut off.
pub(crate) fn ends_mid_line(file: &mut File) -> io::Result<bool> {
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last != *b"\n")
}

/// Takes the writer's lock. Whoever only looks whether a ride is being recorded, or
/// makes its files, holds it for a moment: that is waited for.
pub(crate) fn lock(file: &File) -> io::Result<()> {
    const PAUSE: Duration = Duration::from_millis(10);
    let mut attempts = 30;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) if attempts == 0 => {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            Err(TryLockError::WouldBlock) => {
                attempts -= 1;
                std::thread::sleep(PAUSE);
            }
        }
    }
}

/// Puts `bytes` at `path` such that the old or the new content is there, never
/// part of either. A file `path.tmp` is used on the way.
///
/// # Errors
/// If the file cannot be written; what was at `path` is then still there.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let written = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        // On a full disk what is left of it would only take more room.
        let _ = fs::remove_file(&temporary);
    }
    written?;
    path.parent().map_or(Ok(()), sync_dir)
}

/// Makes the names in a directory durable.
fn sync_dir(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}
