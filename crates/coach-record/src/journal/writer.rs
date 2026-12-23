//! Writing a journal as the ride happens.

use std::fs::File;
use std::io::{self, Write};
use std::time::Duration;

use coach_core::units::Instant;

use super::entry::{Body, Entry};
use super::header::Header;

/// How often the journal is forced to the disk by default.
pub const DEFAULT_SYNC_INTERVAL: Duration = Duration::from_secs(5);

/// Where a journal goes: something that can also be made durable.
pub trait Sink: Write {
    /// Returns once everything written would survive a power cut.
    ///
    /// # Errors
    /// Whatever the storage reports.
    fn sync(&mut self) -> io::Result<()>;
}

impl Sink for File {
    fn sync(&mut self) -> io::Result<()> {
        self.sync_data()
    }
}

/// An entry could not be recorded.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// The storage failed. The next append starts on a fresh line.
    #[error("could not write the journal: {0}")]
    Io(#[from] io::Error),
    /// The entry holds an infinite number or not a number, or is of the unknown
    /// kind: it could not be read back.
    #[error("the entry could not be read back")]
    Unreadable,
}

/// Appends entries to a journal.
///
/// Every line is handed to the operating system as soon as it is appended, in
/// one write, so a crash of the app loses nothing. It is forced to the disk
/// when a session-time interval has passed since the last time, and at once on
/// a pause and at the end, so a power cut loses at most that interval. Call
/// [`tick`](Self::tick) regularly so that the interval also passes in silence.
#[derive(Debug)]
pub struct JournalWriter<S: Sink> {
    sink: S,
    sync_interval: Duration,
    latest: Instant,
    synced_at: Instant,
    is_dirty: bool,
    /// The last write failed, possibly half way through a line.
    is_line_open: bool,
}

impl<S: Sink> JournalWriter<S> {
    /// Starts a journal by writing its header, and syncs.
    ///
    /// # Errors
    /// [`WriteError`].
    pub fn create(sink: S, header: &Header) -> Result<Self, WriteError> {
        let mut writer = Self::resume(sink, Instant(header.origin_ms), false);
        writer.write_line(header)?;
        writer.sync()?;
        Ok(writer)
    }

    /// Continues an existing journal. `is_line_open` says that it does not end
    /// with a newline, so that what follows starts on a fresh line.
    pub(crate) fn resume(sink: S, latest: Instant, is_line_open: bool) -> Self {
        Self {
            sink,
            sync_interval: DEFAULT_SYNC_INTERVAL,
            latest,
            synced_at: latest,
            is_dirty: false,
            is_line_open,
        }
    }

    /// Sets how much session time may pass before the journal is synced.
    pub fn set_sync_interval(&mut self, interval: Duration) {
        self.sync_interval = interval;
    }

    /// Records one entry.
    ///
    /// # Errors
    /// [`WriteError`].
    pub fn append(&mut self, entry: &Entry) -> Result<(), WriteError> {
        if !entry.body.is_finite() || entry.body == Body::Unknown {
            return Err(WriteError::Unreadable);
        }
        self.write_line(entry)?;
        self.latest = self.latest.max(entry.at);
        if matches!(entry.body, Body::Pause { .. } | Body::Finished { .. }) {
            self.sync()?;
        } else {
            self.tick(self.latest)?;
        }
        Ok(())
    }

    /// Syncs if the interval has passed at session time `now`.
    ///
    /// # Errors
    /// [`WriteError::Io`].
    pub fn tick(&mut self, now: Instant) -> Result<(), WriteError> {
        let waited = u128::from(now.millis_since(self.synced_at));
        if self.is_dirty && waited >= self.sync_interval.as_millis() {
            self.latest = self.latest.max(now);
            self.sync()?;
        }
        Ok(())
    }

    /// Forces everything written to the disk now.
    ///
    /// # Errors
    /// [`WriteError::Io`].
    pub fn sync(&mut self) -> Result<(), WriteError> {
        self.sink.flush()?;
        self.sink.sync()?;
        self.is_dirty = false;
        self.synced_at = self.latest;
        Ok(())
    }

    /// The sink, for inspection.
    #[must_use]
    pub fn sink(&self) -> &S {
        &self.sink
    }

    /// Gives the sink back, without syncing.
    #[must_use]
    pub fn into_sink(self) -> S {
        self.sink
    }

    fn write_line(&mut self, value: &impl serde::Serialize) -> Result<(), WriteError> {
        let mut line = Vec::with_capacity(128);
        if self.is_line_open {
            line.push(b'\n');
        }
        serde_json::to_writer(&mut line, value).map_err(io::Error::from)?;
        line.push(b'\n');
        self.is_line_open = true;
        self.sink.write_all(&line)?;
        self.is_line_open = false;
        self.is_dirty = true;
        Ok(())
    }
}

/// A journal in memory, for tests and tools.
impl Sink for Vec<u8> {
    fn sync(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<S: Sink + ?Sized> Sink for &mut S {
    fn sync(&mut self) -> io::Result<()> {
        (**self).sync()
    }
}

#[cfg(test)]
mod tests;
