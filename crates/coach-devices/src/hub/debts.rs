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
use std::sync::atomic::{AtomicBool, Ordering};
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
        // Not `eprintln!`, which panics if nobody can take the line.
        Self(Arc::new(|line| drop(writeln!(io::stderr(), "{line}"))))
    }
}

impl Log {
    fn say(&self, line: &str) {
        (self.0)(line);
    }

    fn unreadable(&self, file: &Path, error: &dyn fmt::Display, kept: &str) {
        self.say(&format!(
            "the list of trainers that may still hold a load, {}, cannot be read: {error}; {kept}",
            file.display()
        ));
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
    /// The file was there at the start and could not be read: what it holds is not in
    /// `owed`. It is left for the next start, until something has to be written.
    is_unread: AtomicBool,
    /// Held while the file is written.
    writing: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Debts {
    /// Those an earlier run has left in this file, which is kept up to date from now
    /// on. No file: none. One that makes no sense counts as none, and is kept aside. One
    /// that cannot be read counts as none as well, and stays for the next start, unless
    /// something has to be written before: then it is kept aside.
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
        let (owed, is_unread) = match fs::read(&file) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(owed) => (owed, false),
                Err(error) => {
                    let kept = put_aside(&file);
                    log.unreadable(&file, &error, &kept);
                    (Vec::new(), false)
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Vec::new(), false),
            // The disk's fault, not the list's: it may be read next time.
            Err(error) => {
                log.unreadable(&file, &error, "it is left for the next start");
                (Vec::new(), true)
            }
        };
        Self {
            file: Some(file),
            log,
            owed: Mutex::new(owed),
            is_unread: AtomicBool::new(is_unread),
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
            self.log.say(&format!(
                "the list of trainers that may still hold a load cannot be written: {error}"
            ));
        }
    }

    /// Removes what a run that died while writing has left beside the file. For the
    /// start of whoever writes the list, not of whoever only reads it: a write under
    /// way has its file there.
    pub(super) fn clear_leftover(&self) {
        if let Some(file) = &self.file {
            let _alone = lock(&self.writing);
            // If it stays, the next write writes over it; nothing ever reads it.
            drop(fs::remove_file(temporary_for(file)));
        }
    }

    /// Writes what is owed at this moment, so that it does not matter in which order
    /// several come to it.
    fn write(&self) -> io::Result<()> {
        self.write_in_steps(&mut || Ok(()))
    }

    /// The list is replaced, or removed, in one step of the file system: whenever the
    /// app dies, the next start finds the old list or the new one.
    ///
    /// `step` is asked before anything is done and after each thing that changes the
    /// disk. The tests let it fail, which leaves the disk as a death there would.
    fn write_in_steps(&self, step: &mut Step<'_>) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let _alone = lock(&self.writing);
        let owed = self.all();
        step()?;
        let new = if owed.is_empty() {
            None
        } else {
            Some(write_beside(
                file,
                &serde_json::to_vec_pretty(&owed)?,
                step,
            )?)
        };
        // Not before: a list that cannot be written leaves everything as it was.
        if self.is_unread.load(Ordering::Relaxed) {
            // It gets a second name and keeps its own until the new one takes it. If it
            // cannot be kept, it is not written over.
            let kept = keep_too(file)?;
            if let Some(aside) = kept {
                sync_folder(file)?;
                self.log.say(&format!(
                    "the list of trainers that could not be read is written anew; it is kept \
                     as {}",
                    aside.display()
                ));
            }
            self.is_unread.store(false, Ordering::Relaxed);
            step()?;
        }
        match new {
            // The old content or the new, never part of either.
            Some(new) => fs::rename(new, file)?,
            None => match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            },
        }
        step()?;
        sync_folder(file)?;
        step()
    }
}

/// What the writer asks between the things that it does.
type Step<'a> = dyn FnMut() -> io::Result<()> + 'a;

/// Keeps a file from being written over, for somebody may still make something of it, and
/// says what became of it.
fn put_aside(file: &Path) -> String {
    match keep_aside(file) {
        Ok(aside) => format!("it is kept as {}", aside.display()),
        Err(error) => format!("it could not be kept aside: {error}"),
    }
}

/// Renames a file that makes no sense to a name nothing has yet.
fn keep_aside(file: &Path) -> io::Result<PathBuf> {
    let aside = free_name(file)?;
    fs::rename(file, &aside)?;
    Ok(aside)
}

/// Gives a file that could not be read a second name, under which it stays when a new
/// list takes its own. None if it is gone.
fn keep_too(file: &Path) -> io::Result<Option<PathBuf>> {
    let aside = free_name(file)?;
    // A folder in the list's place holds no list, and has to make way.
    if file.is_dir() {
        fs::rename(file, &aside)?;
        return Ok(Some(aside));
    }
    match fs::hard_link(file, &aside) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        // A file system without second names: a copy, if it can be read by now.
        Err(_) => {
            fs::copy(file, &aside)?;
            File::open(&aside)?.sync_all()?;
        }
    }
    Ok(Some(aside))
}

/// The first name to keep a list under that nothing has yet.
fn free_name(file: &Path) -> io::Result<PathBuf> {
    let mut aside = file.with_extension("unreadable");
    let mut number = 1;
    while aside.try_exists()? {
        number += 1;
        aside = file.with_extension(format!("unreadable-{number}"));
    }
    Ok(aside)
}

/// Where the next list is written before it takes the file's place.
fn temporary_for(file: &Path) -> PathBuf {
    file.with_extension("tmp")
}

/// Writes what is to take the place of a file beside it, down to the disk. Its path.
fn write_beside(path: &Path, bytes: &[u8], step: &mut Step<'_>) -> io::Result<PathBuf> {
    let temporary = temporary_for(path);
    let mut file = File::create(&temporary)?;
    step()?;
    file.write_all(bytes)?;
    step()?;
    file.sync_all()?;
    step()?;
    Ok(temporary)
}

/// A name given or taken is on the disk only with its folder.
fn sync_folder(file: &Path) -> io::Result<()> {
    let folder = match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    File::open(folder)?.sync_all()
}

#[cfg(test)]
mod tests;
