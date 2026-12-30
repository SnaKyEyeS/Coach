//! Telling on which side a planned session has changed.
//!
//! When both sides agree, a hash of our content and hashes of theirs are kept
//! ([`SyncState::content_hash`](coach_core::model::SyncState)). Later each side is
//! compared with its own: the two cannot be compared with each other, because a
//! platform writes things in its own way. Theirs is two, one for day and name and one
//! for the text, to tell what can be taken over from what cannot.
//!
//! What is being sent to a known entry is kept beside that until the platform has
//! answered: if only the answer is lost, what is there is ours and no change of the
//! rider's.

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
    /// The rider has left the text there as it is, which is not ours: it is not replaced
    /// by the next change here without asking him again.
    is_text_theirs: bool,
    /// What may have got there since without an answer, the latest last.
    sent: Vec<Sent>,
}

/// What both sides have if a sending has arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sent {
    ours: String,
    head: String,
    text: String,
}

/// So many of them are kept: a state has room for one line.
const MOST_SENT: usize = 2;

/// Marks a text that is theirs, in what is stored.
const THEIRS: &str = "~";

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
            text: short(theirs.description.trim().as_bytes()),
            is_text_theirs: false,
            sent: Vec::new(),
        }
    }

    /// What there will be once ours is sent, with this text.
    pub(super) fn to_be_sent(ours: &PlannedSession, text: &str) -> Self {
        let head = json!([ours.date, ours.title]);
        Self {
            ours: hash_of(ours),
            head: short(head.to_string().as_bytes()),
            text: short(text.trim().as_bytes()),
            is_text_theirs: false,
            sent: Vec::new(),
        }
    }

    /// The same while ours is under way with this text.
    pub(super) fn sending(mut self, ours: &PlannedSession, text: &str) -> Self {
        let Self {
            ours, head, text, ..
        } = Self::to_be_sent(ours, text);
        let sent = Sent { ours, head, text };
        self.sent.retain(|earlier| *earlier != sent);
        self.sent.push(sent);
        let over = self.sent.len().saturating_sub(MOST_SENT);
        self.sent.drain(..over);
        self
    }

    /// What both sides had, seeing what is there now: if that is what was sent without an
    /// answer, it has arrived.
    pub(super) fn seeing(&self, now: &Self) -> Self {
        let is_there = |head: &str, text: &str| head == now.head && text == now.text;
        let arrived = self.sent.iter().rev();
        let arrived = arrived
            .filter(|_| !is_there(&self.head, &self.text))
            .find(|sent| is_there(&sent.head, &sent.text));
        match arrived {
            Some(sent) => Self {
                ours: sent.ours.clone(),
                head: sent.head.clone(),
                text: sent.text.clone(),
                is_text_theirs: false,
                sent: Vec::new(),
            },
            None => self.clone(),
        }
    }

    /// Whether there is nothing to send of ours with this hash.
    pub(super) fn is_current(&self, ours: &str) -> bool {
        self.ours == ours && self.sent.iter().all(|sent| sent.ours == ours)
    }

    /// The same with the day and the name of theirs, whose text is not agreed on.
    pub(super) fn with_head_of(self, theirs: &RemoteSession) -> Self {
        let Self { head, .. } = Self::of_theirs(theirs);
        Self {
            head,
            sent: Vec::new(),
            ..self
        }
    }

    /// The same, with the text there left to the rider.
    pub(super) fn with_text_theirs(self) -> Self {
        Self {
            is_text_theirs: true,
            ..self
        }
    }

    /// The same with this hash of ours.
    pub(super) fn with_ours(self, ours: String) -> Self {
        Self {
            ours,
            sent: Vec::new(),
            ..self
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(str::to_owned);
        let (ours, head, text) = (parts.next()?, parts.next()?, parts.next()?);
        let hash = text.strip_prefix(THEIRS);
        let mut agreed = Self {
            ours,
            head,
            is_text_theirs: hash.is_some(),
            text: hash.map_or_else(|| text.clone(), str::to_owned),
            sent: Vec::new(),
        };
        while let Some(ours) = parts.next() {
            let (head, text) = (parts.next()?, parts.next()?);
            agreed.sent.push(Sent { ours, head, text });
        }
        Some(agreed)
    }

    /// Whether theirs is no longer what it was.
    pub(super) fn is_changed_there(&self, now: &Self) -> bool {
        self.is_head_changed(now) || self.is_text_changed(now)
    }

    /// Whether it has another day or name there.
    pub(super) fn is_head_changed(&self, now: &Self) -> bool {
        self.head != now.head
    }

    pub(super) fn is_text_changed(&self, now: &Self) -> bool {
        self.text != now.text
    }

    /// Whether the rider has left the text there as it is.
    pub(super) fn is_text_theirs(&self) -> bool {
        self.is_text_theirs
    }
}

impl std::fmt::Display for Agreed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mark = if self.is_text_theirs { THEIRS } else { "" };
        write!(f, "{}.{}.{mark}{}", self.ours, self.head, self.text)?;
        for sent in &self.sent {
            write!(f, ".{}.{}.{}", sent.ours, sent.head, sent.text)?;
        }
        Ok(())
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
