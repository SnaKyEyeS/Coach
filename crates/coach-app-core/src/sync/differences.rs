//! What is different at intervals.icu, in words, and what can be done about it.
//!
//! Looking only reads, and what is found changes nothing: it is kept in memory and
//! held against the data of the moment whenever it is shown, so that whatever is done
//! about a difference, here or by hand, makes it disappear.
//!
//! What the rider takes over of the calendar or of his figures becomes a proposal like
//! those of the coach: it shows what would change, can be declined and undone. A ride
//! is taken in at once; it changes nothing that was there.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use coach_core::model::{
    Change, Draft, EntityLink, Id, PlannedSession, ProfileEntry, ProfileField, ProfileValue,
    Proposal, ProposalStatus, Record, Ride, RiderOn, SessionStatus, Source, SyncState,
};
use coach_core::problem::Validate as _;
use coach_store::{Area, Reader, Writer};
use coach_sync::content_mark;
use coach_sync::intervals_icu::NAME;
use coach_sync::platform::{
    ActivityContent, ActivitySource as _, PlatformError, RemoteActivity, RemoteRider,
    RemoteSession, RiderSource as _,
};
use coach_sync::queue::{Difference, ReconcileError, RideSpan};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan as _};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::time::Instant;

use super::{Client, NO_ACCOUNT, ask};
use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::library::{FileImport, take_in_ride};
use crate::offer::{Action, Offer};
use crate::proposals::{Proposed, put};
use crate::reply::Reply;
use crate::rider::{field_name, value_text};
use crate::view::format::{day, length};

/// How far back rides are looked for.
const RIDES_DAYS: i64 = 30;

/// Something that is not the same at intervals.icu and here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncDifference {
    /// What commands name it by.
    pub id: String,
    /// What is asked, as far as an answer to it goes: of its kind and of what is there.
    /// An answer gives it back, and counts only for the question that has the same.
    pub mark: String,
    /// What it is about.
    pub kind: DifferenceKind,
    /// What differs, by its name: "Endurance", "4 sessions", "FTP".
    pub name: String,
    /// Its day or days, if it has one: "Fri 25 Dec", "Sun 20 Dec, 09:00".
    pub day_text: Option<String>,
    /// What happened, in a few words: "moved there".
    pub what_text: String,
    /// How it is here, and the answer that keeps that.
    pub here: DifferenceSide,
    /// How it is at intervals.icu, and the answer that keeps that.
    pub there: DifferenceSide,
    /// The planned session of the calendar it is of, if it is of one that is there.
    pub session: Option<Id<PlannedSession>>,
    /// What to say of that session where it is looked at.
    pub session_text: Option<String>,
    /// What to say while a proposal waits.
    pub proposal_text: Option<String>,
    /// The proposal that waits for the rider's answer, if he has chosen to take it
    /// over.
    pub proposal: Option<Id<Proposal>>,
}

/// What a difference is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceKind {
    /// A planned session was changed there.
    SessionChanged,
    /// A planned session was deleted there.
    SessionDeleted,
    /// A planned session was deleted here and could not simply be deleted there, too, as
    /// it was changed there; or several, told in one.
    SessionStillThere,
    /// A planned session was changed on both sides.
    SessionChangedBoth,
    /// A ride is there and not here.
    Ride,
    /// A figure of the rider is another one there.
    Figure,
}

/// One side of a difference.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DifferenceSide {
    /// What this side has: "Sat 26 Dec", "Deleted", "220 W".
    pub text: String,
    /// The answer that keeps this side's; none if there is nothing to choose. One that
    /// deletes or replaces something on intervals.icu has a question to ask first.
    pub offer: Option<Offer>,
    /// What the button says that answers that question with yes: "Delete".
    pub yes_text: Option<String>,
    /// What to say once the answer is given; none if a proposal comes of it.
    pub done_text: Option<String>,
}

/// What is done about a difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceAction {
    /// Has it here as it is there: as a proposal, or for a ride by taking it in. A session
    /// that was deleted here is left there.
    TakeTheirs,
    /// Has it there as it is here: a session is sent again, or deleted there, too.
    KeepMine,
    /// Leaves a figure or a ride as it is on both sides, and does not ask about it again
    /// until it changes there.
    Leave,
}

impl DifferenceAction {
    fn offered_as(self) -> Action {
        match self {
            Self::TakeTheirs => Action::TakeTheirs,
            Self::KeepMine => Action::KeepMine,
            Self::Leave => Action::Ignore,
        }
    }
}

/// What came of it.
#[derive(Debug, Clone, PartialEq)]
pub enum Settled {
    /// It is done.
    Done,
    /// A proposal waits for the rider's answer.
    Proposed(Proposed),
    /// A ride was taken in.
    TakenIn(FileImport),
}

/// What was found there.
#[derive(Clone, Default)]
pub(super) struct Seen {
    rider: Option<RemoteRider>,
    rides: Vec<RemoteActivity>,
    sessions: Vec<Difference>,
    looked: Option<Instant>,
    pub(super) compared_at: Option<Timestamp>,
    /// Why the figures and rides could not be looked at.
    pub(super) problem: Option<String>,
    /// Why the sessions could not be compared. None of ours is sent then.
    pub(super) session_problem: Option<String>,
}

impl Seen {
    pub(super) fn is_due(&self, now: Instant, every: Duration) -> bool {
        self.looked
            .is_none_or(|at| now.saturating_duration_since(at) >= every)
    }

    pub(super) fn is_out_of_date(&mut self) {
        self.looked = None;
    }

    pub(super) fn forget_sessions(&mut self) {
        self.sessions.clear();
        self.session_problem = None;
    }
}

// ---- Looking ----------------------------------------------------------------------

/// Looks at the figures and the rides of the last weeks, and notes which rides here are
/// there already: he is not asked about those, and they are not sent. The first time it looks
/// as far back as there is a ride he would be asked about.
pub(super) fn look(core: &Core, client: &Client) -> Result<Option<PlatformError>> {
    let today = core.today();
    let recent = today.saturating_sub(RIDES_DAYS.days());
    let is_first = lock(&core.sync.seen).compared_at.is_none();
    let open = if is_first {
        client.queue.oldest_open_ride()?
    } else {
        None
    };
    let first = open.map_or(recent, |day| recent.min(day.saturating_sub(1.day())));
    let found = client
        .platform
        .rider()
        .and_then(|rider| Ok((rider, client.platform.activities(first, today)?)));
    if let Ok((_, rides)) = &found
        && core.sync.is_current(client)
    {
        client.queue.note_rides(rides, first, today)?;
    }
    let mut seen = lock(&core.sync.seen);
    if !core.sync.is_current(client) {
        return Ok(None);
    }
    // What will not be better soon is looked at again when it is time.
    if found.as_ref().err().and_then(super::halt).is_none() {
        seen.looked = Some(Instant::now());
    }
    seen.problem = found.as_ref().err().map(ToString::to_string);
    let (rider, rides) = match found {
        Ok(found) => found,
        Err(error) => return Ok(Some(error)),
    };
    let is_recent = |ride: &&RemoteActivity| ride.started_at.date() >= recent;
    seen.rides = rides.iter().filter(is_recent).cloned().collect();
    seen.rider = Some(rider.clone());
    seen.compared_at = Some(core.now().timestamp());
    // The store is not gone into while `seen` is held: whoever reads it for a page locks
    // `seen` from within.
    drop(seen);
    ask_again(core, client.queue.key(), &rider, &rides)?;
    Ok(None)
}

/// Compares the sessions of these days and notes what of ours is to be sent. What the
/// rider is to be asked is what [the queue says](coach_sync::queue::SyncQueue::still_asked)
/// is still open when that is noted, not what was found: he may have answered meanwhile.
pub(super) fn compare(
    core: &Core,
    client: &Client,
    first: Date,
    last: Date,
) -> std::result::Result<(), NotCompared> {
    let found = client.queue.compare(&client.platform, first, last);
    let noted = found.map_err(NotCompared::from).and_then(|found| {
        // Inside the write, so that an answer of the rider's falls before it or after.
        let tell = |asked| {
            let mut seen = lock(&core.sync.seen);
            // Asked under the lock: mirroring turned off clears `seen` after its wish is set.
            if core.sync.is_current(client) && core.sync.wishes().mirrors() {
                seen.session_problem = None;
                seen.sessions = asked;
            }
        };
        let noted = client
            .queue
            .send_calendar_telling(first, last, &found, tell);
        noted.map(drop).map_err(NotCompared::Store)
    });
    if let Err(error) = &noted {
        // `seen` first, then ask: another account's fresh one must not be given this.
        let mut seen = lock(&core.sync.seen);
        if core.sync.is_current(client) {
            seen.session_problem = Some(error.to_string());
        }
    }
    noted
}

/// Why the sessions could not be compared. None of ours is sent then, whichever it is.
#[derive(Debug, thiserror::Error)]
pub(super) enum NotCompared {
    /// The platform did not answer as hoped.
    #[error("{0}")]
    Platform(PlatformError),
    /// The sessions here could not be read.
    #[error("the sessions here could not be read: {0}")]
    Store(coach_store::Error),
}

impl From<ReconcileError> for NotCompared {
    fn from(error: ReconcileError) -> Self {
        match error {
            ReconcileError::Platform(error) => Self::Platform(error),
            ReconcileError::Store(error) => Self::Store(error),
        }
    }
}

// ---- What is shown -----------------------------------------------------------------

/// What names a question, and what an answer to it gives back.
struct Question<'a> {
    id: &'a str,
    mark: &'a str,
}

impl Question<'_> {
    /// One side, with the answer that keeps it.
    fn side(
        &self,
        text: impl Into<String>,
        action: DifferenceAction,
        label: &str,
        done: Option<&str>,
    ) -> DifferenceSide {
        let settle = Command::SettleDifference {
            id: self.id.to_owned(),
            mark: self.mark.to_owned(),
            action,
        };
        DifferenceSide {
            text: text.into(),
            offer: Some(Offer::new(action.offered_as(), label, settle)),
            yes_text: None,
            done_text: done.map(str::to_owned),
        }
    }
}

/// A side with nothing to choose.
fn told(text: impl Into<String>) -> DifferenceSide {
    DifferenceSide {
        text: text.into(),
        ..DifferenceSide::default()
    }
}

impl DifferenceSide {
    /// The same, whose answer is asked about once more.
    fn asking(self, question: impl Into<String>, yes: &str) -> Self {
        Self {
            offer: self.offer.map(|offer| offer.asking(question)),
            yes_text: Some(yes.to_owned()),
            ..self
        }
    }
}

/// What is different now.
pub(super) fn list(core: &Core, reader: &Reader<'_>, seen: &Seen) -> Result<Vec<SyncDifference>> {
    let mut proposals = reader.proposals(ProposalStatus::Pending)?;
    proposals.retain(|proposal| proposal.source == Source::Sync);
    let proposed = |is_about: &dyn Fn(&Change) -> bool| {
        let about = |proposal: &&Record<Proposal>| proposal.data.draft.changes.iter().any(is_about);
        proposals.iter().find(about)
    };
    let mut differences = Vec::new();
    differences.extend(still_there(&seen.sessions));
    for difference in &seen.sessions {
        let Some(ours) = reader.find(difference.session())? else {
            continue;
        };
        if ours.data.status == SessionStatus::Planned {
            // One made of an older state of it is not the row's: "Apply" beside what is
            // there now would make something else of it.
            let proposal = take_over(difference, &ours).and_then(|now| {
                proposals
                    .iter()
                    .find(|p| p.data.draft.changes == now.changes)
            });
            differences.extend(session(difference, &ours, proposal));
        }
    }
    let left = match core.sync.key() {
        Some(account) => reader.left_alone(&account)?,
        None => BTreeMap::new(),
    };
    let is_open = |difference: &SyncDifference| left.get(&difference.id) != Some(&difference.mark);
    if let Some(rider) = &seen.rider {
        let (profile, today) = (reader.profile()?, core.today());
        for value in figures(rider, &profile.on(today)) {
            let is_it = |change: &Change| matches!(change, Change::SetProfile(entry) if entry.value == value);
            let ours = profile.value_on(value.field(), today);
            let figure = figure(&value, ours, proposed(&is_it));
            differences.extend(Some(figure).filter(is_open));
        }
    }
    let (rides, _) = rides(core, reader, &seen.rides)?;
    differences.extend(rides.into_iter().filter(is_open));
    Ok(differences)
}

/// The sessions that have a row: one of their own, or the one of all that were deleted here.
pub(super) fn with_a_row(
    differences: &[SyncDifference],
    seen: &Seen,
) -> BTreeSet<Id<PlannedSession>> {
    let own = differences
        .iter()
        .filter_map(|difference| difference.session);
    let deleted = deleted_here(&seen.sessions).map(|(difference, ..)| difference.session());
    own.chain(deleted).collect()
}

/// The rides that are there and not here and cannot be read, told in a sentence; none if
/// there are none. There is nothing to answer about them.
pub(super) fn held_back(core: &Core, reader: &Reader<'_>, seen: &Seen) -> Result<Option<String>> {
    let (_, count) = rides(core, reader, &seen.rides)?;
    Ok(match count {
        0 => None,
        1 => Some(
            "1 recent ride cannot be read from there (e.g. from Strava). Import its file."
                .to_owned(),
        ),
        count => Some(format!(
            "{count} recent rides cannot be read from there (e.g. from Strava). Import their \
             files."
        )),
    })
}

fn session_of(change: &Change) -> Option<Id<PlannedSession>> {
    match change {
        Change::MoveSession { id, .. }
        | Change::ReplaceSession { id, .. }
        | Change::RemoveSession { id, .. } => Some(*id),
        _ => None,
    }
}

fn session_key(id: Id<PlannedSession>) -> String {
    format!("session:{id}")
}

/// What to say while a proposal waits.
fn waiting_text(proposal: &Record<Proposal>) -> String {
    match proposal.data.draft.changes.len() {
        0 | 1 => "Taken over. It changes here when you apply it.".to_owned(),
        changes => format!(
            "Taken over with {} more. Apply changes them all.",
            changes - 1
        ),
    }
}

/// How the two sides of a session differ, and what each has.
struct Differs {
    what: String,
    here: String,
    there: String,
    /// The day or the name is another one there, which can be taken over.
    is_named_otherwise: bool,
    /// What to ask before ours takes the place of theirs: all that is replaced there.
    ask: &'static str,
}

/// `None` if they do not differ by now.
fn differs(
    ours: &PlannedSession,
    theirs: &RemoteSession,
    is_text_changed: bool,
    is_changed_here: bool,
) -> Option<Differs> {
    let title = theirs.title.trim();
    let is_named_otherwise = !theirs.is_named_as(ours);
    if !is_named_otherwise && !is_text_changed {
        return None;
    }
    let is_moved = is_named_otherwise && theirs.date != ours.date;
    let is_renamed = is_named_otherwise && !title.is_empty() && title != ours.title.trim();
    let how = match (is_changed_here, is_moved, is_renamed) {
        (true, ..) => "changed on both sides",
        (false, true, true) => "moved and renamed there",
        (false, true, false) => "moved there",
        (false, false, true) => "renamed there",
        (false, false, false) => "steps or text changed there",
    };
    // The steps are in the text, which cannot be read back: asked about after the rest.
    let next = if is_named_otherwise && is_text_changed {
        ", steps or text next"
    } else {
        ""
    };
    let named = |date: Date, title: &str| match (is_moved, is_renamed) {
        (true, true) => format!("{}, {title}", day(date)),
        (false, true) => title.to_owned(),
        _ => day(date),
    };
    let (here, there) = if is_named_otherwise {
        (
            named(ours.date, ours.title.trim()),
            named(theirs.date, title),
        )
    } else {
        ("Your steps".to_owned(), "Other steps or text".to_owned())
    };
    // Ours goes there whole: its day and name along with its steps.
    let ask = match (is_text_changed, is_moved, is_renamed) {
        (false, ..) => "Replace it on intervals.icu with yours?",
        (true, true, true) => {
            "Replace the day, the name and the steps on intervals.icu with yours?"
        }
        (true, true, false) => "Replace the day and the steps on intervals.icu with yours?",
        (true, false, true) => "Replace the name and the steps on intervals.icu with yours?",
        (true, false, false) => "Replace the steps on intervals.icu with yours?",
    };
    Some(Differs {
        what: format!("{how}{next}"),
        here,
        there,
        is_named_otherwise,
        ask,
    })
}

/// What of a session is not the same; `None` if it is by now.
fn session(
    difference: &Difference,
    ours: &Record<PlannedSession>,
    proposal: Option<&Record<Proposal>>,
) -> Option<SyncDifference> {
    use DifferenceAction::{KeepMine, TakeTheirs};
    let kind = match difference {
        Difference::DeletedThere { .. } => DifferenceKind::SessionDeleted,
        Difference::ChangedThere { .. } => DifferenceKind::SessionChanged,
        Difference::ChangedBoth { .. } => DifferenceKind::SessionChangedBoth,
        // Told by `still_there`: there is no session here to hold it against.
        Difference::DeletedHere { .. } => return None,
        // Never asked.
        Difference::Over { .. } | Difference::MovedBack { .. } => return None,
    };
    let id = session_key(ours.id);
    let mark = session_mark(kind, difference, Some(&ours.data));
    let question = Question {
        id: &id,
        mark: &mark,
    };
    let (what, here, there) = match difference {
        Difference::ChangedThere {
            theirs,
            is_text_changed,
            ..
        }
        | Difference::ChangedBoth {
            theirs,
            is_text_changed,
            ..
        } => {
            let is_both = kind == DifferenceKind::SessionChangedBoth;
            let differs = differs(&ours.data, theirs, *is_text_changed, is_both)?;
            let keep = if *is_text_changed {
                "Keep mine and replace the steps there"
            } else {
                "Keep mine and send it again"
            };
            let done = Some("Kept yours. It is sent there.");
            let here = question
                .side(differs.here, KeepMine, keep, done)
                .asking(differs.ask, "Replace");
            let there = if differs.is_named_otherwise {
                let take = if is_both {
                    "Take theirs"
                } else {
                    "Take it over"
                };
                question.side(differs.there, TakeTheirs, take, None)
            } else {
                question.side(
                    differs.there,
                    TakeTheirs,
                    "Leave the steps there as they are",
                    Some("Left the steps there."),
                )
            };
            (differs.what, here, there)
        }
        _ => {
            let here = question.side(
                day(ours.data.date),
                KeepMine,
                "Keep it and send it again",
                Some("Kept. It is sent again."),
            );
            let there = question.side("Deleted", TakeTheirs, "Delete it here too", None);
            ("deleted there".to_owned(), here, there)
        }
    };
    // While the proposal waits, there is nothing more to take over.
    let there = match proposal {
        Some(_) => told(there.text),
        None => there,
    };
    Some(SyncDifference {
        id,
        mark,
        kind,
        name: ours.data.title.clone(),
        day_text: Some(day(ours.data.date)),
        session_text: Some(format!("Differs from {NAME}: {what}.")),
        what_text: what,
        here,
        there,
        session: Some(ours.id),
        proposal_text: proposal.map(waiting_text),
        proposal: proposal.map(|proposal| proposal.id),
    })
}

/// The mark of what is asked of one session: what kind of question it is, and what is
/// there, as far as a change of it there is a difference (the time of day is not). With
/// ours, also whether theirs has another day or name, which decides what the answer to
/// take theirs does.
fn session_mark(
    kind: DifferenceKind,
    difference: &Difference,
    ours: Option<&PlannedSession>,
) -> String {
    let gone = match difference {
        Difference::DeletedThere { remote_id, .. } => remote_id.as_deref(),
        _ => None,
    };
    let (theirs, flag) = match difference {
        Difference::DeletedThere { .. }
        | Difference::Over { .. }
        | Difference::MovedBack { .. } => (None, false),
        Difference::DeletedHere {
            theirs,
            is_changed_there,
            ..
        } => (Some(theirs), *is_changed_there),
        Difference::ChangedThere {
            theirs,
            is_text_changed,
            ..
        }
        | Difference::ChangedBoth {
            theirs,
            is_text_changed,
            ..
        } => (Some(theirs), *is_text_changed),
    };
    let is_renamed = theirs
        .zip(ours)
        .is_some_and(|(theirs, ours)| !theirs.is_named_as(ours));
    let theirs = theirs.map(|theirs| {
        json!([
            theirs.id,
            theirs.date,
            theirs.title,
            theirs.description.trim()
        ])
    });
    content_mark(&json!([
        kind,
        difference.session(),
        flag,
        is_renamed,
        gone,
        theirs
    ]))
}

/// What names all sessions that were deleted here at once.
const ALL_DELETED: &str = "deleted_here";
/// Up to so many of them are told one by one: more come from a plan that was deleted.
const MOST_DELETED: usize = 3;

/// With what is there, and whether it was changed there.
fn deleted_here(
    sessions: &[Difference],
) -> impl Iterator<Item = (&Difference, &RemoteSession, bool)> {
    sessions.iter().filter_map(|difference| match difference {
        Difference::DeletedHere {
            theirs,
            is_changed_there,
            ..
        } => Some((difference, theirs, *is_changed_there)),
        _ => None,
    })
}

/// The sessions that were deleted here and are still there, because the rider is to say
/// what becomes of them.
fn still_there(sessions: &[Difference]) -> Vec<SyncDifference> {
    let mark =
        |difference: &Difference| session_mark(DifferenceKind::SessionStillThere, difference, None);
    let row = |id: String, mark: String, how_many: usize, name: String, days: String| {
        let question = Question {
            id: &id,
            mark: &mark,
        };
        let (them, ask) = if how_many == 1 {
            ("it", format!("Delete it on {NAME}?"))
        } else {
            (
                "them",
                format!("Delete these {how_many} sessions on {NAME}?"),
            )
        };
        let here = question
            .side(
                "Deleted",
                DifferenceAction::KeepMine,
                &format!("Delete {them} there too"),
                Some("To be deleted there."),
            )
            .asking(ask, "Delete");
        let there = question.side(
            "Still there",
            DifferenceAction::TakeTheirs,
            &format!("Leave {them} there"),
            Some("Left there."),
        );
        SyncDifference {
            id,
            mark,
            kind: DifferenceKind::SessionStillThere,
            name,
            day_text: Some(days),
            what_text: "deleted here".to_owned(),
            here,
            there,
            session: None,
            session_text: None,
            proposal_text: None,
            proposal: None,
        }
    };
    let deleted: Vec<_> = deleted_here(sessions).collect();
    if deleted.len() > MOST_DELETED {
        let dates = || deleted.iter().map(|(_, theirs, _)| theirs.date);
        let days = match (dates().min(), dates().max()) {
            (Some(first), Some(last)) if first != last => {
                format!("{} to {}", day(first), day(last))
            }
            (first, _) => first.map(day).unwrap_or_default(),
        };
        // Of every one of them, in whatever order they were found.
        let mut marks: Vec<String> = deleted.iter().map(|(one, ..)| mark(one)).collect();
        marks.sort_unstable();
        let all = content_mark(&json!([ALL_DELETED, marks]));
        let name = format!("{} sessions", deleted.len());
        let mut told = row(ALL_DELETED.to_owned(), all, deleted.len(), name, days);
        if deleted.iter().any(|(.., is_changed)| *is_changed) {
            "Still there, some changed".clone_into(&mut told.there.text);
        }
        return vec![told];
    }
    deleted
        .into_iter()
        .map(|(difference, theirs, is_changed)| {
            let id = session_key(difference.session());
            let title = theirs.title.trim();
            let name = if title.is_empty() { "A session" } else { title };
            let mut told = row(id, mark(difference), 1, name.to_owned(), day(theirs.date));
            if is_changed {
                "Still there, changed".clone_into(&mut told.there.text);
            } else {
                "deleted here, could not be deleted there".clone_into(&mut told.what_text);
            }
            told
        })
        .collect()
}

/// The figures there that are others than ours, as far as the app would take them.
fn figures(rider: &RemoteRider, own: &RiderOn) -> Vec<ProfileValue> {
    let mut values = rider.differences(own);
    values.retain(|value| value.validate().is_ok());
    values
}

fn figure_key(field: ProfileField) -> String {
    let name = serde_json::to_value(field).unwrap_or_default();
    format!("figure:{}", name.as_str().unwrap_or_default())
}

fn figure_mark(value: &ProfileValue) -> String {
    content_mark(&json!([DifferenceKind::Figure, value]))
}

/// Said once a figure or a ride is left.
const LEFT: &str = "Left as it is.";

fn figure(
    value: &ProfileValue,
    ours: Option<&ProfileValue>,
    proposal: Option<&Record<Proposal>>,
) -> SyncDifference {
    let field = value.field();
    let in_words = |value: &ProfileValue| {
        let (number, unit) = value_text(value);
        format!("{number} {unit}").trim_end().to_owned()
    };
    let ours = ours.map_or_else(|| "not set".to_owned(), in_words);
    let (id, mark) = (figure_key(field), figure_mark(value));
    let question = Question {
        id: &id,
        mark: &mark,
    };
    let here = question.side(ours, DifferenceAction::Leave, "Leave it", Some(LEFT));
    let there = match proposal {
        Some(_) => told(in_words(value)),
        None => question.side(
            in_words(value),
            DifferenceAction::TakeTheirs,
            "Take it over",
            None,
        ),
    };
    SyncDifference {
        id,
        mark,
        kind: DifferenceKind::Figure,
        name: field_name(field).to_owned(),
        day_text: None,
        what_text: "Your profile".to_owned(),
        here,
        there,
        session: None,
        session_text: None,
        proposal_text: proposal.map(waiting_text),
        proposal: proposal.map(|proposal| proposal.id),
    }
}

fn ride_name(name: &str) -> &str {
    let name = name.trim();
    if name.is_empty() { "A ride" } else { name }
}

/// Of what a ride there shows.
fn ride_mark(ride: &RemoteActivity) -> String {
    let (name, elapsed_s) = match &ride.content {
        ActivityContent::Open {
            name, elapsed_s, ..
        } => (ride_name(name), *elapsed_s),
        ActivityContent::Withheld { .. } => ("", None),
    };
    content_mark(&json!([
        DifferenceKind::Ride,
        ride.id,
        ride.started_at,
        name,
        elapsed_s
    ]))
}

/// The rides there that are not here, and how many more there are that cannot be read.
fn rides(
    core: &Core,
    reader: &Reader<'_>,
    theirs: &[RemoteActivity],
) -> Result<(Vec<SyncDifference>, usize)> {
    let Some(first) = theirs.iter().map(|ride| ride.started_at.date()).min() else {
        return Ok((Vec::new(), 0));
    };
    let key = core.sync.key();
    let known: BTreeSet<String> = reader
        .all::<SyncState>()?
        .into_iter()
        .filter(|state| Some(&state.data.target) == key.as_ref())
        .filter(|state| matches!(state.data.entity, EntityLink::Ride(_)))
        .filter_map(|state| state.data.remote_id)
        .collect();
    let zone = core.now().time_zone().clone();
    let ours: Vec<RideSpan> = reader
        .rides_between(first.saturating_sub(1.day()), core.today())?
        .iter()
        .map(|ride: &Record<Ride>| RideSpan::of(ride, &zone))
        .collect();
    let is_here = |ride: &RemoteActivity| {
        known.contains(&ride.id) || ours.iter().any(|ours| ours.is_ridden_with(ride))
    };
    let mut differences = Vec::new();
    let mut withheld = 0;
    for ride in theirs.iter().filter(|ride| !is_here(ride)) {
        match &ride.content {
            ActivityContent::Withheld { .. } => withheld += 1,
            // One of ours that is not here any more was deleted here.
            ActivityContent::Open {
                is_ride: true,
                name,
                external_id,
                elapsed_s,
                ..
            } if !external_id
                .as_ref()
                .is_some_and(|id| id.starts_with("coach-")) =>
            {
                let (id, mark) = (ride_key(&ride.id), ride_mark(ride));
                let question = Question {
                    id: &id,
                    mark: &mark,
                };
                let long = elapsed_s.map(|s| length(Duration::from_secs(s.into())));
                let here =
                    question.side("Not here", DifferenceAction::Leave, "Leave it", Some(LEFT));
                let there = question.side(
                    long.unwrap_or_else(|| "A ride".to_owned()),
                    DifferenceAction::TakeTheirs,
                    "Take it in",
                    Some("Taken in."),
                );
                differences.push(SyncDifference {
                    id,
                    mark,
                    kind: DifferenceKind::Ride,
                    name: ride_name(name).to_owned(),
                    day_text: Some(ride.started_at.strftime("%a %-d %b, %H:%M").to_string()),
                    what_text: "only there".to_owned(),
                    here,
                    there,
                    session: None,
                    session_text: None,
                    proposal_text: None,
                    proposal: None,
                });
            }
            ActivityContent::Open { .. } => {}
        }
    }
    Ok((differences, withheld))
}

fn ride_key(id: &str) -> String {
    format!("ride:{id}")
}

/// Forgets what the rider left of this account that is something else there by now: a
/// figure that has another value there or none, a ride that is listed otherwise. A ride
/// that is not listed any more says nothing.
fn ask_again(
    core: &Core,
    account: &str,
    rider: &RemoteRider,
    rides: &[RemoteActivity],
) -> Result<()> {
    if core
        .store
        .read(|reader| reader.left_alone(account))?
        .is_empty()
    {
        return Ok(());
    }
    // All that is set there, whatever ours are.
    let figures: BTreeMap<String, String> = figures(rider, &RiderOn::default())
        .iter()
        .map(|value| (figure_key(value.field()), figure_mark(value)))
        .collect();
    let rides: BTreeMap<String, String> = rides
        .iter()
        .map(|ride| (ride_key(&ride.id), ride_mark(ride)))
        .collect();
    let has_changed = |(id, mark): &(&String, &String)| {
        if id.starts_with("figure:") {
            figures.get(*id) != Some(*mark)
        } else {
            rides.get(*id).is_some_and(|now| now != *mark)
        }
    };
    // Read and forgotten in one write: what he leaves meanwhile, of what is there now,
    // is not forgotten for what he left of it before.
    core.store.write(|writer| {
        let left = writer.left_alone(account)?;
        for (id, _) in left.iter().filter(has_changed) {
            writer.forget_left_alone(account, id)?;
        }
        Ok(())
    })?;
    Ok(())
}

// ---- Doing something about it --------------------------------------------------------

fn draft(changes: Vec<Change>, reason: String) -> Draft {
    Draft {
        changes,
        reason,
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

fn proposed(made: &Record<Proposal>) -> Proposed {
    Proposed {
        id: made.id,
        status: made.data.status,
    }
}

/// Proposes figures from there; `None` if there are none.
fn propose_figures(
    writer: &mut Writer<'_>,
    values: Vec<ProfileValue>,
    from: Date,
) -> std::result::Result<Option<Record<Proposal>>, coach_store::Error> {
    if values.is_empty() {
        return Ok(None);
    }
    let change = |value| {
        Change::SetProfile(ProfileEntry {
            from,
            value,
            note: format!("from {NAME}"),
        })
    };
    let changes = values.into_iter().map(change).collect();
    let reason = format!("Your profile at {NAME} has other figures.");
    put(writer, Source::Sync, draft(changes, reason)).map(Some)
}

/// What takes a session over as it is there.
fn take_over(difference: &Difference, ours: &Record<PlannedSession>) -> Option<Draft> {
    let (id, revision) = (ours.id, Some(ours.revision));
    let theirs = match difference {
        Difference::DeletedThere { .. } => {
            let change = Change::RemoveSession { id, revision };
            return Some(draft(vec![change], format!("You deleted it at {NAME}.")));
        }
        Difference::ChangedThere { theirs, .. } | Difference::ChangedBoth { theirs, .. } => theirs,
        // Nothing changes here by it.
        Difference::DeletedHere { .. } | Difference::Over { .. } | Difference::MovedBack { .. } => {
            return None;
        }
    };
    if theirs.is_named_as(&ours.data) {
        return None;
    }
    let title = theirs.title.trim();
    let change = if title.is_empty() || title == ours.data.title.trim() {
        Change::MoveSession {
            id,
            revision,
            to: theirs.date,
        }
    } else {
        let mut session = ours.data.clone();
        session.move_to(theirs.date);
        session.title = title.chars().take(200).collect();
        Change::ReplaceSession {
            id,
            revision,
            session,
        }
    };
    Some(draft(vec![change], format!("It was changed at {NAME}.")))
}

/// Leaves a figure or a ride as it is. A proposal to take over that figure and nothing
/// else is answered by it.
fn leave(core: &Core, client: &Client, id: &str, mark: &str) -> Result<Settled> {
    if !core.sync.is_current(client) {
        return Err(NO_ACCOUNT);
    }
    core.store.write(|writer| {
        writer.leave_alone(client.queue.key(), id, mark)?;
        for proposal in writer.proposals(ProposalStatus::Pending)? {
            let changes = &proposal.data.draft.changes;
            let is_it = changes.iter().all(|change| {
                matches!(change, Change::SetProfile(entry) if figure_key(entry.value.field()) == id)
            });
            if proposal.source == Source::Sync && is_it {
                writer.decline(proposal.id, "You left it as it is.")?;
            }
        }
        Ok(())
    })?;
    core.touch(&[Area::Sync]);
    Ok(Settled::Done)
}

/// What there is to do about a difference.
enum Task {
    /// A figure or a ride is left as it is.
    Leave,
    /// One session, or all that were deleted here.
    Sessions,
    Figure(ProfileValue),
    Ride(String),
}

const SETTLED: AppError = AppError::NotNow("This difference is not there any more.");
/// Said of an answer to what is asked no more, also where a question is taken back.
pub(super) const CHANGED_TEXT: &str = "This changed meanwhile. Look again.";
/// Said of a difference that is gone without an answer.
/// It is not said that it differs no more: several told in one may be told one by one now.
pub(super) const GONE_TEXT: &str = "Not asked any more.";
const CHANGED: AppError = AppError::NotNow(CHANGED_TEXT);
const NO_CHOICE: AppError = AppError::NotNow("That cannot be done about this difference.");

impl App {
    /// Does something about one of the [`SyncOverview::differences`](super::SyncOverview).
    /// What is there is taken over as a proposal, which changes nothing before the rider
    /// accepts it; a ride is taken in. `mark` is that of the difference as it was shown:
    /// if another is asked of it by now, nothing is done.
    pub fn settle_difference(
        &self,
        id: impl Into<String>,
        mark: impl Into<String>,
        action: DifferenceAction,
    ) -> Reply<Settled> {
        let (app, id, mark) = (self.clone(), id.into(), mark.into());
        self.spawn(async move {
            let client = app.core().sync.client().ok_or(NO_ACCOUNT)?;
            let (key, shown) = (id.clone(), mark.clone());
            let task = app
                .submit(move |core| find(core, &key, &shown, action))
                .await?;
            match task {
                Task::Leave => {
                    app.submit(move |core| leave(core, &client, &id, &mark))
                        .await
                }
                Task::Sessions => {
                    app.submit(move |core| settle_sessions(core, &client, &id, &mark, action))
                        .await
                }
                Task::Figure(value) => {
                    app.submit(move |core| {
                        if !core.sync.is_current(&client) {
                            return Err(NO_ACCOUNT);
                        }
                        let today = core.today();
                        let made = core
                            .store
                            .write(|writer| propose_figures(writer, vec![value], today))?;
                        Ok(made.map_or(Settled::Done, |made| Settled::Proposed(proposed(&made))))
                    })
                    .await
                }
                Task::Ride(id) => {
                    let (platform, name) = (client.platform.clone(), format!("{NAME} {id}.fit"));
                    let remote = id.clone();
                    let file = ask(move || platform.original_file(&remote)).await?;
                    app.submit(move |core| {
                        if !core.sync.is_current(&client) {
                            return Err(NO_ACCOUNT);
                        }
                        let taken = take_in_ride(core, &file, &name, Some(NAME))?;
                        if let FileImport::Ride { ride, .. } = &taken {
                            client.queue.came_from_there(*ride, &id)?;
                        }
                        Ok(Settled::TakenIn(taken))
                    })
                    .await
                }
            }
        })
    }

    /// Reads the rider's figures from intervals.icu and proposes those that are
    /// different here. None if there is no difference. Nothing changes until the
    /// rider accepts.
    pub fn pull_profile(&self) -> Reply<Option<Proposed>> {
        let app = self.clone();
        self.spawn(async move {
            let client = app.core().sync.client().ok_or(NO_ACCOUNT)?;
            let platform = client.platform.clone();
            let remote = ask(move || platform.rider()).await?;
            app.submit(move |core| {
                if !core.sync.is_current(&client) {
                    return Err(NO_ACCOUNT);
                }
                let today = core.today();
                let own = core.store.read(|reader| reader.profile())?.on(today);
                let values = figures(&remote, &own);
                ask_again(core, client.queue.key(), &remote, &[])?;
                lock(&core.sync.seen).rider = Some(remote);
                core.touch(&[Area::Sync]);
                let made = core
                    .store
                    .write(|writer| propose_figures(writer, values, today))?;
                Ok(made.as_ref().map(proposed))
            })
            .await
        })
    }
}

/// The difference with this name, if it is still shown, is the question that was answered
/// and this can be done about it.
fn answerable(
    shown: Vec<SyncDifference>,
    id: &str,
    mark: &str,
    action: DifferenceAction,
) -> Result<()> {
    let shown = shown
        .into_iter()
        .find(|shown| shown.id == id)
        .ok_or(SETTLED)?;
    if shown.mark != mark {
        return Err(CHANGED);
    }
    let is_offered = [&shown.here, &shown.there].iter().any(|side| {
        let offer = side.offer.as_ref();
        offer.is_some_and(|offer| offer.action == action.offered_as())
    });
    if !is_offered {
        return Err(NO_CHOICE);
    }
    Ok(())
}

/// What an answer is about. Of sessions [`settle_sessions`] alone judges whether it still
/// counts, where it notes it.
fn find(core: &Core, id: &str, mark: &str, action: DifferenceAction) -> Result<Task> {
    let seen = lock(&core.sync.seen).clone();
    if id == ALL_DELETED || seen.sessions.iter().any(|d| session_key(d.session()) == id) {
        return Ok(Task::Sessions);
    }
    let shown = core.store.read(|reader| Ok(list(core, reader, &seen)))??;
    // What is asked by now may have been learnt since the page was made.
    answerable(shown, id, mark, action).inspect_err(|_| core.touch(&[Area::Sync]))?;
    if action == DifferenceAction::Leave {
        return Ok(Task::Leave);
    }
    if let Some(ride) = seen.rides.iter().find(|ride| ride_key(&ride.id) == id) {
        return Ok(Task::Ride(ride.id.clone()));
    }
    let own = core.store.read(|reader| reader.profile())?.on(core.today());
    let values = seen.rider.map(|rider| figures(&rider, &own));
    let mut values = values.unwrap_or_default().into_iter();
    let value = values.find(|value| figure_key(value.field()) == id);
    value.map(Task::Figure).ok_or(SETTLED)
}

/// Notes an answer about one session, or about all that were deleted here. Whether it is
/// about what is asked now is judged in the write of the store that notes it, in which a
/// comparison also gives the page what it found: so a comparison ends before, and an
/// answer to what it replaced is refused, or after, and knows the answer.
///
/// What was answered is taken off the page only when that write has succeeded, so that
/// the page never says less than there is to decide by what the store holds; and only
/// that very question, so that one asked anew since stays.
fn settle_sessions(
    core: &Core,
    client: &Client,
    id: &str,
    mark: &str,
    action: DifferenceAction,
) -> Result<Settled> {
    let is_kept = action == DifferenceAction::KeepMine;
    let mut answered = Vec::new();
    let settled = core.store.write(|writer| {
        let seen = lock(&core.sync.seen).clone();
        let checked =
            list(core, writer, &seen).and_then(|shown| answerable(shown, id, mark, action));
        if let Err(refused) = checked {
            return Ok(Err(refused));
        }
        let is_asked = |difference: &&Difference| {
            if id == ALL_DELETED {
                matches!(difference, Difference::DeletedHere { .. })
            } else {
                session_key(difference.session()) == id
            }
        };
        let mut settled = Err(SETTLED);
        for difference in seen.sessions.iter().filter(is_asked) {
            let session = difference.session();
            // Without one there is nothing to take over: the steps there are left alone.
            let draft = match writer.find(session)? {
                Some(ours) if !is_kept => take_over(difference, &ours),
                _ => None,
            };
            if let Some(draft) = draft {
                if client.queue.is_open(writer, difference)? {
                    let made = put(writer, Source::Sync, draft)?;
                    // It stays on the page, with the proposal that waits.
                    return Ok(Ok(Settled::Proposed(proposed(&made))));
                }
                return Ok(Err(SETTLED));
            }
            let is_done = if is_kept {
                client.queue.keep_ours_in(writer, difference)?
            } else {
                client.queue.take_theirs_in(writer, difference)?
            };
            if is_done && is_kept {
                decline_taking_over(writer, session)?;
            }
            if is_done {
                settled = Ok(Settled::Done);
            }
            // Answered now, or before: either way it is not asked any more.
            answered.push(difference.clone());
        }
        Ok(settled)
    })?;
    lock(&core.sync.seen)
        .sessions
        .retain(|known| !answered.contains(known));
    if is_kept && matches!(settled, Ok(Settled::Done)) {
        core.sync.calendar_has_changed();
    }
    core.touch(&[Area::Sync]);
    settled
}

/// A proposal to take a session over is answered by keeping ours.
fn decline_taking_over(
    writer: &mut Writer<'_>,
    session: Id<PlannedSession>,
) -> std::result::Result<(), coach_store::Error> {
    for proposal in writer.proposals(ProposalStatus::Pending)? {
        let changes = &proposal.data.draft.changes;
        let is_it = changes
            .iter()
            .all(|change| session_of(change) == Some(session));
        if proposal.source == Source::Sync && is_it {
            writer.decline(proposal.id, "You kept yours.")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_that_cannot_be_read_are_not_compared() {
        let broken = coach_store::Error::CannotUndo("a trouble of the store".to_owned());
        let error = NotCompared::from(ReconcileError::Store(broken));
        // It is an error like that of the platform, and says what it is.
        assert!(matches!(error, NotCompared::Store(_)));
        assert!(
            error
                .to_string()
                .starts_with("the sessions here could not be read")
        );
    }
}
