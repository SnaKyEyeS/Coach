//! The trainers that may still hold a load: control of them was taken, and nothing
//! has confirmed that they were released.
//!
//! A trainer goes on braking after the app that told it to is gone. So what is owed
//! to it is written down before control is taken and struck out once it is released;
//! whatever happens in between, the next run of the app finds it.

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

/// Every trainer that may still hold a load. In memory only, or also in a file.
#[derive(Debug, Default)]
pub struct Debts {
    file: Option<PathBuf>,
    owed: Mutex<Vec<Debt>>,
    /// Held while the file is written.
    writing: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Debts {
    /// Those an earlier run has left in this file, which is kept up to date from now
    /// on. No file: none. One that cannot be read counts as none.
    #[must_use]
    pub fn kept_in(file: impl Into<PathBuf>) -> Self {
        let file = file.into();
        let owed = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file: Some(file),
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
        drop(spawn_blocking(move || this.write()));
    }

    /// Returns once the file says what is owed now, or the disk takes too long.
    pub(super) async fn written(self: &Arc<Self>) {
        if self.file.is_none() {
            return;
        }
        let this = Arc::clone(self);
        // Without a disk the ride goes on: the release at its end needs none.
        let _ = timeout(PATIENCE, spawn_blocking(move || this.write())).await;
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

/// The old content or the new, never part of either.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(temporary, path)
}
