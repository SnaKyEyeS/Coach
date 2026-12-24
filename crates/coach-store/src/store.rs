//! Opening the database, transactions, and telling who changed what.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use rusqlite::{Connection, ErrorCode, TransactionBehavior};

use crate::change::{self, Area, Counters};
use crate::schema::{MIGRATIONS, migrate};
use crate::{DataDir, Error, Reader, Writer};

/// How long to wait for another process that is writing.
const PATIENCE: Duration = Duration::from_secs(5);

/// Says what time it is.
pub type Clock = Arc<dyn Fn() -> Timestamp + Send + Sync>;

/// Is told which areas a write has changed.
type Listener = Arc<dyn Fn(&BTreeSet<Area>) + Send + Sync>;

/// The store. Cheap to clone; all clones are the same store. Calls block for as
/// long as the disk takes, usually well below a millisecond.
#[derive(Clone)]
pub struct Store {
    shared: Arc<Shared>,
}

struct Shared {
    dir: DataDir,
    clock: Clock,
    database: Mutex<Database>,
    listeners: Mutex<Vec<Listener>>,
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
        fs::create_dir_all(dir.root()).map_err(Error::io(dir.root()))?;
        let mut connection = Connection::open(dir.database())?;
        connection.busy_timeout(PATIENCE)?;
        use_wal(&connection)?;
        // FULL: a write that was confirmed survives a power cut. There are few.
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut connection, MIGRATIONS, clock())?;
        let database = Database {
            data_version: change::data_version(&connection)?,
            counters: change::counters(&connection)?,
            connection,
        };
        Ok(Self {
            shared: Arc::new(Shared {
                dir,
                clock,
                database: Mutex::new(database),
                listeners: Mutex::default(),
            }),
        })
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
    pub fn read<R>(&self, look: impl FnOnce(&Reader<'_>) -> Result<R, Error>) -> Result<R, Error> {
        let mut database = lock(&self.shared.database);
        let transaction = database.connection.transaction()?;
        look(&Reader::new(&transaction))
    }

    /// Writes. Everything written inside `change` is kept if it returns `Ok`, and
    /// nothing if it does not.
    ///
    /// The store is locked meanwhile: do not call it from inside. The
    /// [`Writer`] also reads.
    ///
    /// # Errors
    /// Whatever `change` returns, or an [`Error`] of the database.
    pub fn write<R>(
        &self,
        change: impl FnOnce(&mut Writer<'_>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let mut database = lock(&self.shared.database);
        // The database keeps milliseconds: what is returned is what is stored.
        let now =
            Timestamp::from_millisecond((self.shared.clock)().as_millisecond()).unwrap_or_default();
        let transaction = database
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut writer = Writer::new(&transaction, now);
        let result = change(&mut writer)?;
        let touched = writer.touched().clone();
        let counted = touched
            .iter()
            .map(|area| Ok((*area, change::count(&transaction, *area)?)))
            .collect::<Result<Counters, Error>>()?;
        transaction.commit()?;
        database.counters.extend(counted);
        drop(database);
        self.tell(&touched);
        Ok(result)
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
    pub fn poll(&self) -> Result<BTreeSet<Area>, Error> {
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
