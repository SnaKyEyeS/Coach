//! The thread of a ride and its devices.

use std::io;
use std::thread::JoinHandle;

use tokio::runtime::{Builder, Handle};
use tokio::sync::oneshot;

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
/// Dropping it ends what still runs on it, without waiting for a disk: close the app first.
#[derive(Debug)]
pub struct RideThread {
    handle: Handle,
    /// Dropped to end it.
    goes_on: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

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
        let (goes_on, ended) = oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name(NAME.to_owned())
            .spawn(move || {
                // Never sent. A task that panics ends alone: tokio sees to that.
                let _ = runtime.block_on(ended);
                runtime.shutdown_background();
            })?;
        Ok(Self {
            handle,
            goes_on: Some(goes_on),
            thread: Some(thread),
        })
    }

    /// The runtime on it.
    #[must_use]
    pub fn handle(&self) -> &Handle {
        &self.handle
    }
}

impl Drop for RideThread {
    fn drop(&mut self) {
        drop(self.goes_on.take());
        if let Some(thread) = self.thread.take() {
            // It ends between two tasks.
            let _ = thread.join();
        }
    }
}
