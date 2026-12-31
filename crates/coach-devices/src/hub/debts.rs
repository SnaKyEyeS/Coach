//! The trainers that may still hold a load: control of them was taken, and nothing
//! has confirmed that they were released.
//!
//! A trainer goes on braking after the app that told it to is gone. So what is owed
//! to it is written down before control is taken and struck out once it is released;
//! whatever happens in between, the next run of the app finds it.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tokio::task::spawn_blocking;
use tokio::time::timeout;

/// How long taking control waits for the disk. One that hangs must not keep anybody
/// from riding.
const PATIENCE: Duration = Duration::from_secs(2);

/// A trainer that may still hold a load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Debt {
    /// Its address.
    pub address: String,
    /// Its name.
    pub name: String,
    /// Since when: the first time control was taken without a release after it.
    pub since: Timestamp,
}

/// Where what goes wrong with the file is said.
#[derive(Clone)]
struct Log(Arc<dyn Fn(&str) + Send + Sync>);

impl Default for Log {
    fn default() -> Self {
        Self(Arc::new(|line| eprintln!("{line}")))
    }
}

impl fmt::Debug for Log {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Log")
    }
}

/// Every trainer that may still hold a load. In memory only, or also in a file.
#[derive(Debug, Default)]
pub struct Debts {
    file: Option<PathBuf>,
    log: Log,
    owed: Mutex<Vec<Debt>>,
    /// Held while the file is written.
    writing: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Debts {
    /// Those an earlier run has left in this file, which is kept up to date from now
    /// on. No file: none. One that cannot be read counts as none, and is kept aside.
    #[must_use]
    pub fn kept_in(file: impl Into<PathBuf>) -> Self {
        Self::read(file.into(), Log::default())
    }

    /// The same, with what goes wrong with the file told to this log.
    #[must_use]
    pub fn told_in(file: impl Into<PathBuf>, log: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self::read(file.into(), Log(Arc::new(log)))
    }

    fn read(file: PathBuf, log: Log) -> Self {
        let read = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        };
        let owed = read.unwrap_or_else(|error| {
            // Not to be written over: somebody may still make something of it.
            let kept = match keep_aside(&file) {
                Ok(aside) => format!("it is kept as {}", aside.display()),
                Err(error) => format!("it could not be kept aside: {error}"),
            };
            (log.0)(&format!(
                "the list of trainers that may still hold a load, {}, cannot be read: {error}; \
                 {kept}",
                file.display()
            ));
            Vec::new()
        });
        Self {
            file: Some(file),
            log,
            owed: Mutex::new(owed),
            writing: Mutex::default(),
        }
    }

    /// All of them, the oldest first.
    #[must_use]
    pub fn all(&self) -> Vec<Debt> {
        lock(&self.owed).clone()
    }

    /// Whether the trainer with this address is among them.
    #[must_use]
    pub fn has(&self, address: &str) -> bool {
        lock(&self.owed).iter().any(|debt| debt.address == address)
    }

    /// Control of this trainer is about to be taken.
    pub(super) fn owe(&self, address: &str, name: &str) {
        let mut owed = lock(&self.owed);
        if !owed.iter().any(|debt| debt.address == address) {
            owed.push(Debt {
                address: address.to_owned(),
                name: name.to_owned(),
                since: Timestamp::now(),
            });
        }
    }

    /// Its release is confirmed.
    pub(super) fn settle(self: &Arc<Self>, address: &str) {
        lock(&self.owed).retain(|debt| debt.address != address);
        let this = Arc::clone(self);
        // Nobody waits for it: at worst a trainer is released once too often.
        drop(spawn_blocking(move || this.write_and_tell()));
    }

    /// Returns once the file says what is owed now, or the disk takes too long.
    pub(super) async fn written(self: &Arc<Self>) {
        if self.file.is_none() {
            return;
        }
        let this = Arc::clone(self);
        // Without a disk the ride goes on: the release at its end needs none.
        let write = spawn_blocking(move || this.write_and_tell());
        let _ = timeout(PATIENCE, write).await;
    }

    fn write_and_tell(&self) {
        if let Err(error) = self.write() {
            (self.log.0)(&format!(
                "the list of trainers that may still hold a load cannot be written: {error}"
            ));
        }
    }

    /// Writes what is owed at this moment, so that it does not matter in which order
    /// several come to it.
    fn write(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let _alone = lock(&self.writing);
        let owed = self.all();
        if owed.is_empty() {
            return match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        write_whole(file, &serde_json::to_vec_pretty(&owed)?)
    }
}

/// Renames a file that cannot be read to a name nothing has yet.
fn keep_aside(file: &Path) -> io::Result<PathBuf> {
    let mut aside = file.with_extension("unreadable");
    let mut number = 1;
    while aside.try_exists()? {
        number += 1;
        aside = file.with_extension(format!("unreadable-{number}"));
    }
    fs::rename(file, &aside)?;
    Ok(aside)
}

/// The old content or the new, never part of either.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(temporary, path)
}
