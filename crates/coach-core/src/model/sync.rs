//! Where a stored thing stands on a platform it is synchronised with.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{EntityLink, LINE, NOTE};
use crate::problem::{Report, Validate};

/// What remains to be done on the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncOperation {
    /// Create it there, or bring it up to date.
    Push,
    /// Delete it there.
    Remove,
    /// Of a ride that is there: say what the rider says of it
    /// ([`RideAnnotations`](super::RideAnnotations)). Never the ride itself.
    Annotate,
}

/// An operation waiting to be carried out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingOperation {
    /// Which.
    pub operation: SyncOperation,
    /// Since when it waits.
    pub since: Timestamp,
    /// How often it was tried.
    #[serde(default)]
    pub attempts: u32,
    /// When to try again, if it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_before: Option<Timestamp>,
}

/// What an attempt at a platform met.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    /// There is no connection.
    Offline,
    /// It was sent and no answer came.
    NoAnswer,
    /// The key or token is not accepted.
    Unauthorised,
    /// Too much was asked.
    RateLimited,
    /// It has no such thing.
    NotFound,
    /// It does not want it; why, in [`SyncProblem::said`].
    Refused,
    /// The app has nothing it could hand over, so the platform was not asked; why, in
    /// [`SyncProblem::said`].
    Unsendable,
    /// It takes nothing from the account for now.
    Suspended,
    /// It has a fault of its own.
    ServerFault,
    /// It answered something the app does not understand.
    NotUnderstood,
    /// It cannot do it; what, in [`SyncProblem::said`].
    NotSupported,
    /// The workout of a session cannot be written for the platform.
    UnwritableWorkout,
    /// The platform was handed a file and has not finished it.
    Unfinished,
    /// This computer's own data could not be read or written.
    Local,
    /// The thing itself cannot be read on this computer.
    Unreadable,
    /// The sessions here could not be read, so nothing was compared.
    SessionsUnread,
    /// Noted before the kind was kept.
    Earlier,
}

/// Why something has not been done on a platform: the kind of failure, which the app words
/// for the rider, and beside it what was said of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncProblem {
    /// Which.
    pub kind: ProblemKind,
    /// The service's own words, or for a developer what lies under the kind.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// It was given up after this many attempts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
}

impl SyncProblem {
    /// One of this kind, with nothing more said.
    #[must_use]
    pub fn of(kind: ProblemKind) -> Self {
        Self::saying(kind, "")
    }

    /// One of this kind, with what was said.
    #[must_use]
    pub fn saying(kind: ProblemKind, said: impl Into<String>) -> Self {
        Self {
            kind,
            said: said.into(),
            attempts: None,
        }
    }
}

/// What became of one of the things the rider says of a ride, on a platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told<T> {
    /// What the app last set there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<T>,
    /// What it is setting, noted before it is sent: if the answer is lost, this tells
    /// that what is there is from the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sending: Option<T>,
    /// What the rider had said when it was last settled with what is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled: Option<T>,
    /// What is there instead of that, and stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theirs: Option<T>,
}

impl<T> Default for Told<T> {
    fn default() -> Self {
        Self {
            sent: None,
            sending: None,
            settled: None,
            theirs: None,
        }
    }
}

impl<T: PartialEq> Told<T> {
    /// Whether nothing is known of it.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn values(&self) -> impl Iterator<Item = &T> {
        [&self.sent, &self.sending, &self.settled]
            .into_iter()
            .flatten()
    }
}

/// What a platform was told of a ride that is there, and what it has instead.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToldAnnotations {
    /// How it felt ([`RideAnnotations::feel`](super::RideAnnotations)).
    #[serde(default, skip_serializing_if = "Told::is_empty")]
    pub feel: Told<u8>,
    /// The perceived exertion.
    #[serde(default, skip_serializing_if = "Told::is_empty")]
    pub exertion: Told<u8>,
    /// The note, as the whole text that goes there.
    #[serde(default, skip_serializing_if = "Told::is_empty")]
    pub note: Told<String>,
    /// Why saying it was given up; none while it waits or once it is said again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<SyncProblem>,
}

impl Validate for ToldAnnotations {
    fn check(&self, report: &mut Report) {
        // What is there instead may be off our scale.
        for (name, told, most) in [("feel", &self.feel, 5_u8), ("exertion", &self.exertion, 10)] {
            for value in told.values() {
                report.within(name, (*value).into(), 1.0, most.into());
            }
        }
        let theirs = self.note.theirs.iter();
        for text in self.note.values().chain(theirs) {
            report.text("note", text, NOTE);
        }
    }
}

/// One stored thing on one platform. There is at most one of these for each such
/// pair. It outlives the thing itself until the platform has let go of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncState {
    /// The platform's name, such as "intervals.icu".
    pub target: String,
    /// The stored thing.
    pub entity: EntityLink,
    /// What the platform calls it, once it is there. A ride with a name and no `last_sync`
    /// was found there: the app has not sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// A hash of the content last agreed on, to see on which side it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    /// When both sides last agreed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync: Option<Timestamp>,
    /// Of a ride that is there: what the platform was told of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<ToldAnnotations>,
    /// What waits to be done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingOperation>,
    /// Of a ride that was handed over and that the platform is still working on: what the
    /// platform calls that upload. It is asked about, and the file is not sent again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<String>,
    /// Why the last attempt failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<SyncProblem>,
}

impl Validate for SyncState {
    fn check(&self, report: &mut Report) {
        report.title("target", &self.target, LINE);
        for (name, text) in [
            ("remote_id", &self.remote_id),
            ("content_hash", &self.content_hash),
            ("upload", &self.upload),
        ] {
            if let Some(text) = text {
                report.title(name, text, LINE);
            }
        }
        if let Some(told) = &self.told {
            report.field("told", |report| told.check(report));
        }
    }
}
