//! Which parts of the data have changed.
//!
//! The data is divided into [`Area`]s, about one per part of the screen. The
//! database counts the changes of each. A write raises the counters of the areas
//! it touched in the same transaction, so whoever sees the counter sees the
//! change.
//!
//! - Within the app, [`Store::on_change`](crate::Store::on_change) is told right
//!   after each write.
//! - What another process has written is found by
//!   [`Store::poll`](crate::Store::poll), to be called now and then. SQLite says
//!   in microseconds whether anybody else has written at all; only then are the
//!   counters read.

use core::fmt;
use std::collections::BTreeMap;

use rusqlite::Connection;

use crate::Error;

macro_rules! areas {
    ($($(#[$doc:meta])* $variant:ident = $name:literal),+ $(,)?) => {
        /// A part of the data.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Area {
            $($(#[$doc])* $variant,)+
        }

        impl Area {
            /// Every area.
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            /// Its name.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }
    };
}

areas! {
    /// The rider's figures.
    Profile = "profile",
    /// Bikes.
    Bikes = "bikes",
    /// Known devices and their roles.
    Devices = "devices",
    /// The workouts of the library.
    Library = "library",
    /// Plans and planned sessions.
    Calendar = "calendar",
    /// Rides.
    Rides = "rides",
    /// Courses.
    Courses = "courses",
    /// The last race.
    Races = "races",
    /// Settings.
    Settings = "settings",
    /// Proposals.
    Proposals = "proposals",
    /// The coaching log.
    CoachingLog = "coaching_log",
    /// Conversations with the coach.
    Chat = "chat",
    /// What is synchronised and what waits.
    Sync = "sync",
}

impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The counters as last seen. An area that never changed is not in it.
pub(crate) type Counters = BTreeMap<Area, i64>;

pub(crate) fn counters(connection: &Connection) -> Result<Counters, Error> {
    let mut statement = connection.prepare_cached("SELECT name, version FROM area")?;
    let mut rows = statement.query([])?;
    let mut counters = Counters::new();
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        if let Some(area) = Area::ALL.iter().find(|area| area.name() == name) {
            counters.insert(*area, row.get(1)?);
        }
    }
    Ok(counters)
}

/// Counts a change and returns the new count.
pub(crate) fn count(connection: &Connection, area: Area) -> Result<i64, Error> {
    Ok(connection
        .prepare_cached(
            "INSERT INTO area (name, version) VALUES (?1, 1)
             ON CONFLICT (name) DO UPDATE SET version = version + 1
             RETURNING version",
        )?
        .query_row([area.name()], |row| row.get(0))?)
}

/// A number that differs from the last one if another connection has written in
/// between.
pub(crate) fn data_version(connection: &Connection) -> Result<i64, Error> {
    Ok(connection.query_row("PRAGMA data_version", [], |row| row.get(0))?)
}
