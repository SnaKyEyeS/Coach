//! Reading a journal back, however it ended.

use std::io::{self, BufRead};

use serde::Deserialize;

use super::entry::{Body, Entry};
use super::header::{FORMAT, Header, VERSION};

/// Longest session time taken as real; a larger one is a damaged line.
const MAX_SESSION_MS: u64 = 365 * 24 * 3600 * 1000;

/// A journal cannot be read at all.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// The storage failed.
    #[error("could not read the journal: {0}")]
    Io(#[from] io::Error),
    /// There is no complete header: an empty, torn or foreign file.
    #[error("not a ride journal")]
    NotAJournal,
    /// Written by a newer app.
    #[error("journal version {0} is newer than this app understands")]
    UnsupportedVersion(u32),
}

/// What a reader had to leave out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReadStats {
    /// Entries of a kind this version does not know.
    pub unknown_kinds: u64,
    /// Lines that could not be understood.
    pub corrupt_lines: u64,
    /// The last line was cut off.
    pub torn_tail: bool,
}

#[derive(Deserialize)]
struct Probe {
    format: String,
    version: u32,
}

/// Streams the entries of a journal. An `Err` item is a failure of the storage;
/// damaged lines are skipped and counted in [`stats`](Self::stats).
#[derive(Debug)]
pub struct JournalReader<R> {
    input: R,
    header: Header,
    stats: ReadStats,
    line: Vec<u8>,
    is_done: bool,
}

impl<R: BufRead> JournalReader<R> {
    /// Reads the header.
    ///
    /// # Errors
    /// [`ReadError`].
    pub fn new(mut input: R) -> Result<Self, ReadError> {
        let mut line = Vec::new();
        input.read_until(b'\n', &mut line)?;
        let probe: Probe = serde_json::from_slice(&line).map_err(|_| ReadError::NotAJournal)?;
        if probe.format != FORMAT {
            return Err(ReadError::NotAJournal);
        }
        if probe.version > VERSION {
            return Err(ReadError::UnsupportedVersion(probe.version));
        }
        let header = serde_json::from_slice(&line).map_err(|_| ReadError::NotAJournal)?;
        Ok(Self {
            input,
            header,
            stats: ReadStats::default(),
            line,
            is_done: false,
        })
    }

    /// The header.
    #[must_use]
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// What has been skipped so far.
    #[must_use]
    pub fn stats(&self) -> ReadStats {
        self.stats
    }
}

impl<R: BufRead> Iterator for JournalReader<R> {
    type Item = io::Result<Entry>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.is_done {
            self.line.clear();
            match self.input.read_until(b'\n', &mut self.line) {
                Ok(0) => self.is_done = true,
                Ok(_) => {
                    if self.line.iter().all(u8::is_ascii_whitespace) {
                        continue;
                    }
                    match serde_json::from_slice::<Entry>(&self.line) {
                        Ok(entry) if entry.body == Body::Unknown => self.stats.unknown_kinds += 1,
                        Ok(entry) if entry.at.0 <= MAX_SESSION_MS && entry.body.is_finite() => {
                            return Some(Ok(entry));
                        }
                        _ if self.line.ends_with(b"\n") => self.stats.corrupt_lines += 1,
                        _ => self.stats.torn_tail = true,
                    }
                }
                Err(error) => {
                    self.is_done = true;
                    return Some(Err(error));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
