//! What is different at intervals.icu, in words, and what can be done about it.
//!
//! Looking only reads, and what is found changes nothing: it is kept in memory and
//! held against the data of the moment whenever it is shown, so that whatever is done
//! about a difference, here or by hand, makes it disappear.
//!
//! What the rider chooses to do about a difference, and the doing of it, is in `settle`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use coach_core::model::{
    EntityLink, Id, PlannedSession, ProfileField, ProfileValue, Record, Ride, RiderOn,
    SessionStatus,
};
use coach_core::problem::Validate as _;
use coach_store::{Area, Reader};
use coach_sync::content_mark;
use coach_sync::intervals_icu::NAME;
use coach_sync::platform::{
    ActivityContent, ActivitySource as _, PlatformError, RemoteActivity, RemoteRider,
    RemoteSession, RiderSource as _,
};
use coach_sync::queue::{Difference, ReconcileError, RideSpan, external_id};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan as _};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::time::Instant;

use super::{Client, NO_ACCOUNT, ask, settle};
use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::Result;
use crate::offer::{Action, Offer};
use crate::proposals::Proposed;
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
    /// How it is here, and the choice that keeps that.
    pub here: DifferenceSide,
    /// How it is at intervals.icu, and the choice that keeps that.
    pub there: DifferenceSide,
    /// The planned session of the calendar it is of, if it is of one that is there.
    pub session: Option<Id<PlannedSession>>,
    /// What to say of that session where it is looked at.
    pub session_text: Option<String>,
    /// Why what was chosen of it is not chosen any more, or was not done; none otherwise.
    pub note_text: Option<String>,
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

/// One side of a difference: a value to choose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DifferenceSide {
    /// What this side has: "Sat 26 Dec", "Deleted", "220 W".
    pub text: String,
    /// What to say under it: that choosing it deletes something, or does not make the two
    /// sides the same; empty otherwise.
    pub caption: String,
    /// It is chosen, and is done when the rider settles.
    pub chosen: bool,
    /// What choosing it comes to.
    pub effect: DifferenceEffect,
    /// Chooses it, or takes the choice back if it is chosen. Nothing is written by it.
    pub offer: Offer,
}

/// What is done about a difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceAction {
    /// Has it here as it is there. A session that was deleted here is left there.
    TakeTheirs,
    /// Has it there as it is here: a session is sent again, or deleted there, too.
    KeepMine,
    /// Leaves a figure or a ride as it is on both sides, and does not ask about it again
    /// until it changes there.
    Leave,
}

impl DifferenceAction {
    pub(super) fn offered_as(self) -> Action {
        match self {
            Self::TakeTheirs => Action::TakeTheirs,
            Self::KeepMine => Action::KeepMine,
            Self::Leave => Action::Ignore,
        }
    }
}

/// What an answer comes to: what is written on intervals.icu, what here, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceEffect {
    /// What is there is replaced by ours.
    ReplacesThere,
    /// Ours is sent there once more.
    SendsAgain,
    /// It is deleted there.
    DeletesThere,
    /// What is there is taken over here; a ride is taken in.
    TakesOver,
    /// It is deleted here.
    DeletesHere,
    /// Neither side changes.
    Leaves,
}

/// What was found there.
#[derive(Clone, Default)]
pub(super) struct Seen {
    pub(super) rider: Option<RemoteRider>,
    pub(super) rides: Vec<RemoteActivity>,
    pub(super) sessions: Vec<Difference>,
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
    /// One side, not chosen: with what choosing it comes to.
    fn side(
        &self,
        text: impl Into<String>,
        action: DifferenceAction,
        effect: DifferenceEffect,
        caption: impl Into<String>,
        label: &str,
    ) -> DifferenceSide {
        let choose = Command::ChooseDifference {
            id: self.id.to_owned(),
            mark: self.mark.to_owned(),
            action: Some(action),
        };
        DifferenceSide {
            text: text.into(),
            caption: caption.into(),
            chosen: false,
            effect,
            offer: Offer::new(action.offered_as(), label, choose),
        }
    }
}

/// What is different now.
pub(super) fn list(core: &Core, reader: &Reader<'_>, seen: &Seen) -> Result<Vec<SyncDifference>> {
    let mut differences = Vec::new();
    differences.extend(still_there(reader, &seen.sessions)?);
    for difference in &seen.sessions {
        let Some(ours) = reader.find(difference.session())? else {
            continue;
        };
        if ours.data.status == SessionStatus::Planned {
            differences.extend(session(difference, &ours));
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
            let ours = profile.value_on(value.field(), today);
            let figure = figure(&value, ours);
            differences.extend(Some(figure).filter(is_open));
        }
    }
    let (rides, _) = rides(core, reader, &seen.rides)?;
    differences.extend(rides.into_iter().filter(is_open));
    Ok(differences)
}

/// The sessions that have a row: one of their own, or the one of all that were deleted here.
/// Not one whose replacement was refused: that is counted as refused as well.
pub(super) fn with_a_row(
    differences: &[SyncDifference],
    seen: &Seen,
) -> BTreeSet<Id<PlannedSession>> {
    let refused: BTreeSet<_> = seen
        .sessions
        .iter()
        .filter(|difference| {
            matches!(
                difference,
                Difference::ChangedBoth { theirs, .. } if theirs.is_replacement_refused
            )
        })
        .map(Difference::session)
        .collect();
    let own = differences
        .iter()
        .filter_map(|difference| difference.session)
        .filter(move |session| !refused.contains(session));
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

pub(super) fn session_key(id: Id<PlannedSession>) -> String {
    format!("session:{id}")
}

/// How the two sides of a session differ, and what each has.
struct Differs {
    what: String,
    here: String,
    there: String,
    /// The day or the name is another one there, which can be taken over.
    is_named_otherwise: bool,
    /// What to say under ours: all that it replaces there.
    replaces: &'static str,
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
    let is_moved = theirs.date != ours.date;
    let is_renamed = !title.is_empty() && title != ours.title.trim();
    let is_relong = theirs.is_other_length(ours);
    let is_other_kind = theirs.is_other_kind();
    let done: Vec<&str> = [
        (is_moved, "moved"),
        (is_renamed, "renamed"),
        (is_relong, "length changed"),
        (is_other_kind, "kind changed"),
    ]
    .into_iter()
    .filter_map(|(is_it, word)| is_it.then_some(word))
    .collect();
    let is_refused = theirs.is_replacement_refused;
    let how = match done.split_last() {
        _ if is_refused => format!("refused by {NAME}"),
        _ if is_changed_here => "changed on both sides".to_owned(),
        None => "steps or text changed there".to_owned(),
        Some((last, [])) => format!("{last} there"),
        Some((last, rest)) => format!("{} and {last} there", rest.join(", ")),
    };
    // The steps are in the text, which cannot be read back: asked about after the rest.
    let next = if is_named_otherwise && is_text_changed && !is_refused {
        ", steps or text next"
    } else {
        ""
    };
    let named = |date: Date, title: &str, length_s: Option<u32>, kind: &str| {
        let parts = [
            is_moved.then(|| day(date)),
            is_renamed.then(|| title.to_owned()),
            is_relong.then(|| {
                let length = |s: u32| length(Duration::from_secs(s.into()));
                length_s.map_or_else(|| "No length".to_owned(), length)
            }),
            is_other_kind.then(|| kind.to_owned()),
        ];
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        parts.join(", ")
    };
    let (here, there) = if is_named_otherwise {
        let kind = theirs
            .category
            .as_deref()
            .map(kind_name)
            .unwrap_or_default();
        (
            named(ours.date, ours.title.trim(), ours.duration_s, "Workout"),
            named(theirs.date, title, theirs.duration_s, &kind),
        )
    } else {
        ("Your steps".to_owned(), "Other steps or text".to_owned())
    };
    // Ours goes there whole: its day and name along with its steps.
    let replaces = match (is_text_changed, is_moved, is_renamed) {
        // More than these: not listed one by one, and none left out.
        _ if is_relong || is_other_kind => "replaces theirs",
        (true, true, true) => "replaces their day, name and steps",
        (true, true, false) => "replaces their day and steps",
        (true, false, true) => "replaces their name and steps",
        (false, ..) | (true, false, false) => "replaces theirs",
    };
    Some(Differs {
        what: format!("{how}{next}"),
        here,
        there,
        is_named_otherwise,
        replaces,
    })
}

/// The platform's word for a kind of entry, as a word of ours: "RACE_A" is "Race a".
fn kind_name(category: &str) -> String {
    let words = category.replace('_', " ").to_lowercase();
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_uppercase(), letters.as_str())
    })
}

/// What of a session is not the same; `None` if it is by now.
fn session(difference: &Difference, ours: &Record<PlannedSession>) -> Option<SyncDifference> {
    use DifferenceAction::{KeepMine, TakeTheirs};
    use DifferenceEffect::{DeletesHere, Leaves, ReplacesThere, SendsAgain, TakesOver};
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
            let here = question.side(
                differs.here,
                KeepMine,
                ReplacesThere,
                differs.replaces,
                keep,
            );
            let there = if differs.is_named_otherwise {
                let take = if is_both {
                    "Take theirs"
                } else {
                    "Take it over"
                };
                // The steps cannot be read, so taking the rest leaves them different.
                let left = if *is_text_changed {
                    "the steps stay different"
                } else {
                    ""
                };
                question.side(differs.there, TakeTheirs, TakesOver, left, take)
            } else {
                question.side(
                    differs.there,
                    TakeTheirs,
                    Leaves,
                    "they stay different",
                    "Leave the steps there as they are",
                )
            };
            (differs.what, here, there)
        }
        _ => {
            let here = question.side(
                day(ours.data.date),
                KeepMine,
                SendsAgain,
                "",
                "Keep it and send it again",
            );
            let there = question.side(
                "Deleted",
                TakeTheirs,
                DeletesHere,
                "deletes it here",
                "Delete it here too",
            );
            ("deleted there".to_owned(), here, there)
        }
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
        note_text: None,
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
    let is_refused = matches!(
        difference,
        Difference::ChangedBoth { theirs, .. } if theirs.is_replacement_refused
    );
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
            theirs.description.trim(),
            theirs.category,
            theirs.duration_s
        ])
    });
    // Where only the text is in question nothing of ours is at stake: whether ours was
    // changed here meanwhile, also by taking the rest of theirs over, makes it no other
    // question.
    let kind = match kind {
        DifferenceKind::SessionChangedBoth if !is_renamed => DifferenceKind::SessionChanged,
        kind => kind,
    };
    content_mark(&json!([
        kind,
        difference.session(),
        flag,
        is_renamed,
        gone,
        theirs,
        is_refused
    ]))
}

/// What names all sessions that were deleted here at once.
pub(super) const ALL_DELETED: &str = "deleted_here";
/// Up to so many of them are told one by one: more come from a plan that was deleted.
const MOST_DELETED: usize = 3;

/// With what is there, and whether it was changed there.
pub(super) fn deleted_here(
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

/// Of those that were found deleted here, the ones that still are: one may have been taken
/// back since the last comparison.
pub(super) fn still_deleted<'a>(
    reader: &Reader<'_>,
    sessions: &'a [Difference],
) -> Result<Vec<(&'a Difference, &'a RemoteSession, bool)>> {
    let mut still = Vec::new();
    for found in deleted_here(sessions) {
        if reader.find(found.0.session())?.is_none() {
            still.push(found);
        }
    }
    Ok(still)
}

/// The sessions that were deleted here and are still there, because the rider is to say
/// what becomes of them.
fn still_there(reader: &Reader<'_>, sessions: &[Difference]) -> Result<Vec<SyncDifference>> {
    let mark =
        |difference: &Difference| session_mark(DifferenceKind::SessionStillThere, difference, None);
    let row = |id: String, mark: String, how_many: usize, name: String, days: String| {
        let question = Question {
            id: &id,
            mark: &mark,
        };
        let (them, stay) = if how_many == 1 {
            ("it", "stays")
        } else {
            ("them", "stay")
        };
        let here = question.side(
            "Deleted",
            DifferenceAction::KeepMine,
            DifferenceEffect::DeletesThere,
            format!("deletes {them} there"),
            &format!("Delete {them} there too"),
        );
        let there = question.side(
            "Still there",
            DifferenceAction::TakeTheirs,
            DifferenceEffect::Leaves,
            format!("{stay} only there"),
            &format!("Leave {them} there"),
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
            note_text: None,
        }
    };
    let deleted = still_deleted(reader, sessions)?;
    // Told in one by how many were found, so that the row does not fall apart under the
    // rider's eyes when one of them comes back.
    if deleted_here(sessions).count() > MOST_DELETED && !deleted.is_empty() {
        let dates = || deleted.iter().map(|(_, theirs, _)| theirs.date);
        let days = match (dates().min(), dates().max()) {
            (Some(first), Some(last)) if first != last => {
                format!("{} to {}", day(first), day(last))
            }
            (first, _) => first.map(day).unwrap_or_default(),
        };
        // Of every one of them that was found, in whatever order: an answer to them holds
        // when one has come back meanwhile, which is then left out of it.
        let mut marks: Vec<String> = deleted_here(sessions).map(|(one, ..)| mark(one)).collect();
        marks.sort_unstable();
        let all = content_mark(&json!([ALL_DELETED, marks]));
        let name = match deleted.len() {
            1 => "1 session".to_owned(),
            count => format!("{count} sessions"),
        };
        let mut told = row(ALL_DELETED.to_owned(), all, deleted.len(), name, days);
        if deleted.iter().any(|(.., is_changed)| *is_changed) {
            "Still there, some changed".clone_into(&mut told.there.text);
        }
        return Ok(vec![told]);
    }
    let rows = deleted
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
        .collect();
    Ok(rows)
}

/// The figures there that are others than ours, as far as the app would take them.
pub(super) fn figures(rider: &RemoteRider, own: &RiderOn) -> Vec<ProfileValue> {
    let mut values = rider.differences(own);
    values.retain(|value| value.validate().is_ok());
    values
}

pub(super) fn figure_key(field: ProfileField) -> String {
    let name = serde_json::to_value(field).unwrap_or_default();
    format!("figure:{}", name.as_str().unwrap_or_default())
}

fn figure_mark(value: &ProfileValue) -> String {
    content_mark(&json!([DifferenceKind::Figure, value]))
}

fn figure(value: &ProfileValue, ours: Option<&ProfileValue>) -> SyncDifference {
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
    let here = question.side(
        ours,
        DifferenceAction::Leave,
        DifferenceEffect::Leaves,
        "both stay as they are",
        "Leave it",
    );
    let there = question.side(
        in_words(value),
        DifferenceAction::TakeTheirs,
        DifferenceEffect::TakesOver,
        "",
        "Take it over",
    );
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
        note_text: None,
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
        ActivityContent::Withheld => ("", None),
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
    let states = match &key {
        Some(key) => reader.sync_states_for(key)?,
        None => Vec::new(),
    };
    let known: BTreeSet<String> = states
        .into_iter()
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
            ActivityContent::Withheld => withheld += 1,
            // One of ours that is not here any more was deleted here.
            ActivityContent::Open {
                is_ride: true,
                name,
                external_id,
                elapsed_s,
                ..
            } if !external_id
                .as_ref()
                .is_some_and(|id| external_id::is_ours(id)) =>
            {
                let (id, mark) = (ride_key(&ride.id), ride_mark(ride));
                let question = Question {
                    id: &id,
                    mark: &mark,
                };
                let long = elapsed_s.map(|s| length(Duration::from_secs(s.into())));
                let here = question.side(
                    "Not here",
                    DifferenceAction::Leave,
                    DifferenceEffect::Leaves,
                    "stays only there",
                    "Leave it",
                );
                let there = question.side(
                    long.unwrap_or_else(|| "A ride".to_owned()),
                    DifferenceAction::TakeTheirs,
                    DifferenceEffect::TakesOver,
                    "",
                    "Take it in",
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
                    note_text: None,
                });
            }
            ActivityContent::Open { .. } => {}
        }
    }
    Ok((differences, withheld))
}

pub(super) fn ride_key(id: &str) -> String {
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

// ---- Figures on their own --------------------------------------------------------

impl App {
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
                    .write(|writer| settle::propose_figures(writer, values, today))?;
                Ok(made.as_ref().map(settle::proposed))
            })
            .await
        })
    }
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

    /// A rider's answer is stored with the mark of what he was shown and holds while the mark
    /// is the same. If this fails, everything he has answered is asked again.
    #[test]
    fn what_was_answered_is_recognised_by_every_later_version() {
        let session = "01a2a935-b900-728c-9f1f-dbd01509c7c7".parse();
        let session = session.unwrap_or_else(|_| unreachable!());
        let day = jiff::civil::date(2027, 2, 10);
        let theirs = RemoteSession {
            id: "77".to_owned(),
            external_id: None,
            date: day,
            starts_at: jiff::civil::Time::midnight(),
            title: "Sweet spot".to_owned(),
            description: "- 10m 90%".to_owned(),
            category: Some("WORKOUT".to_owned()),
            has_steps: true,
            duration_s: Some(600),
            is_kind_kept: false,
            is_replacement_refused: false,
        };
        let changed = Difference::ChangedBoth {
            session,
            theirs,
            is_text_changed: true,
        };
        let ours = PlannedSession::new(day, "Threshold");
        let both = DifferenceKind::SessionChangedBoth;
        let zones = ProfileValue::PowerZones(coach_core::metrics::PowerZones::default());
        let ride = RemoteActivity {
            id: "i99".to_owned(),
            started_at: day.at(18, 30, 0, 0),
            content: ActivityContent::Open {
                name: "Evening ride".to_owned(),
                is_ride: true,
                external_id: None,
                elapsed_s: Some(3600),
            },
        };
        let marks = [
            session_mark(both, &changed, Some(&ours)),
            content_mark(&json!([ALL_DELETED, ["a", "b"]])),
            figure_mark(&ProfileValue::Ftp(210)),
            figure_mark(&zones),
            ride_mark(&ride),
        ];
        assert_eq!(
            marks,
            [
                "5aa376d9481b6eb715aa48f4d253cf31",
                "54a2697167d95f0792dd4afe3eb87327",
                "35e130e8f2624388b5dd57b563c38d14",
                "8be7aba64300feec90f03081b2301ec8",
                "f7b62ce2780e0f02231c2323ed3ac5e6",
            ]
        );
    }
}
