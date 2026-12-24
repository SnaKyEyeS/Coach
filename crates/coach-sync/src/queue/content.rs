//! Telling on which side a planned session has changed.
//!
//! When both sides agree, a hash of our content and hashes of theirs are kept
//! ([`SyncState::content_hash`](coach_core::model::SyncState)). Later each side is
//! compared with its own: the two cannot be compared with each other, because a
//! platform writes things in its own way. Theirs is two, one for day and name and one
//! for the text, to tell what can be taken over from what cannot.

use coach_core::model::PlannedSession;
use serde_json::json;

use crate::hash::hex_hash;
use crate::platform::RemoteSession;

/// What both sides had when they last agreed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Agreed {
    pub(super) ours: String,
    head: String,
    text: String,
}

impl Agreed {
    pub(super) fn new(ours: &PlannedSession, theirs: &RemoteSession) -> Self {
        Self {
            ours: hash_of(ours),
            ..Self::of_theirs(theirs)
        }
    }

    /// Only theirs is known; ours is still to be sent.
    pub(super) fn of_theirs(theirs: &RemoteSession) -> Self {
        let head = json!([theirs.date, theirs.title]);
        Self {
            ours: "unsent".to_owned(),
            head: short(head.to_string().as_bytes()),
            text: short(theirs.description.as_bytes()),
        }
    }

    /// The same with this hash of ours.
    pub(super) fn with_ours(self, ours: String) -> Self {
        Self { ours, ..self }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(str::to_owned);
        let agreed = Self {
            ours: parts.next()?,
            head: parts.next()?,
            text: parts.next()?,
        };
        parts.next().is_none().then_some(agreed)
    }

    /// Whether theirs is no longer what it was.
    pub(super) fn is_changed_there(&self, now: &Self) -> bool {
        self.head != now.head || self.is_text_changed(now)
    }

    /// Whether ours now has the day and the name that were changed there.
    pub(super) fn is_taken_over(
        &self,
        now: &Self,
        ours: &PlannedSession,
        theirs: &RemoteSession,
    ) -> bool {
        self.head != now.head && theirs.is_named_as(ours)
    }

    pub(super) fn is_text_changed(&self, now: &Self) -> bool {
        self.text != now.text
    }
}

impl std::fmt::Display for Agreed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.ours, self.head, self.text)
    }
}

/// A hash of what a platform is told of a session. What became of it, and which plan
/// it belongs to, is not.
pub(super) fn hash_of(session: &PlannedSession) -> String {
    let content = json!([
        session.date,
        session.title,
        session.notes,
        session.duration_s,
        session.workout.as_ref().map(|planned| &planned.workout),
    ]);
    short(content.to_string().as_bytes())
}

fn short(bytes: &[u8]) -> String {
    let mut hash = hex_hash(bytes);
    hash.truncate(16);
    hash
}
