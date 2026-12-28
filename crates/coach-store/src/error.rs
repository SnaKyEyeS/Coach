//! What can go wrong.

use std::io;
use std::path::PathBuf;

use coach_core::model::ProposalStatus;
use coach_core::model::settings::SettingError;
use coach_core::problem::Problems;
use jiff::civil::Date;

/// Why a session of a plan that was ridden stays as it is.
pub const RIDDEN: &str = "It has been ridden: it stays where it is.";

/// Why the store did not do as asked. Nothing was changed then.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The value is not one that can be kept.
    #[error("{what} is not valid: {problems}")]
    Invalid {
        /// What kind of thing it is.
        what: &'static str,
        /// Everything that is wrong with it.
        problems: Problems,
    },
    /// There is no such thing, or not any more.
    #[error("there is no {what} {id}")]
    NotFound {
        /// What kind of thing.
        what: &'static str,
        /// Its identifier.
        id: String,
    },
    /// Another one already goes by the same code, address, day or the like.
    #[error("there is already a {what} for \"{key}\"")]
    Duplicate {
        /// What kind of thing.
        what: &'static str,
        /// What they share.
        key: String,
    },
    /// A session of a followed plan that was ridden is not moved, changed or taken out.
    #[error("{RIDDEN}")]
    Ridden,
    /// A plan with a goal is followed only from before the goal's day.
    #[error(
        "The goal's day, {}, is not after {}: change the goal first, or begin earlier.",
        goal.strftime("%a %-d %b %Y"),
        starts.strftime("%a %-d %b %Y")
    )]
    GoalNotAfterStart {
        /// The goal's day.
        goal: Date,
        /// The Monday that was to be the start.
        starts: Date,
    },
    /// A calendar entry that is done keeps its day.
    #[error("The session is done: it stays on its day.")]
    DoneStays,
    /// It has changed since it was looked at.
    #[error("{}", stale_text(what, *seen, *current))]
    Stale {
        /// What kind of thing.
        what: &'static str,
        /// The revision the change was meant for.
        seen: u32,
        /// The revision it has.
        current: u32,
    },
    /// The proposal has been decided on, or its time has passed.
    #[error("the proposal is {0:?} already")]
    NotPending(ProposalStatus),
    /// A proposal cannot be taken back. Why, as the rest of a sentence.
    #[error("it cannot be taken back: {0}")]
    CannotUndo(String),
    /// A setting does not exist or does not take the value.
    #[error(transparent)]
    Setting(#[from] SettingError),
    /// What was stored cannot be read. It was valid when it was written, so
    /// either the database is damaged or the app forgot a migration.
    #[error("the stored {what} {id} cannot be read: {reason}")]
    Unreadable {
        /// What kind of thing.
        what: &'static str,
        /// Its identifier.
        id: String,
        /// Why.
        reason: String,
    },
    /// The database was made by a newer version of the app.
    #[error(
        "The data was last used by a newer Coach (version {found} of the data, this one knows \
         {known}). Nothing was changed: start the newer one."
    )]
    NewerDatabase {
        /// The version found.
        found: u32,
        /// The newest version known.
        known: u32,
    },
    /// A ride's journal cannot be read.
    #[error("the ride in {directory} cannot be read: {reason}")]
    Ride {
        /// Its directory.
        directory: String,
        /// Why.
        reason: String,
    },
    /// A plan or workout file is not one.
    #[error("{}: {problems}", path.display())]
    Document {
        /// The file.
        path: PathBuf,
        /// Everything that is wrong with it.
        problems: Problems,
    },
    /// A file or directory cannot be read or written.
    #[error("{}: {source}", path.display())]
    Io {
        /// Which.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The database, or a copy of it, is damaged.
    #[error("the database is damaged: {0}")]
    Damaged(String),
    /// The database failed.
    #[error("the database failed: {0}")]
    Database(#[from] rusqlite::Error),
}

impl Error {
    /// Makes an I/O error about `path`.
    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }
}

/// What a proposal that takes a plan's sessions was made for: the plan with all it holds.
pub(crate) const WHOLE_PLAN: &str = "plan with its sessions and calendar";

fn stale_text(what: &str, seen: u32, current: u32) -> String {
    if what == WHOLE_PLAN {
        // Its numbers stand for a state and mean nothing to read.
        return "the plan or its calendar has changed since this was proposed: it has to be \
                proposed anew"
            .to_owned();
    }
    format!("the {what} has changed: revision {seen} was seen, it is at {current} now")
}
