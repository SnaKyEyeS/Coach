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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    /// Held while the file is changed.
    writing: Mutex<()>,
    /// Held by the write that follows a release, of which there is one at a time.
    striking: Mutex<()>,
    /// Moves on when control is about to be taken and when the write for that begins: what
    /// a release's write has made ready before is then not to be used.
    takings: AtomicU64,
    /// It was said once that the folder cannot be synced.
    is_folder_told: AtomicBool,
    #[cfg(test)]
    disk: tests::Disk,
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
            ..Self::default()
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
        self.takings.fetch_add(1, Ordering::Relaxed);
    }

    /// Its release is confirmed.
    pub(super) fn settle(self: &Arc<Self>, address: &str) {
        lock(&self.owed).retain(|debt| debt.address != address);
        let this = Arc::clone(self);
        // Nobody waits for it: at worst a trainer is released once too often.
        drop(spawn_blocking(move || this.tell(this.strike())));
    }

    /// Returns once the file says what is owed now, or the disk takes too long.
    pub(super) async fn written(self: &Arc<Self>) {
        if self.file.is_none() {
            return;
        }
        let this = Arc::clone(self);
        // Without a disk the ride goes on: the release at its end needs none.
        let write = spawn_blocking(move || this.tell(this.write()));
        let _ = timeout(PATIENCE, write).await;
    }

    fn tell(&self, written: io::Result<()>) {
        if let Err(error) = written {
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
            // If it stays, the next write does away with it; nothing ever reads it.
            drop(fs::remove_file(temporary_for(file)));
        }
    }

    // The two writes are not alike, because their losses are not. Both put the new list in
    // the old one's place in one step, its content on the disk first: whenever the app
    // dies, the next start finds the one or the other.
    //
    // A debt that is *added* and lost is a trainer that is not released. Its write syncs the
    // file and then the folder, and taking control waits for it: for two syncs (three where
    // a list that was not read had to be copied), and before them for those of another
    // taking's write that is under way.
    //
    // A debt that is *struck out* and comes back is one release too many at the next start,
    // which only makes a load smaller. Its write leaves the folder unsynced, and syncs its
    // file without the lock that a taking waits for: a taking never waits for a sync of it.
    // The file it does sync, for the other debts that the list holds must not be lost.

    /// Writes what is owed at this moment, so that it does not matter in which order
    /// several come to it. For a debt that was added.
    fn write(&self) -> io::Result<()> {
        self.write_in_steps(&mut || Ok(()))
    }

    /// Writes what is owed at this moment, for a debt that was struck out.
    fn strike(&self) -> io::Result<()> {
        self.strike_in_steps(&mut || Ok(()))
    }

    /// [`write`](Self::write). `step` is asked before anything is done and after each thing
    /// that changes the disk. The tests let it fail, which leaves the disk as a death there
    /// would.
    fn write_in_steps(&self, step: &mut Step<'_>) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let _alone = lock(&self.writing);
        self.takings.fetch_add(1, Ordering::Relaxed);
        let owed = self.all();
        step()?;
        let new = self.write_beside(file, &owed, step)?;
        if let Some((_, ready)) = &new {
            self.sync(ready, "file synced")?;
            step()?;
        }
        let new = new.map(|(new, _)| new);
        // Not before: a list that cannot be written leaves everything as it was.
        let mut copy = None;
        if self.is_unread.load(Ordering::Relaxed) {
            copy = self.keep_unread(file);
            self.is_unread.store(false, Ordering::Relaxed);
            step()?;
        }
        self.take_place(file, new)?;
        step()?;
        // Not before the new list has its place: nothing is to hold that up.
        if let Some(copy) = copy {
            // The copy is there; whether it is on the disk, nothing here could mend.
            drop(File::open(copy).and_then(|copy| self.sync(&copy, "copy synced")));
        }
        // It covers both names, that of the list and that under which the old one is kept.
        self.sync_folder(file);
        step()
    }

    /// [`strike`](Self::strike), in steps as [`write_in_steps`](Self::write_in_steps) is.
    fn strike_in_steps(&self, step: &mut Step<'_>) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let _one = lock(&self.striking);
        step()?;
        let (new, takings) = {
            let _alone = lock(&self.writing);
            let takings = self.takings.load(Ordering::Relaxed);
            let owed = self.all();
            (self.write_beside(file, &owed, step)?, takings)
        };
        // Without the lock: a taking's write does not wait for this.
        if let Some((_, ready)) = &new {
            self.sync(ready, "file synced")?;
            step()?;
        }
        let _alone = lock(&self.writing);
        // A taking since then writes all that is owed, this release with it, and may have
        // done so already: what was made ready here is older, and the file beside the list
        // may be the taking's.
        if self.takings.load(Ordering::Relaxed) != takings {
            return Ok(());
        }
        // No taking's write came to it: the list that was not read is still in its place.
        if self.is_unread.load(Ordering::Relaxed) {
            drop(self.keep_unread(file));
            self.is_unread.store(false, Ordering::Relaxed);
            step()?;
        }
        self.take_place(file, new.map(|(new, _)| new))?;
        step()
    }

    /// Writes what is to take the place of the list beside it. Its path, and the file, which
    /// is not on the disk yet; none if nothing is owed. With `writing` held.
    fn write_beside(
        &self,
        file: &Path,
        owed: &[Debt],
        step: &mut Step<'_>,
    ) -> io::Result<Option<(PathBuf, File)>> {
        if owed.is_empty() {
            return Ok(None);
        }
        let bytes = serde_json::to_vec_pretty(owed)?;
        let temporary = temporary_for(file);
        // A new file, not the one of before emptied: a release's write may be syncing that
        // one, and emptying it would wait for the disk.
        if temporary.is_file() {
            drop(fs::remove_file(&temporary));
        }
        let mut new = File::create(&temporary)?;
        step()?;
        new.write_all(&bytes)?;
        step()?;
        Ok(Some((temporary, new)))
    }

    /// The new list, or none, in the place of the old one, in one step.
    fn take_place(&self, file: &Path, new: Option<PathBuf>) -> io::Result<()> {
        match new {
            // The old content or the new, never part of either.
            Some(new) => {
                fs::rename(new, file)?;
                self.note("renamed");
            }
            None => match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => self.note("removed"),
            },
        }
        Ok(())
    }

    /// Keeps the list that could not be read, if that can be done at all: the new one is
    /// written either way, for a debt that is certain is worth more than a list that nobody
    /// could read. The copy that has yet to be synced, if it took one.
    fn keep_unread(&self, file: &Path) -> Option<PathBuf> {
        let list = "the list of trainers that could not be read";
        match keep_too(file) {
            Ok(Some((aside, is_copy))) => {
                self.note("kept");
                self.log
                    .say(&format!("{list} is kept as {}", aside.display()));
                is_copy.then_some(aside)
            }
            Ok(None) => None,
            Err(error) => {
                self.log.say(&format!(
                    "{list} could not be kept aside: {error}; the new one is written over it"
                ));
                None
            }
        }
    }

    /// A name given or taken is on the disk only with its folder. Where that cannot be had,
    /// the list is written all the same.
    fn sync_folder(&self, file: &Path) {
        let folder = match file.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        let synced = File::open(folder).and_then(|folder| self.sync(&folder, "folder synced"));
        if let Err(error) = synced
            && !self.is_folder_told.swap(true, Ordering::Relaxed)
        {
            self.log.say(&format!(
                "the folder of the list of trainers that may still hold a load cannot be \
                 synced: {error}; the list is written, and a loss of power may bring back \
                 the one before"
            ));
        }
    }

    fn sync(&self, file: &File, what: &'static str) -> io::Result<()> {
        #[cfg(test)]
        self.disk.is_slow();
        file.sync_all()?;
        self.note(what);
        Ok(())
    }

    /// For the tests: what was done to the disk, in order.
    #[cfg_attr(not(test), allow(clippy::unused_self))]
    fn note(&self, what: &'static str) {
        #[cfg(test)]
        self.disk.note(what);
        #[cfg(not(test))]
        let _ = what;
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

/// Gives a file that could not be read another name, under which it stays when a new list
/// takes its own: a second name, so that it has its own until then; else a copy; else it is
/// renamed, and a death before the new list has its place leaves none. The name, and
/// whether it is a copy. None if the file is gone.
fn keep_too(file: &Path) -> io::Result<Option<(PathBuf, bool)>> {
    let aside = free_name(file)?;
    // A folder in the list's place holds no list, and has to make way.
    if !file.is_dir() {
        match fs::hard_link(file, &aside) {
            Ok(()) => return Ok(Some((aside, false))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => {}
        }
        // A file system without second names: a copy, if it can be read by now.
        if fs::copy(file, &aside).is_ok() {
            return Ok(Some((aside, true)));
        }
        // Not half a copy.
        drop(fs::remove_file(&aside));
    }
    fs::rename(file, &aside)?;
    Ok(Some((aside, false)))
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

#[cfg(test)]
mod tests;
