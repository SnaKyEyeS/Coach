//! What the rider and the coach say to each other, and what is written down.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{EntityLink, Id, LINE, NOTE, Proposal};
use crate::problem::{Report, Validate};

/// A dated note in the coaching log. Who wrote it is the record's
/// [`Source`](super::Source).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogEntry {
    /// The day it is about.
    pub date: Date,
    /// The note.
    pub text: String,
    /// What it is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<EntityLink>,
}

impl Validate for LogEntry {
    fn check(&self, report: &mut Report) {
        report.title("text", &self.text, NOTE);
    }
}

/// A conversation in the coach panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    /// What it is about.
    pub title: String,
    /// What the chat backend needs to take it up again, if it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend_session: Option<String>,
}

impl Validate for Conversation {
    fn check(&self, report: &mut Report) {
        report.title("title", &self.title, LINE);
        if let Some(session) = &self.backend_session {
            report.title("backend_session", session, LINE);
        }
    }
}

/// Who says a [`Message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    /// The rider.
    Rider,
    /// The coach.
    Coach,
    /// The app, about the conversation: "the coach cannot be reached".
    App,
}

/// One message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// The conversation it belongs to.
    pub conversation: Id<Conversation>,
    /// Who says it.
    pub speaker: Speaker,
    /// What is said.
    pub text: String,
    /// The proposals made with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<Id<Proposal>>,
}

impl Validate for Message {
    fn check(&self, report: &mut Report) {
        /// A coach may answer at length.
        const LONGEST: usize = 200_000;
        report.text("text", &self.text, LONGEST);
        report.ensure(
            !self.text.trim().is_empty() || !self.proposals.is_empty(),
            "text",
            "must not be empty",
        );
    }
}
