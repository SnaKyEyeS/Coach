//! What the coach's side of the app needs beyond the screens: the rider on any
//! day, the record of what the coach called, and the conversations.
//!
//! The record of calls is a file of its own beside the database, one JSON object
//! a line, so that it can be cut to its latest [`CALLS_KEPT`] without touching
//! the rider's data.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

use coach_core::model::{Conversation, Id, Message, Proposal, Source, Speaker};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::error::{AppError, Result};
use crate::reply::Reply;
use crate::rider::{self, RiderState};

/// How many calls of the coach are remembered.
pub const CALLS_KEPT: usize = 500;
/// The file of the record, in the data directory.
const CALLS_FILE: &str = "coach-calls.jsonl";

/// One call of a tool by the coach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachCall {
    /// When.
    pub at_unix_ms: i64,
    /// Which tool.
    pub tool: String,
    /// What it was given, cut short.
    pub arguments: String,
    /// What came of it: "ok", "accepted", "declined", "pending", or what went
    /// wrong.
    pub outcome: String,
}

/// A conversation in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationLine {
    /// Which.
    pub id: Id<Conversation>,
    /// What it is about.
    pub title: String,
    /// When it was begun.
    pub started_at_unix_ms: i64,
    /// What the chat backend needs to take it up again.
    pub backend_session: Option<String>,
}

/// A message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageLine {
    /// Which.
    pub id: Id<Message>,
    /// Who says it.
    pub speaker: Speaker,
    /// What is said.
    pub text: String,
    /// The proposals made with it.
    pub proposals: Vec<Id<Proposal>>,
    /// When.
    pub at_unix_ms: i64,
}

fn failed(source: io::Error) -> AppError {
    AppError::Io {
        name: "the record of the coach's calls".to_owned(),
        source,
    }
}

/// The calls on disk, oldest first. A line cut off by a crash is passed over.
fn read_calls(path: &Path) -> Result<Vec<CoachCall>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(failed(error)),
    }
}

fn append_call(path: &Path, call: &CoachCall) -> Result<()> {
    let mut line = serde_json::to_string(call).unwrap_or_default();
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(failed)?;
    file.write_all(line.as_bytes()).map_err(failed)?;
    // Cut back now and then, not at every call. A call is some hundred bytes.
    if file.metadata().map_err(failed)?.len() > (CALLS_KEPT * 2 * 200) as u64 {
        let calls = read_calls(path)?;
        let kept = &calls[calls.len().saturating_sub(CALLS_KEPT)..];
        let text: String = kept
            .iter()
            .map(|call| serde_json::to_string(call).unwrap_or_default() + "\n")
            .collect();
        let next = path.with_extension("new");
        fs::write(&next, text).map_err(failed)?;
        fs::rename(&next, path).map_err(failed)?;
    }
    Ok(())
}

impl App {
    /// The rider as of a day: his figures with the day each was set, his zones
    /// and his bicycle.
    pub fn rider_on(&self, date: Date) -> Reply<RiderState> {
        self.submit(move |core| {
            core.store
                .read(|reader| Ok(rider::as_of(core, reader, date)))?
        })
    }

    /// Notes a call of the coach, at the time of now.
    pub fn record_coach_call(
        &self,
        tool: impl Into<String>,
        arguments: impl Into<String>,
        outcome: impl Into<String>,
    ) -> Reply<()> {
        let (tool, arguments, outcome) = (tool.into(), arguments.into(), outcome.into());
        self.submit(move |core| {
            let call = CoachCall {
                at_unix_ms: core.now().timestamp().as_millisecond(),
                tool,
                arguments,
                outcome,
            };
            append_call(&core.store.data_dir().root().join(CALLS_FILE), &call)
        })
    }

    /// The latest calls of the coach, the latest first.
    pub fn coach_calls(&self, limit: usize) -> Reply<Vec<CoachCall>> {
        self.submit(move |core| {
            let calls = read_calls(&core.store.data_dir().root().join(CALLS_FILE))?;
            let limit = limit.min(CALLS_KEPT);
            Ok(calls.into_iter().rev().take(limit).collect())
        })
    }

    /// Begins a conversation.
    pub fn start_conversation(&self, title: impl Into<String>) -> Reply<Id<Conversation>> {
        let title = title.into();
        self.submit(move |core| {
            let conversation = Conversation {
                title,
                backend_session: None,
            };
            let record = core
                .store
                .write(|writer| writer.insert(Source::User, conversation))?;
            Ok(record.id)
        })
    }

    /// Notes what the chat backend needs to take a conversation up again.
    pub fn set_backend_session(&self, id: Id<Conversation>, session: Option<String>) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| {
                writer.edit(id, |conversation| conversation.backend_session = session)
            })?;
            Ok(())
        })
    }

    /// Adds a message to its conversation.
    pub fn add_message(&self, message: Message) -> Reply<MessageLine> {
        self.submit(move |core| {
            let source = match message.speaker {
                Speaker::Rider => Source::User,
                Speaker::Coach => Source::Coach,
                Speaker::App => Source::App,
            };
            let record = core.store.write(|writer| writer.insert(source, message))?;
            Ok(message_line(record))
        })
    }

    /// Every conversation, the latest first.
    pub fn conversations(&self) -> Reply<Vec<ConversationLine>> {
        self.submit(|core| {
            let mut all = core.store.read(|reader| reader.all::<Conversation>())?;
            all.reverse();
            Ok(all
                .into_iter()
                .map(|record| ConversationLine {
                    id: record.id,
                    title: record.data.title,
                    started_at_unix_ms: record.created_at.as_millisecond(),
                    backend_session: record.data.backend_session,
                })
                .collect())
        })
    }

    /// The messages of a conversation, in order.
    pub fn conversation_messages(&self, id: Id<Conversation>) -> Reply<Vec<MessageLine>> {
        self.submit(move |core| {
            let messages = core.store.read(|reader| {
                // Fails if there is no such conversation.
                reader.get(id)?;
                reader.messages(id)
            })?;
            Ok(messages.into_iter().map(message_line).collect())
        })
    }

    /// Deletes a conversation with its messages.
    pub fn delete_conversation(&self, id: Id<Conversation>) -> Reply<()> {
        self.submit(move |core| Ok(core.store.write(|writer| writer.delete(id))?))
    }
}

fn message_line(record: coach_core::model::Record<Message>) -> MessageLine {
    MessageLine {
        id: record.id,
        speaker: record.data.speaker,
        text: record.data.text,
        proposals: record.data.proposals,
        at_unix_ms: record.created_at.as_millisecond(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_is_cut_back_and_survives_a_torn_line() -> Result<()> {
        let dir = tempfile::tempdir().map_err(failed)?;
        let path = dir.path().join(CALLS_FILE);
        assert_eq!(read_calls(&path)?, Vec::new());
        let call = |at| CoachCall {
            at_unix_ms: at,
            tool: "get_rider".to_owned(),
            arguments: "x".repeat(100),
            outcome: "ok".to_owned(),
        };
        for at in 0..1500 {
            append_call(&path, &call(at))?;
        }
        let calls = read_calls(&path)?;
        assert!(
            calls.len() < 1500 && calls.len() >= CALLS_KEPT,
            "{}",
            calls.len()
        );
        assert_eq!(calls.last(), Some(&call(1499)));
        fs::write(&path, "{\"at_unix_ms\": 1, \"to").map_err(failed)?;
        assert_eq!(read_calls(&path)?, Vec::new());
        Ok(())
    }
}
