//! Opening the database, transactions, and telling who changed what.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use rusqlite::{Connection, ErrorCode, TransactionBehavior};
use uuid::Uuid;

use crate::backup::Backups;
use crate::change::{self, Area, Counters};
use crate::schema::{MIGRATIONS, Migration, migrate, version};
use crate::waiting::may_wait_here;
use crate::{DataDir, Error, Reader, SetAside, Writer};

/// How long to wait for another process that is writing.
const PATIENCE: Duration = Duration::from_secs(5);

/// Says what time it is.
pub type Clock = Arc<dyn Fn() -> Timestamp + Send + Sync>;

/// Gives the part of a new identifier that the time does not: see [`Id::from_parts`].
/// What one source gives within a millisecond should ascend, so that what was made
/// together sorts as it was made.
///
/// [`Id::from_parts`]: coach_core::model::Id::from_parts
pub type IdSource = Arc<dyn Fn() -> [u8; 10] + Send + Sync>;

/// The source of a rider's data: random.
#[must_use]
pub fn random_ids() -> IdSource {
    Arc::new(|| {
        // The last ten bytes of a fresh UUID of version 7 are random, and ascend
        // within a millisecond.
        let mut random = [0; 10];
        random.copy_from_slice(&Uuid::now_v7().as_bytes()[6..]);
        random
    })
}

/// A source that gives the same in every run: it counts. For what is generated and kept
/// in the repository, and for tests. Never for a rider's data: two runs of it make the
/// same identifiers.
#[must_use]
pub fn counted_ids() -> IdSource {
    let made = AtomicU64::new(0);
    Arc::new(move || {
        let mut counted = [0; 10];
        let next = made.fetch_add(1, Ordering::Relaxed) + 1;
        counted[2..].copy_from_slice(&next.to_be_bytes());
        counted
    })
}

/// Is told which areas a write has changed.
type Listener = Arc<dyn Fn(&BTreeSet<Area>) + Send + Sync>;
/// Is told of rows that cannot be read.
type SetAsideListener = Box<dyn Fn(&[SetAside]) + Send>;

/// The store. Cheap to clone; all clones are the same store. Calls block for as
/// long as the disk takes, usually well below a millisecond, and for seconds while another
/// reads or writes long: a task of an async runtime calls them on a thread that may wait
/// (`spawn_blocking`), which a debug build checks.
#[derive(Clone)]
pub struct Store {
    shared: Arc<Shared>,
}

struct Shared {
    dir: DataDir,
    clock: Clock,
    ids: IdSource,
    /// Where the rider is: which day a moment is.
    zone: TimeZone,
    database: Mutex<Database>,
    listeners: Mutex<Vec<Listener>>,
    set_aside: Mutex<AllSetAside>,
    /// Why there is no copy of today.
    backup_problem: Option<String>,
}

/// What could not be read since the store was opened, by table and identifier.
#[derive(Default)]
struct AllSetAside {
    known: BTreeMap<(&'static str, String), SetAside>,
    listener: Option<SetAsideListener>,
}

struct Database {
    connection: Connection,
    /// What of others' writing has been seen.
    data_version: i64,
    counters: Counters,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("dir", &self.shared.dir)
            .finish_non_exhaustive()
    }
}

/// Locks even if a panic has poisoned the lock: an open transaction was rolled
/// back when the panic passed it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Store {
    /// Opens the database in `dir`. Makes it if it is not there and brings it up
    /// to date if it is old.
    ///
    /// # Errors
    /// [`Error::NewerDatabase`], or another [`Error`].
    pub fn open(dir: DataDir) -> Result<Self, Error> {
        Self::open_with_clock(dir, Arc::new(Timestamp::now))
    }

    /// As [`open`](Self::open), with another idea of the time.
    ///
    /// # Errors
    /// As [`open`](Self::open).
    pub fn open_with_clock(dir: DataDir, clock: Clock) -> Result<Self, Error> {
        Self::open_in(dir, clock, TimeZone::system())
    }

    /// As [`open_with_clock`](Self::open_with_clock), for a rider in this time zone: it
    /// says which day "today" is.
    ///
    /// # Errors
    /// As [`open`](Self::open).
    pub fn open_in(dir: DataDir, clock: Clock, zone: TimeZone) -> Result<Self, Error> {
        Self::open_with_migrations(dir, clock, zone, MIGRATIONS)
    }

    pub(crate) fn open_with_migrations(
        dir: DataDir,
        clock: Clock,
        zone: TimeZone,
        migrations: &[Migration],
    ) -> Result<Self, Error> {
        Self::open_all(dir, clock, zone, migrations, random_ids())
    }

    /// As [`open_in`](Self::open_in), with another source of identifiers.
    ///
    /// # Errors
    /// As [`open`](Self::open).
    pub fn open_with_ids(
        dir: DataDir,
        clock: Clock,
        zone: TimeZone,
        ids: IdSource,
    ) -> Result<Self, Error> {
        Self::open_all(dir, clock, zone, MIGRATIONS, ids)
    }

    fn open_all(
        dir: DataDir,
        clock: Clock,
        zone: TimeZone,
        migrations: &[Migration],
        ids: IdSource,
    ) -> Result<Self, Error> {
        fs::create_dir_all(dir.root()).map_err(Error::io(dir.root()))?;
        let mut connection = Connection::open(dir.database())?;
        connection.busy_timeout(PATIENCE)?;
        // Before anything is changed: a database of a newer app is left alone.
        let (found, known) = (version(&connection)?, migrations.len() as u32);
        if found > known {
            return Err(Error::NewerDatabase { found, known });
        }
        use_wal(&connection)?;
        // FULL: a write that was confirmed survives a power cut. There are few.
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let backups = Backups::at(dir.backups());
        if (1..known).contains(&found) {
            backups.before_migration(&connection, clock(), known)?;
        }
        migrate(&mut connection, migrations, &clock().to_zoned(zone.clone()))?;
        // A database that was only just made has nothing in it.
        let copied = if found > 0 {
            backups.of_the_day(&connection, clock())
        } else {
            Ok(())
        };
        let database = Database {
            data_version: change::data_version(&connection)?,
            counters: change::counters(&connection)?,
            connection,
        };
        Ok(Self {
            shared: Arc::new(Shared {
                dir,
                clock,
                ids,
                zone,
                database: Mutex::new(database),
                listeners: Mutex::default(),
                set_aside: Mutex::default(),
                backup_problem: copied.err().map(|error| error.to_string()),
            }),
        })
    }

    /// Writes a copy of the database, as it is now, to a file that is not there.
    #[cfg(test)]
    pub(crate) fn copy_to(&self, path: &std::path::Path) -> Result<(), Error> {
        let database = lock(&self.shared.database);
        let path = path.display().to_string();
        database.connection.execute("VACUUM INTO ?1", [path])?;
        Ok(())
    }

    /// Where everything is kept.
    #[must_use]
    pub fn data_dir(&self) -> &DataDir {
        &self.shared.dir
    }

    /// Reads. Everything read inside `look` is of the same moment.
    ///
    /// The store is locked meanwhile: do not call it from inside.
    ///
    /// # Errors
    /// Whatever `look` returns, or an [`Error`] of the database.
    #[track_caller]
    pub fn read<R>(&self, look: impl FnOnce(&Reader<'_>) -> Result<R, Error>) -> Result<R, Error> {
        may_wait_here();
        let mut database = lock(&self.shared.database);
        let transaction = database.connection.transaction()?;
        let reader = Reader::new(&transaction);
        let result = look(&reader);
        let set_aside = reader.take_set_aside();
        drop(transaction);
        drop(database);
        self.set_aside(set_aside);
        result
    }

    /// Has `listener` told of the rows that cannot be read, of each once: of those found
    /// so far now, of others when they are come upon, together if they were read
    /// together. There is one listener. It must not use the store.
    pub fn on_set_aside(&self, listener: impl Fn(&[SetAside]) + Send + 'static) {
        let mut all = lock(&self.shared.set_aside);
        let known: Vec<SetAside> = all.known.values().cloned().collect();
        if !known.is_empty() {
            listener(&known);
        }
        all.listener = Some(Box::new(listener));
    }

    fn set_aside(&self, rows: Vec<SetAside>) {
        let mut all = lock(&self.shared.set_aside);
        let mut new = Vec::new();
        for row in rows {
            if let Entry::Vacant(place) = all.known.entry((row.table, row.id.clone())) {
                new.push(row.clone());
                place.insert(row);
            }
        }
        if let Some(listener) = all.listener.as_ref().filter(|_| !new.is_empty()) {
            listener(&new);
        }
    }

    /// When the latest copy of the database was made; none if there is none.
    #[must_use]
    pub fn last_backup(&self) -> Option<Timestamp> {
        Backups::at(self.shared.dir.backups()).last()
    }

    /// Why there is no copy of today, if none could be made when the store was opened.
    #[must_use]
    pub fn backup_problem(&self) -> Option<&str> {
        self.shared.backup_problem.as_deref()
    }

    /// Writes. Everything written inside `change` is kept if it returns `Ok`, and
    /// nothing if it does not.
    ///
    /// The store is locked meanwhile: do not call it from inside. The
    /// [`Writer`] also reads.
    ///
    /// # Errors
    /// Whatever `change` returns, or an [`Error`] of the database.
    #[track_caller]
    pub fn write<R>(
        &self,
        change: impl FnOnce(&mut Writer<'_>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        may_wait_here();
        let mut database = lock(&self.shared.database);
        // The database keeps milliseconds: what is returned is what is stored.
        let now =
            Timestamp::from_millisecond((self.shared.clock)().as_millisecond()).unwrap_or_default();
        let transaction = database
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let today = now.to_zoned(self.shared.zone.clone()).date();
        let mut writer = Writer::new(&transaction, now, today, &self.shared.ids);
        let result = change(&mut writer);
        let set_aside = writer.take_set_aside();
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                drop(transaction);
                drop(database);
                self.set_aside(set_aside);
                return Err(error);
            }
        };
        let touched = writer.touched().clone();
        let counted = touched
            .iter()
            .map(|area| Ok((*area, change::count(&transaction, *area)?)))
            .collect::<Result<Counters, Error>>()?;
        transaction.commit()?;
        database.counters.extend(counted);
        drop(database);
        self.set_aside(set_aside);
        self.tell(&touched);
        Ok(result)
    }

    /// Carries `attempt` out as [`write`](Self::write) would and leaves no trace of it:
    /// for showing what something would do.
    ///
    /// # Errors
    /// What `attempt` returns.
    #[track_caller]
    pub fn rehearse<R>(
        &self,
        attempt: impl FnOnce(&mut Writer<'_>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        may_wait_here();
        let mut database = lock(&self.shared.database);
        let now =
            Timestamp::from_millisecond((self.shared.clock)().as_millisecond()).unwrap_or_default();
        let transaction = database
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let today = now.to_zoned(self.shared.zone.clone()).date();
        let mut writer = Writer::new(&transaction, now, today, &self.shared.ids);
        let result = attempt(&mut writer);
        let set_aside = writer.take_set_aside();
        // Dropped, not committed.
        drop(transaction);
        drop(database);
        self.set_aside(set_aside);
        result
    }

    /// Has `listener` told of the areas each write changes: after it, on the
    /// thread that wrote, for as long as the store lives. It may use the store.
    pub fn on_change(&self, listener: impl Fn(&BTreeSet<Area>) + Send + Sync + 'static) {
        lock(&self.shared.listeners).push(Arc::new(listener));
    }

    /// Looks for what other processes have written since the last call. Tells the
    /// listeners, and returns it. Costs next to nothing if there is none.
    ///
    /// # Errors
    /// [`Error`].
    #[track_caller]
    pub fn poll(&self) -> Result<BTreeSet<Area>, Error> {
        may_wait_here();
        let mut database = lock(&self.shared.database);
        let data_version = change::data_version(&database.connection)?;
        if data_version == database.data_version {
            return Ok(BTreeSet::new());
        }
        let counters = Reader::new(&database.connection).counters()?;
        let changed: BTreeSet<Area> = counters
            .iter()
            .filter(|(area, count)| database.counters.get(area) != Some(count))
            .map(|(area, _)| *area)
            .collect();
        database.data_version = data_version;
        database.counters = counters;
        drop(database);
        self.tell(&changed);
        Ok(changed)
    }

    fn tell(&self, areas: &BTreeSet<Area>) {
        if areas.is_empty() {
            return;
        }
        // Not called under the lock: a listener may add another.
        let listeners = lock(&self.shared.listeners).clone();
        for listener in listeners {
            listener(areas);
        }
    }
}

/// Switches to write-ahead logging, which lets others read while one writes. The
/// switch does not wait for others by itself, and two processes may start at
/// once.
fn use_wal(connection: &Connection) -> Result<(), Error> {
    const PAUSE: Duration = Duration::from_millis(20);
    let mut waited = Duration::ZERO;
    loop {
        match connection.pragma_update(None, "journal_mode", "WAL") {
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == ErrorCode::DatabaseBusy && waited < PATIENCE =>
            {
                std::thread::sleep(PAUSE);
                waited += PAUSE;
            }
            result => return Ok(result?),
        }
    }
}
