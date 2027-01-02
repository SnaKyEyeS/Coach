//! What the rider and the coach say to each other, and what is written down.

use crate::model::settings::CLAUDE_COACH;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{EntityLink, Id, LINE, NOTE, Proposal, Ride};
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

impl LogEntry {
    /// What the note says first: its first paragraph, in one line. As with a commit
    /// message, that is for whoever does not read on. Of the coach's latest note it is
    /// what the rider reads on the home screen.
    #[must_use]
    pub fn headline(&self) -> String {
        let lines = self.text.trim().lines().map(str::trim);
        let first: Vec<&str> = lines.take_while(|line| !line.is_empty()).collect();
        first.join(" ")
    }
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
    /// The coach whose `backend_session` is, by the app's name for it; none in one from
    /// before the app said, which was Claude's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend_provider: Option<String>,
    /// The ride it was begun for, by the app: the coach's look at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ride: Option<Id<Ride>>,
    /// The account of the rider that the coach was last given in it, so that it is given
    /// again only when it says something else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<String>,
    /// Of one the app began for a look: the rider has written in it, or opened it to ask
    /// about the ride. It is his from then on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub taken_up: bool,
}

impl Conversation {
    /// Whose the session is, and it; none if there is none.
    #[must_use]
    pub fn session(&self) -> Option<(&str, &str)> {
        let owner = self.backend_provider.as_deref().unwrap_or(CLAUDE_COACH);
        self.backend_session
            .as_deref()
            .map(|session| (owner, session))
    }
}

impl Validate for Conversation {
    fn check(&self, report: &mut Report) {
        report.title("title", &self.title, LINE);
        if let Some(session) = &self.backend_session {
            report.title("backend_session", session, LINE);
        }
        if let Some(coach) = &self.backend_provider {
            report.title("backend_provider", coach, LINE);
        }
        if let Some(told) = &self.told {
            report.text("told", told, NOTE);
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
    /// Of an answer of the coach: what he looked at for it, in one short sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looked: Option<String>,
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
        if let Some(looked) = &self.looked {
            report.title("looked", looked, LINE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_headline_is_the_first_paragraph() {
        let of = |text: &str| {
            let entry = LogEntry {
                date: jiff::civil::date(2026, 12, 24),
                text: text.to_owned(),
                links: Vec::new(),
            };
            entry.headline()
        };
        assert_eq!(
            of("\n Friday goes\n  to 3 × 12. \n\nWhy: ..."),
            "Friday goes to 3 × 12."
        );
        assert_eq!(of("One line."), "One line.");
    }
}
