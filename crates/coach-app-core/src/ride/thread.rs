//! The thread of a ride and its devices.

use std::fmt;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use tokio::runtime::{Builder, Handle};
use tokio::sync::oneshot;

use crate::app::Log;

/// The name of the thread, for whoever looks at the process.
pub const NAME: &str = "coach-ride";

/// A thread that carries the devices and a ride's control loop, and nothing else: what the
/// trainer is told, what it and the meters say, and its release. Give its
/// [`handle`](Self::handle) to the app as [`Options::rides`](crate::Options::rides).
///
/// Every other task of the app may then block the threads that it shares with others, by
/// mistake or because a disk hangs: the ride does not feel it. **Nothing that may wait runs
/// here**: no store, no file, no lock that somebody holds over one. What a ride does with files
/// it does on this runtime's threads for that (`spawn_blocking`), which are its own too.
///
/// Its clock is the real one. A test that moves the clock by hand has one runtime for all, and
/// gives the app none of these.
///
/// Dropping it ends what still runs on it, without waiting for a disk: close the app first. It
/// ends between two tasks. Should one of them never come back, against the rule, it is waited
/// for some seconds only and then left behind, for the program must be able to end: a trainer
/// that was not released by then is written down as [owed](coach_devices::hub::Debts), and the
/// next start releases it.
pub struct RideThread {
    handle: Handle,
    /// Dropped to end it.
    goes_on: Option<oneshot::Sender<()>>,
    /// Closed by the thread when it ends.
    ended: mpsc::Receiver<()>,
    log: Log,
}

/// How long the end of the thread is waited for. No task keeps it for a hundredth of that.
const PATIENCE: Duration = Duration::from_secs(5);

impl RideThread {
    /// Starts it.
    ///
    /// # Errors
    /// If the system gives no thread or no runtime.
    pub fn start() -> io::Result<Self> {
        let runtime = Builder::new_current_thread()
            .enable_all()
            // Those that may wait.
            .thread_name("coach-ride-disk")
            .build()?;
        let handle = runtime.handle().clone();
        let (goes_on, dropped) = oneshot::channel::<()>();
        let (lives, ended) = mpsc::channel::<()>();
        std::thread::Builder::new()
            .name(NAME.to_owned())
            .spawn(move || {
                // Never sent. A task that panics ends alone: tokio sees to that.
                let _ = runtime.block_on(dropped);
                runtime.shutdown_background();
                drop(lives);
            })?;
        Ok(Self {
            handle,
            goes_on: Some(goes_on),
            ended,
            log: Arc::new(|_| {}),
        })
    }

    /// Says here if it could not be ended.
    #[must_use]
    pub fn with_log(mut self, log: Log) -> Self {
        self.log = log;
        self
    }

    /// The runtime on it.
    #[must_use]
    pub fn handle(&self) -> &Handle {
        &self.handle
    }
}

impl fmt::Debug for RideThread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RideThread").finish_non_exhaustive()
    }
}

impl Drop for RideThread {
    fn drop(&mut self) {
        drop(self.goes_on.take());
        if self.ended.recv_timeout(PATIENCE) == Err(RecvTimeoutError::Timeout) {
            (self.log)(
                "the ride's thread does not end and is left behind: a trainer that still holds a \
                 load is released at the next start",
            );
        }
    }
}
