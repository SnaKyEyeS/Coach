//! Copies of the database, in a directory beside it.
//!
//! ```text
//! <data directory>/backups/2026-12-24T18-00-00Z.db                    the first start of a day
//! <data directory>/backups/2026-12-24T18-00-00Z-before-version-2.db   before a migration
//! ```
//!
//! - A copy is whole or not there: it is made under another name and looked over first.
//!   Only the user can read it.
//! - No migration without a copy. A copy of the day that cannot be made does not keep
//!   the app from starting: [`Store::backup_problem`](crate::Store::backup_problem).
//! - The rides are not in it. Each is its own journal, and the index can be made again.
//! - To go back: close Coach, delete `coach.db`, `coach.db-wal` and `coach.db-shm`, and
//!   put a copy in place of `coach.db`.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::Offset;
use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;

use crate::Error;

/// How many copies of a day are kept, and how many from before migrations.
const DAYS_KEPT: usize = 14;
const MIGRATIONS_KEPT: usize = 10;
/// What a copy that was not finished ends in, and when it is nobody's any more.
const UNFINISHED: &str = "partial";
const ABANDONED: Duration = Duration::from_secs(3600);
const STAMP: &str = "%Y-%m-%dT%H-%M-%SZ";
/// The length of a stamp.
const STAMP_BYTES: usize = 20;
const BEFORE: &str = "-before-version-";

/// The copies of a database.
#[derive(Debug, Clone)]
pub(crate) struct Backups {
    directory: PathBuf,
}

/// A copy, by what its name says.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Copied {
    made_at: DateTime,
    is_before_migration: bool,
    path: PathBuf,
}

impl Copied {
    /// `None` for any other file.
    fn of(path: PathBuf) -> Option<Self> {
        let name = path.file_name()?.to_str()?.strip_suffix(".db")?;
        let (stamp, rest) = name.split_at_checked(STAMP_BYTES)?;
        let is_before_migration = rest.starts_with(BEFORE);
        let made_at = DateTime::strptime(STAMP, stamp).ok()?;
        (rest.is_empty() || is_before_migration).then_some(Self {
            made_at,
            is_before_migration,
            path,
        })
    }
}

impl Backups {
    pub(crate) fn at(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Those there are, oldest first.
    fn all(&self) -> io::Result<Vec<Copied>> {
        let entries = match fs::read_dir(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut copies = Vec::new();
        for entry in entries {
            copies.extend(Copied::of(entry?.path()));
        }
        copies.sort();
        Ok(copies)
    }

    /// When the latest was made.
    pub(crate) fn last(&self) -> Option<Timestamp> {
        let last = self.all().ok()?.pop()?.made_at;
        Offset::UTC.to_timestamp(last).ok()
    }

    /// Makes the copy of the day, if there is none yet.
    pub(crate) fn of_the_day(&self, database: &Connection, now: Timestamp) -> Result<(), Error> {
        let today = Offset::UTC.to_datetime(now).date();
        let copies = self.all().map_err(Error::io(&self.directory))?;
        let is_of_today = |copy: &Copied| !copy.is_before_migration && copy.made_at.date() == today;
        if copies.iter().any(is_of_today) {
            return Ok(());
        }
        self.make(database, now, "")
    }

    /// Makes a copy before the database becomes one of version `to`.
    pub(crate) fn before_migration(
        &self,
        database: &Connection,
        now: Timestamp,
        to: u32,
    ) -> Result<(), Error> {
        self.make(database, now, &format!("{BEFORE}{to}"))
    }

    fn make(&self, database: &Connection, now: Timestamp, suffix: &str) -> Result<(), Error> {
        let stamp = Offset::UTC.to_datetime(now).strftime(STAMP);
        let path = self.directory.join(format!("{stamp}{suffix}.db"));
        let unfinished = path.with_extension(format!("{}.{UNFINISHED}", Uuid::now_v7().simple()));
        let made = self.write(database, &unfinished, &path);
        if made.is_err() {
            // The error matters, not this.
            let _ = fs::remove_file(&unfinished);
        }
        made?;
        self.tidy().map_err(Error::io(&self.directory))
    }

    fn write(&self, database: &Connection, unfinished: &Path, path: &Path) -> Result<(), Error> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.directory)
            .map_err(Error::io(&self.directory))?;
        // SQLite writes into a file that is empty, with the rights that has.
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(unfinished)
            .map_err(Error::io(path))?;
        database.execute("VACUUM INTO ?1", [unfinished.display().to_string()])?;
        look_over(unfinished)?;
        file.sync_all().map_err(Error::io(path))?;
        fs::rename(unfinished, path).map_err(Error::io(path))?;
        File::open(&self.directory)
            .and_then(|directory| directory.sync_all())
            .map_err(Error::io(&self.directory))
    }

    /// Deletes the oldest beyond what is kept, and what was never finished.
    fn tidy(&self) -> io::Result<()> {
        let (migrations, days): (Vec<_>, Vec<_>) = self
            .all()?
            .into_iter()
            .partition(|copy| copy.is_before_migration);
        for (copies, kept) in [(days, DAYS_KEPT), (migrations, MIGRATIONS_KEPT)] {
            let too_many = copies.len().saturating_sub(kept);
            for copy in &copies[..too_many] {
                fs::remove_file(&copy.path)?;
            }
        }
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let is_unfinished = entry.path().extension().is_some_and(|e| e == UNFINISHED);
            let age = || entry.metadata().ok()?.modified().ok()?.elapsed().ok();
            if is_unfinished && age().is_some_and(|age| age > ABANDONED) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

/// Reads a copy through. One that is damaged is none.
fn look_over(copy: &Path) -> Result<(), Error> {
    let copy = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let found: String = copy.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if found == "ok" {
        Ok(())
    } else {
        Err(Error::Damaged(found))
    }
}
