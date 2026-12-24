//! The database's schema and how an older one is brought up to date.
//!
//! Migrations only go forward. Each is applied once, in order, and noted in the
//! table `migration`; one that has been released is never edited again. A
//! database made by a newer app is refused rather than guessed at.
//!
//! The content of an entity is JSON read by the types of `coach_core::model`, so
//! a new *optional* field there needs no migration. A field that is renamed,
//! removed or made mandatory does: rewrite `data` in SQL.

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension as _, TransactionBehavior};

use crate::Error;

/// One step from a version of the schema to the next.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Migration {
    name: &'static str,
    sql: &'static str,
}

/// Every migration. The version of a database is how many it has had.
pub(crate) const MIGRATIONS: &[Migration] = &[Migration {
    name: "initial",
    sql: include_str!("schema/0001_initial.sql"),
}];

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
    now: Timestamp,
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
        transaction.execute(
            "INSERT INTO migration (version, name, applied_ms) VALUES (?1, ?2, ?3)",
            (version, migration.name, now.as_millisecond()),
        )?;
    }
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Migration = Migration {
        name: "second",
        sql: "ALTER TABLE plan ADD COLUMN extra TEXT; UPDATE plan SET extra = 'x';",
    };
    const BROKEN: Migration = Migration {
        name: "broken",
        sql: "CREATE TABLE half (a TEXT) STRICT; CREATE NONSENSE;",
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
            migrate(&mut connection, MIGRATIONS, Timestamp::UNIX_EPOCH)?;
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
        migrate(&mut connection, &MIGRATIONS[..1], Timestamp::UNIX_EPOCH)?;
        connection.execute(
            "INSERT INTO plan (id, source, revision, created_ms, updated_ms, data)
             VALUES ('a', 'user', 1, 0, 0, '{}')",
            [],
        )?;
        let two = [MIGRATIONS[0], SECOND];
        migrate(&mut connection, &two, Timestamp::UNIX_EPOCH)?;
        assert_eq!(version(&connection)?, 2);
        let extra: String = connection.query_row("SELECT extra FROM plan", [], |r| r.get(0))?;
        assert_eq!(extra, "x");

        // The app that knows one migration leaves it alone.
        assert!(matches!(
            migrate(&mut connection, &two[..1], Timestamp::UNIX_EPOCH),
            Err(Error::NewerDatabase { found: 2, known: 1 })
        ));
        Ok(())
    }

    #[test]
    fn a_migration_that_fails_leaves_no_trace() -> Result<(), Error> {
        let mut connection = Connection::open_in_memory()?;
        let result = migrate(
            &mut connection,
            &[MIGRATIONS[0], BROKEN],
            Timestamp::UNIX_EPOCH,
        );
        assert!(matches!(result, Err(Error::Database(_))));
        assert_eq!(version(&connection)?, 0);
        assert!(!table_exists(&connection, "plan")? && !table_exists(&connection, "half")?);
        Ok(())
    }
}
