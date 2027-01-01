//! The database's schema and how an older one is brought up to date.
//!
//! Migrations only go forward. Each is applied once, in order, and noted in the
//! table `migration`. The database is copied before (see `backup.rs`). A database
//! made by a newer app is refused rather than guessed at, and left as it is. A migration
//! is SQL, and where SQL cannot say it, a step in Rust after it, in the same transaction.
//!
//! # Released
//!
//! A migration that has been released is never edited again. Released is every commit
//! on `develop`, and whatever the owner has run on his own data: since 2026-12-24, version
//! 1 as of commit `4816aee`. Until then a migration on a branch may still change, with
//! its fixture.
//!
//! # Changing what is stored
//!
//! The content of an entity is JSON, written by the types of `coach_core::model` and
//! read as `stored.rs` says. The version of the database is the version of every row in
//! it. So **every change of what a stored type writes is a migration**, also a new
//! optional field: an app that does not know the field would lose it in the next row it
//! writes, and only the version keeps it away. A test compares what is written now with
//! `fixtures/v<N>.db`, a database as version N writes it, and fails if they differ.
//!
//! 1. Change the type, and give the field a value in `stored/samples.rs`.
//! 2. Add a migration. For a new optional field, or one that is gone, it is empty: a
//!    comment that says what is new. For a field that is renamed or mandatory it rewrites
//!    `data`, also where proposals keep other entities: `$.draft.changes`, `$.fallen` and
//!    `$.decision.reversal[*].thing.before.data`.
//! 3. `COACH_WRITE_FIXTURE=1 cargo test -p coach-store --lib stored` writes the fixture
//!    of the new version. Those of the versions before stay for ever: a test opens each
//!    and reads all of it.
//!
//! A new setting needs none of this. One that is renamed or takes other values does:
//! rewrite the table `setting`.
//!
//! That table also keeps the one mark of the app's own, which is no setting and on no
//! screen: that the library has had its turn for the starter workouts
//! ([`STARTERS_MARK`](crate::reader::STARTERS_MARK)). A rewrite of the table keeps it.

use jiff::Zoned;
use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension as _, TransactionBehavior};

use crate::Error;

mod plans_in_weeks;

/// What SQL cannot say of a migration. It is given the day where the rider is and the
/// time in milliseconds.
pub(crate) type Step = fn(&Connection, Date, i64) -> Result<(), Error>;

/// One step from a version of the schema to the next.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Migration {
    pub(crate) name: &'static str,
    pub(crate) sql: &'static str,
    /// Run after the SQL.
    pub(crate) step: Option<Step>,
}

/// Every migration. The version of a database is how many it has had.
pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration {
        name: "initial",
        sql: include_str!("schema/0001_initial.sql"),
        step: None,
    },
    Migration {
        name: "test sessions",
        sql: include_str!("schema/0002_test_sessions.sql"),
        step: None,
    },
    Migration {
        name: "proposals give way in part",
        sql: include_str!("schema/0003_fallen_changes.sql"),
        step: None,
    },
    Migration {
        name: "the last race",
        sql: include_str!("schema/0004_last_race.sql"),
        step: None,
    },
    Migration {
        name: "rides that were races",
        sql: include_str!("schema/0005_races.sql"),
        step: None,
    },
    Migration {
        name: "what a platform was told of a ride",
        sql: include_str!("schema/0006_feedback.sql"),
        step: None,
    },
    Migration {
        name: "the gear on the trainer",
        sql: include_str!("schema/0007_trainer_gear.sql"),
        step: None,
    },
    Migration {
        name: "no stated gear",
        sql: include_str!("schema/0008_no_stated_gear.sql"),
        step: None,
    },
    Migration {
        name: "the neutral roll-out of the last race",
        sql: include_str!("schema/0009_roll_out.sql"),
        step: None,
    },
    Migration {
        name: "plans in weeks",
        sql: include_str!("schema/0010_plans_in_weeks.sql"),
        step: Some(plans_in_weeks::run),
    },
    Migration {
        name: "what the coach looked at",
        sql: include_str!("schema/0011_looks.sql"),
        step: None,
    },
    Migration {
        name: "rides sent to Strava",
        sql: include_str!("schema/0012_strava_uploads.sql"),
        step: None,
    },
    Migration {
        name: "what the rider left as it is",
        sql: include_str!("schema/0013_left_alone.sql"),
        step: None,
    },
    Migration {
        name: "rides that were planned sessions, or were not",
        sql: include_str!("schema/0014_rides_and_sessions.sql"),
        step: None,
    },
    Migration {
        name: "why a platform was not reached, by its kind",
        sql: include_str!("schema/0015_sync_problems.sql"),
        step: None,
    },
];

/// How many migrations the database has had.
pub(crate) fn version(connection: &Connection) -> Result<u32, Error> {
    let exists = connection
        .query_row(
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'migration'",
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if !exists {
        return Ok(0);
    }
    Ok(connection.query_row(
        "SELECT coalesce(max(version), 0) FROM migration",
        [],
        |row| row.get(0),
    )?)
}

/// Applies the migrations a database has not had. All or none.
pub(crate) fn migrate(
    connection: &mut Connection,
    migrations: &[Migration],
    now: &Zoned,
) -> Result<(), Error> {
    let known = migrations.len() as u32;
    if version(connection)? == known {
        return Ok(());
    }
    // Another process may be at it: look again once nobody else can write.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found = version(&transaction)?;
    if found > known {
        return Err(Error::NewerDatabase { found, known });
    }
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS migration (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_ms INTEGER NOT NULL
        ) STRICT",
    )?;
    for (version, migration) in (1_u32..).zip(migrations).skip(found as usize) {
        transaction.execute_batch(migration.sql)?;
        if let Some(step) = migration.step {
            step(&transaction, now.date(), now.timestamp().as_millisecond())?;
        }
        transaction.execute(
            "INSERT INTO migration (version, name, applied_ms) VALUES (?1, ?2, ?3)",
            (version, migration.name, now.timestamp().as_millisecond()),
        )?;
    }
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;

    use super::*;

    fn epoch() -> Zoned {
        jiff::Timestamp::UNIX_EPOCH.to_zoned(TimeZone::UTC)
    }

    const SECOND: Migration = Migration {
        name: "second",
        sql: "ALTER TABLE plan ADD COLUMN extra TEXT; UPDATE plan SET extra = 'x';",
        step: None,
    };
    const BROKEN: Migration = Migration {
        name: "broken",
        sql: "CREATE TABLE half (a TEXT) STRICT; CREATE NONSENSE;",
        step: None,
    };

    fn table_exists(connection: &Connection, name: &str) -> Result<bool, Error> {
        Ok(connection
            .query_row(
                "SELECT 1 FROM sqlite_schema WHERE name = ?1",
                [name],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    #[test]
    fn an_empty_database_gets_everything_once() -> Result<(), Error> {
        let mut connection = Connection::open_in_memory()?;
        assert_eq!(version(&connection)?, 0);
        for _ in 0..2 {
            migrate(&mut connection, MIGRATIONS, &epoch())?;
            assert_eq!(version(&connection)?, MIGRATIONS.len() as u32);
        }
        assert!(table_exists(&connection, "planned_session")?);
        let rows: u32 =
            connection.query_row("SELECT count(*) FROM migration", [], |row| row.get(0))?;
        assert_eq!(rows, MIGRATIONS.len() as u32);
        Ok(())
    }

    #[test]
    fn an_older_database_gets_what_it_lacks_and_keeps_its_rows() -> Result<(), Error> {
        let mut connection = Connection::open_in_memory()?;
        migrate(&mut connection, &MIGRATIONS[..1], &epoch())?;
        connection.execute(
            "INSERT INTO plan (id, source, revision, created_ms, updated_ms, data)
             VALUES ('a', 'user', 1, 0, 0, '{}')",
            [],
        )?;
        let two = [MIGRATIONS[0], SECOND];
        migrate(&mut connection, &two, &epoch())?;
        assert_eq!(version(&connection)?, 2);
        let extra: String = connection.query_row("SELECT extra FROM plan", [], |r| r.get(0))?;
        assert_eq!(extra, "x");

        // The app that knows one migration leaves it alone.
        assert!(matches!(
            migrate(&mut connection, &two[..1], &epoch()),
            Err(Error::NewerDatabase { found: 2, known: 1 })
        ));
        Ok(())
    }

    #[test]
    fn a_migration_that_fails_leaves_no_trace() -> Result<(), Error> {
        let mut connection = Connection::open_in_memory()?;
        let result = migrate(&mut connection, &[MIGRATIONS[0], BROKEN], &epoch());
        assert!(matches!(result, Err(Error::Database(_))));
        assert_eq!(version(&connection)?, 0);
        assert!(!table_exists(&connection, "plan")? && !table_exists(&connection, "half")?);
        Ok(())
    }
}
