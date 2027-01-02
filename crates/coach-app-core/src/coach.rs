//! What the coach's side of the app needs beyond the screens: the rider on any
//! day, the coaching log, the record of what the coach called, and the conversations.
//! And what the coach has to say on the home screen. What a proposal would do to the
//! calendar is in [`ProposalPreview`].
//!
//! The record of calls is a file of its own beside the database, one JSON object
//! a line, so that it can be cut to its latest [`CALLS_KEPT`] without touching
//! the rider's data.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;
use std::sync::Arc;

use coach_core::model::{
    Conversation, EntityLink, Id, LogEntry, Message, Proposal, Ride, Source, Speaker,
};
use coach_store::{Reader, Writer};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan as _};
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::look;
use crate::offer::{Action, Offer};
use crate::proposals::{self, ProposalCard};
use crate::reply::{Reply, Watch};
use crate::rider::{self, RiderState};
use crate::view::format::{day, day_of_year};
use crate::wire::Stored;

mod preview;

pub use preview::{
    PlanOutline, PreviewPhase, PreviewSession, PreviewWeek, ProposalPreview, SessionChange,
    WeekLoad,
};

/// How many calls of the coach are remembered.
pub const CALLS_KEPT: usize = 500;
/// The size of the record, in bytes, from which it is cut back to that: about twice as
/// many calls, of some 200 bytes each.
const CALLS_FILE_MOST: u64 = 2 * 200 * CALLS_KEPT as u64;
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

/// What the coach says on the home screen: what he has just changed without asking, or
/// else the first paragraph of his latest note in the coaching log. He writes it there
/// like any note; what the rider need not read goes below an empty line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachLine {
    /// The line, cut short if it is long.
    pub text: String,
    /// When he wrote it.
    pub at_unix_ms: i64,
    /// That day in words: "Thu 24 Dec".
    pub day: String,
    /// The same.
    pub written_text: String,
    /// The change the line announces, if it announces one that was made without
    /// asking: what to give [`App::undo`].
    #[serde(default)]
    pub undo: Option<Id<Proposal>>,
    /// What can be done about it.
    pub offers: Vec<Offer>,
}

// What the rider reads about his coach that more than one part of the app says.

/// How a change the coach made in his freedom is called.
const FREE_CHANGE: &str = "Changed without asking";
/// What the rider can do about such a change.
const CAN_UNDO: &str = "You can undo it.";
/// The coach's program is not on this computer.
pub const NOT_INSTALLED: &str = "The coach is not installed. Install it in Settings > Coach.";
/// It is there, and nobody is signed in.
pub const NOT_SIGNED_IN: &str = "Not signed in to Claude.";

/// What is said where the change itself is shown beside it.
#[must_use]
pub fn free_change_notice() -> String {
    format!("{FREE_CHANGE}, as your settings allow. {CAN_UNDO}")
}

/// How long a change made without asking is said, in preference to a note.
const CHANGE_DAYS: i64 = 2;

/// How old a note may be and still be said.
const LINE_DAYS: i64 = 14;
/// How far from today the day it is about may be.
const ABOUT_DAYS: i64 = 366;
/// The longest line, in characters: four lines of the card.
const LONGEST_LINE: usize = 240;

/// The latest change that was made without asking, if it is recent and was not taken
/// back.
fn latest_change(core: &Core, reader: &Reader<'_>) -> Result<Option<CoachLine>> {
    let now = core.now();
    let since = now.date().saturating_sub(CHANGE_DAYS.days());
    let proposals = proposals::load(core, reader, &proposals::Held::new())?;
    let latest = proposals
        .recent
        .iter()
        .filter(|card| card.applied_without_asking && card.undone_at_unix_ms.is_none())
        .max_by_key(|card| card.made_at_unix_ms);
    let made = |card: &ProposalCard| {
        let at = Timestamp::from_millisecond(card.made_at_unix_ms).ok()?;
        Some(at.to_zoned(now.time_zone().clone()).date())
    };
    let latest = latest.and_then(|card| Some((card, made(card)?)));
    Ok(latest
        .filter(|(_, made)| *made >= since)
        .map(|(card, made)| {
            let first = card.changes.first().map_or("", String::as_str);
            let more = match card.changes.len() {
                0 | 1 => String::new(),
                count => format!(" (and {} more)", count - 1),
            };
            // The end has to be readable, however long the change is.
            let (begin, end) = (format!("{FREE_CHANGE}: "), format!(". {CAN_UNDO}"));
            let room = LONGEST_LINE - begin.len() - end.len() - more.len();
            CoachLine {
                text: format!("{begin}{}{more}{end}", shortened(first, room)),
                at_unix_ms: card.made_at_unix_ms,
                day: day(made),
                written_text: day(made),
                undo: Some(card.id),
                offers: vec![Offer::new(
                    Action::Undo,
                    "Undo",
                    Command::Undo { id: card.id },
                )],
            }
        }))
}

/// What the coach says today: what he has just changed without asking, or else
/// the latest of what he has said: a note of the coaching log, or his look at a ride. A
/// look in whose course he wrote a note is the later of the two, so the same is not said
/// twice.
pub(crate) fn line(core: &Core, reader: &Reader<'_>) -> Result<Option<CoachLine>> {
    if let Some(change) = latest_change(core, reader)? {
        return Ok(Some(change));
    }
    let note = latest_note(core, reader)?;
    let look = look::line(core, reader)?;
    Ok(match (note, look) {
        (Some(note), Some(look)) if look.at_unix_ms < note.at_unix_ms => Some(note),
        (note, look) => look.or(note),
    })
}

/// His latest note, if it is recent.
fn latest_note(core: &Core, reader: &Reader<'_>) -> Result<Option<CoachLine>> {
    let now = core.now();
    let today = now.date();
    let around = ABOUT_DAYS.days();
    let notes = reader.log_between(today.saturating_sub(around), today.saturating_add(around))?;
    let latest = notes
        .into_iter()
        .filter(|note| note.source == Source::Coach)
        .max_by_key(|note| note.created_at);
    Ok(latest.and_then(|note| {
        let written = note.created_at.to_zoned(now.time_zone().clone()).date();
        let is_fresh = written >= today.saturating_sub(LINE_DAYS.days());
        is_fresh.then(|| CoachLine {
            text: shortened(&note.data.headline(), LONGEST_LINE),
            at_unix_ms: note.created_at.as_millisecond(),
            day: day(written),
            written_text: day(written),
            undo: None,
            offers: Vec::new(),
        })
    }))
}

/// At most so many characters: whole sentences if there are any, else whole words.
pub(crate) fn shortened(text: &str, most: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(most) else {
        return text.to_owned();
    };
    let start = &text[..end];
    let sentence = start.rfind(". ").filter(|at| *at > 0);
    match (sentence, start.rfind(' ')) {
        (Some(at), _) => start[..=at].to_owned(),
        (None, Some(at)) => format!("{} …", start[..at].trim_end()),
        (None, None) => format!("{start}…"),
    }
}

/// The coaching log, for the rider to read and to put right: what is in it, the coach
/// reads again in every conversation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoachNotes {
    /// The notes, the latest first.
    pub notes: Arc<[CoachNote]>,
    /// How many older ones there are.
    pub older: u32,
    /// That in words: "12 older notes are not shown". None if there are none.
    pub older_text: Option<String>,
}

/// A note of the coaching log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachNote {
    /// Which.
    pub id: Id<LogEntry>,
    /// The day it is about.
    pub date: Date,
    /// That in words: "Tue 22 Dec 2026".
    pub day: String,
    /// The same.
    pub about_text: String,
    /// That day as a heading in a list: "Tue 22 Dec", with the year if it is not this one.
    pub heading_text: String,
    /// Who wrote it.
    pub source: Source,
    /// That in words: "Your coach".
    pub source_text: String,
    /// When.
    pub at_unix_ms: i64,
    /// That in words: "Tue 22 Dec, 18:41".
    pub written_text: String,
    /// What it says.
    pub text: String,
    /// What it is about besides.
    pub links: Vec<EntityLink>,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// How many notes are shown.
const NOTES: usize = 100;

pub(crate) fn notes(core: &Core, reader: &Reader<'_>) -> Result<CoachNotes> {
    let mut all = reader.all::<LogEntry>()?;
    all.sort_by_key(|note| std::cmp::Reverse((note.data.date, note.created_at)));
    let today = core.today();
    let older = all.len().saturating_sub(NOTES);
    Ok(CoachNotes {
        notes: all
            .into_iter()
            .take(NOTES)
            .map(|note| CoachNote {
                id: note.id,
                date: note.data.date,
                day: day_of_year(note.data.date),
                about_text: day_of_year(note.data.date),
                heading_text: list_day(note.data.date, today),
                written_text: core.moment_text(note.created_at.as_millisecond()),
                offers: vec![
                    Offer::to_ask(Action::Edit, "Edit"),
                    Offer::new(
                        Action::Delete,
                        "Delete",
                        Command::DeleteLogEntry { id: note.id },
                    )
                    .asking("Delete this note? Your coach will forget it."),
                ],
                source: note.source,
                source_text: match note.source {
                    Source::Coach => "Your coach",
                    Source::User => "You",
                    Source::App | Source::Import | Source::Sync => "The app",
                }
                .to_owned(),
                at_unix_ms: note.created_at.as_millisecond(),
                text: note.data.text,
                links: note.data.links,
            })
            .collect(),
        older: u32::try_from(older).unwrap_or(u32::MAX),
        older_text: match older {
            0 => None,
            1 => Some("1 older note is not shown.".to_owned()),
            older => Some(format!("{older} older notes are not shown.")),
        },
    })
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
    /// The same.
    pub started_unix_ms: i64,
    /// That in words: "Tue 22 Dec, 18:41".
    pub started_text: String,
    /// The heading it stands under in a list: "This week" or "Earlier".
    pub group_text: String,
    /// The day it was begun: "Tue 22 Dec", with the year if it is not this one.
    pub day_text: String,
    /// What to ask before it is deleted.
    pub delete_confirm_text: String,
    /// What the chat backend needs to take it up again.
    pub backend_session: Option<String>,
    /// The ride it was begun for, if the app began it: the coach's look at that ride.
    pub ride: Option<Id<Ride>>,
    /// Whether it is the rider's own, on which the drawer may open by itself: not a look's,
    /// or one he has written in or opened to ask about the ride.
    pub riders_own: bool,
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
    /// Of an answer of the coach: what he looked at for it, in one short sentence.
    pub looked_text: Option<String>,
    /// When.
    pub at_unix_ms: i64,
    /// That in words: "Tue 22 Dec, 18:41".
    pub said_text: String,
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
    if file.metadata().map_err(failed)?.len() > CALLS_FILE_MOST {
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
    /// A moment in words, where the rider is: "Tue 22 Dec, 18:41".
    #[must_use]
    pub fn moment_text(&self, unix_ms: i64) -> String {
        self.core().moment_text(unix_ms)
    }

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
            let noted = append_call(&core.store.data_dir().root().join(CALLS_FILE), &call);
            if let Err(error) = &noted {
                // On the host's standard error, which is its log. Nobody may be there.
                let now = core.now().strftime("%F %T");
                let _ = writeln!(
                    io::stderr(),
                    "{now} a call of the coach is not noted: {error}"
                );
            }
            noted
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

    /// The notes of the coaching log about these days.
    pub fn coach_log(&self, first: Date, last: Date) -> Reply<Vec<Stored<LogEntry>>> {
        self.submit(move |core| {
            let entries = core.store.read(|reader| reader.log_between(first, last))?;
            Ok(entries.into_iter().map(Stored::from).collect())
        })
    }

    /// The coaching log.
    #[must_use]
    pub fn coach_notes(&self) -> Watch<CoachNotes> {
        self.core().states.coach_notes.watch()
    }

    /// Gives a note of the coaching log another text. Whoever wrote it stays its author.
    pub fn edit_log_entry(&self, id: Id<LogEntry>, text: impl Into<String>) -> Reply<()> {
        let text = text.into();
        self.submit(move |core| {
            core.store
                .write(|writer| writer.edit(id, |note| note.text = text))?;
            Ok(())
        })
    }

    /// Deletes a note of the coaching log.
    pub fn delete_log_entry(&self, id: Id<LogEntry>) -> Reply<()> {
        self.submit(move |core| Ok(core.store.write(|writer| writer.delete(id))?))
    }

    /// Adds a note to the coaching log. Not about a day to come: it is a record.
    pub fn add_log_entry(&self, source: Source, entry: LogEntry) -> Reply<Id<LogEntry>> {
        self.submit(move |core| {
            if entry.date > core.today() {
                return Err(AppError::Invalid(format!(
                    "{} is still to come: a note is about a day that has been.",
                    day(entry.date)
                )));
            }
            // None about a ride that was deleted meanwhile.
            for link in &entry.links {
                if let EntityLink::Ride(_) = link
                    && !core.store.read(|reader| reader.exists(link))?
                {
                    return Err(AppError::Invalid(
                        "The ride is not there any more.".to_owned(),
                    ));
                }
            }
            let record = core.store.write(|writer| writer.insert(source, entry))?;
            Ok(record.id)
        })
    }

    /// Begins a conversation.
    pub fn start_conversation(&self, title: impl Into<String>) -> Reply<Id<Conversation>> {
        let title = title.into();
        self.submit(move |core| {
            let conversation = Conversation {
                title,
                backend_session: None,
                backend_provider: None,
                ride: None,
                told: None,
                taken_up: false,
            };
            let record = core
                .store
                .write(|writer| writer.insert(Source::User, conversation))?;
            Ok(record.id)
        })
    }

    /// Notes the session with which the coach `coach` can take a conversation up again.
    pub fn set_backend_session(
        &self,
        id: Id<Conversation>,
        coach: impl Into<String>,
        session: impl Into<String>,
    ) -> Reply<()> {
        let (coach, session) = (coach.into(), session.into());
        self.submit(move |core| {
            core.store.write(|writer| {
                writer.edit(id, |conversation| {
                    conversation.backend_session = Some(session);
                    conversation.backend_provider = Some(coach);
                })
            })?;
            Ok(())
        })
    }

    /// The session of a conversation and whose it is; none if it has none or is gone.
    pub fn backend_session(&self, id: Id<Conversation>) -> Reply<Option<(String, String)>> {
        self.submit(move |core| {
            let found = core.store.read(|reader| reader.find(id))?;
            Ok(found.and_then(|record| {
                let (coach, session) = record.data.session()?;
                Some((coach.to_owned(), session.to_owned()))
            }))
        })
    }

    /// Forgets the session of a conversation if it is not of `coach`, who has now been told
    /// something in it: the one it belongs to does not have that.
    pub fn forget_session_of_another(
        &self,
        id: Id<Conversation>,
        coach: impl Into<String>,
    ) -> Reply<()> {
        let coach = coach.into();
        self.submit(move |core| {
            core.store.write(|writer| {
                let conversation = writer.find(id)?.map(|record| record.data);
                let is_anothers = conversation
                    .is_some_and(|one| one.session().is_some_and(|(owner, _)| owner != coach));
                if is_anothers {
                    writer.edit(id, |conversation| {
                        conversation.backend_session = None;
                        conversation.backend_provider = None;
                    })?;
                }
                Ok(())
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
            let record = core.store.write(|writer| {
                // A look's conversation is the rider's once he writes in it.
                if message.speaker == Speaker::Rider {
                    take_up(writer, message.conversation)?;
                }
                writer.insert(source, message)
            })?;
            Ok(message_line(core, record))
        })
    }

    /// Notes that the rider has opened a look's conversation to ask about its ride: it is
    /// his from then on.
    pub fn take_up_conversation(&self, id: Id<Conversation>) -> Reply<()> {
        self.submit(move |core| Ok(core.store.write(|writer| take_up(writer, id))?))
    }

    /// The conversation in which a proposal was made, if the chat made it in one.
    pub fn conversation_of_proposal(&self, id: Id<Proposal>) -> Reply<Option<Id<Conversation>>> {
        self.submit(move |core| {
            let messages = core.store.read(|reader| reader.all::<Message>())?;
            let holds = messages
                .into_iter()
                .find(|message| message.data.proposals.contains(&id));
            Ok(holds.map(|message| message.data.conversation))
        })
    }

    /// Every conversation, the latest first.
    pub fn conversations(&self) -> Reply<Vec<ConversationLine>> {
        self.submit(|core| {
            let mut all = core.store.read(|reader| reader.all::<Conversation>())?;
            all.reverse();
            let now = core.now();
            let today = now.date();
            // Weeks begin on Monday.
            let back = i64::from(today.weekday().to_monday_zero_offset());
            let monday = today.saturating_sub(back.days());
            Ok(all
                .into_iter()
                .map(|record| {
                    let at = record.created_at.as_millisecond();
                    let started = record.created_at.to_zoned(now.time_zone().clone()).date();
                    let group = if started >= monday {
                        "This week"
                    } else {
                        "Earlier"
                    };
                    ConversationLine {
                        id: record.id,
                        title: record.data.title,
                        started_at_unix_ms: at,
                        started_unix_ms: at,
                        started_text: core.moment_text(at),
                        group_text: group.to_owned(),
                        day_text: list_day(started, today),
                        delete_confirm_text: "Delete this conversation?".to_owned(),
                        backend_session: record.data.backend_session,
                        ride: record.data.ride,
                        riders_own: record.data.ride.is_none() || record.data.taken_up,
                    }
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
            Ok(messages
                .into_iter()
                .map(|record| message_line(core, record))
                .collect())
        })
    }

    /// Deletes a conversation with its messages.
    pub fn delete_conversation(&self, id: Id<Conversation>) -> Reply<()> {
        self.submit(move |core| Ok(core.store.write(|writer| writer.delete(id))?))
    }

    /// Notes what the coach was told of the rider in a conversation.
    pub fn set_told(&self, id: Id<Conversation>, told: String) -> Reply<()> {
        self.submit(move |core| {
            core.store
                .write(|writer| writer.edit(id, |conversation| conversation.told = Some(told)))?;
            Ok(())
        })
    }

    /// What the coach was last told of the rider in a conversation.
    pub fn told(&self, id: Id<Conversation>) -> Reply<Option<String>> {
        self.submit(move |core| Ok(core.store.read(|reader| reader.get(id))?.data.told))
    }

    /// What day it is, where the rider is.
    #[must_use]
    pub fn day_now(&self) -> Date {
        self.core().today()
    }
}

/// Makes a look's conversation the rider's; of another, nothing.
fn take_up(
    writer: &mut Writer<'_>,
    id: Id<Conversation>,
) -> std::result::Result<(), coach_store::Error> {
    let conversation = writer.get(id)?.data;
    if conversation.ride.is_some() && !conversation.taken_up {
        writer.edit(id, |conversation| conversation.taken_up = true)?;
    }
    Ok(())
}

/// A day in a list: "Tue 22 Dec", with the year if it is not this one.
fn list_day(date: Date, today: Date) -> String {
    if date.year() == today.year() {
        day(date)
    } else {
        day_of_year(date)
    }
}

fn message_line(core: &Core, record: coach_core::model::Record<Message>) -> MessageLine {
    MessageLine {
        id: record.id,
        speaker: record.data.speaker,
        text: record.data.text,
        proposals: record.data.proposals,
        looked_text: record.data.looked,
        at_unix_ms: record.created_at.as_millisecond(),
        said_text: core.moment_text(record.created_at.as_millisecond()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_ends_with_a_sentence_or_a_word() {
        assert_eq!(shortened("Short.", 10), "Short.");
        assert_eq!(shortened("One. Two. Three is long.", 12), "One. Two.");
        assert_eq!(shortened("No sentence ends here", 14), "No sentence …");
        assert_eq!(shortened("ééééé", 3), "ééé…");
    }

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
