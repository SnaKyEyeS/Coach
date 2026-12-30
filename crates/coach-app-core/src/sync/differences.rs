//! What is different at intervals.icu, in words, and what can be done about it.
//!
//! Looking only reads, and what is found changes nothing: it is kept in memory and
//! held against the data of the moment whenever it is shown, so that whatever is done
//! about a difference, here or by hand, makes it disappear.
//!
//! What the rider takes over of the calendar or of his figures becomes a proposal like
//! those of the coach: it shows what would change, can be declined and undone. A ride
//! is taken in at once; it changes nothing that was there.

use std::collections::BTreeSet;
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
    /// It in a sentence.
    pub text: String,
    /// What can be done about it; may be nothing.
    pub choices: Vec<DifferenceChoice>,
    /// The same, ready to be sent.
    pub offers: Vec<Offer>,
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
    /// Rides are there that cannot be read.
    RidesWithheld,
    /// A figure of the rider is another one there.
    Figure,
}

/// Something to do about a difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DifferenceChoice {
    /// What the command takes.
    pub action: DifferenceAction,
    /// It on a button.
    pub label: String,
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
    let (rider, mut rides) = match found {
        Ok(found) => found,
        Err(error) => return Ok(Some(error)),
    };
    rides.retain(|ride| ride.started_at.date() >= recent);
    seen.rider = Some(rider);
    seen.rides = rides;
    seen.compared_at = Some(core.now().timestamp());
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

fn choice(action: DifferenceAction, label: &str) -> DifferenceChoice {
    DifferenceChoice {
        action,
        label: label.to_owned(),
    }
}

/// What can be done about a difference, to be pressed.
fn offers(difference: &SyncDifference) -> Vec<Offer> {
    let offer = |choice: &DifferenceChoice| {
        let action = match choice.action {
            DifferenceAction::TakeTheirs => Action::TakeTheirs,
            DifferenceAction::KeepMine => Action::KeepMine,
        };
        let settle = Command::SettleDifference {
            id: difference.id.clone(),
            mark: difference.mark.clone(),
            action: choice.action,
        };
        Offer::new(action, choice.label.as_str(), settle)
    };
    difference.choices.iter().map(offer).collect()
}

/// What is different now.
pub(super) fn list(core: &Core, reader: &Reader<'_>, seen: &Seen) -> Result<Vec<SyncDifference>> {
    let mut differences = found(core, reader, seen)?;
    for difference in &mut differences {
        difference.offers = offers(difference);
    }
    Ok(differences)
}

/// The same without what can be done about each.
fn found(core: &Core, reader: &Reader<'_>, seen: &Seen) -> Result<Vec<SyncDifference>> {
    let mut proposals = reader.proposals(ProposalStatus::Pending)?;
    proposals.retain(|proposal| proposal.source == Source::Sync);
    let proposed = |is_about: &dyn Fn(&Change) -> bool| {
        let about = |proposal: &&Record<Proposal>| proposal.data.draft.changes.iter().any(is_about);
        proposals.iter().find(about).map(|proposal| proposal.id)
    };
    let mut differences = Vec::new();
    differences.extend(still_there(&seen.sessions));
    for difference in &seen.sessions {
        let Some(ours) = reader.find(difference.session())? else {
            continue;
        };
        if ours.data.status == SessionStatus::Planned {
            let proposal = proposed(&|change| session_of(change) == Some(ours.id));
            differences.extend(session(difference, &ours, proposal));
        }
    }
    if let Some(rider) = &seen.rider {
        let (profile, today) = (reader.profile()?, core.today());
        for value in figures(rider, &profile.on(today)) {
            let is_it = |change: &Change| matches!(change, Change::SetProfile(entry) if entry.value == value);
            let ours = profile.value_on(value.field(), today);
            differences.push(figure(&value, ours, proposed(&is_it)));
        }
    }
    differences.extend(rides(core, reader, &seen.rides)?);
    Ok(differences)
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

/// The steps are in the text, and what is written there cannot be read back into ours.
const TEXT_AS_WELL: &str = "Steps or text also changed there; you are asked about them next.";
const LEAVE_TEXT: &str = "Leave the steps there as they are";

fn keep_label(is_text_changed: bool) -> &'static str {
    if is_text_changed {
        "Keep mine and replace the steps there"
    } else {
        "Keep mine and send it again"
    }
}

/// What of a session is not the same; `None` if it is by now.
fn session(
    difference: &Difference,
    ours: &Record<PlannedSession>,
    proposal: Option<Id<Proposal>>,
) -> Option<SyncDifference> {
    use DifferenceAction::{KeepMine, TakeTheirs};
    let name = format!("{}, {}", ours.data.title, day(ours.data.date));
    let (kind, text, take, keep) = match difference {
        Difference::DeletedThere { .. } => (
            DifferenceKind::SessionDeleted,
            format!("{name}, was deleted there."),
            Some("Delete it here too"),
            "Keep it and send it again",
        ),
        Difference::ChangedThere {
            theirs,
            is_text_changed,
            ..
        } => {
            let change = change_there(&ours.data, theirs);
            let text = match (&change, is_text_changed) {
                (Some(change), false) => format!("{name}: {change} there."),
                (Some(change), true) => format!("{name}: {change} there. {TEXT_AS_WELL}"),
                (None, true) => format!("{name}: its steps or text were changed there."),
                (None, false) => return None,
            };
            (
                DifferenceKind::SessionChanged,
                text,
                Some(change.map_or(LEAVE_TEXT, |_| "Take it over")),
                keep_label(*is_text_changed),
            )
        }
        // Told by `still_there`: there is no session here to hold it against.
        Difference::DeletedHere { .. } => return None,
        // Never asked.
        Difference::Over { .. } | Difference::MovedBack { .. } => {
            return None;
        }
        Difference::ChangedBoth {
            theirs,
            is_text_changed,
            ..
        } => {
            let change = change_there(&ours.data, theirs);
            let both = format!("{name}, was changed here, and there as well");
            let text = match (&change, is_text_changed) {
                (Some(change), false) => format!("{both}: {change} there."),
                (Some(change), true) => format!("{both}: {change} there. {TEXT_AS_WELL}"),
                (None, true) => format!("{both}: its steps or text are others there."),
                (None, false) => return None,
            };
            (
                DifferenceKind::SessionChangedBoth,
                text,
                Some(change.map_or(LEAVE_TEXT, |_| "Take theirs")),
                keep_label(*is_text_changed),
            )
        }
    };
    let take = take.filter(|_| proposal.is_none());
    let take = take.map(|label| choice(TakeTheirs, label));
    Some(SyncDifference {
        id: session_key(ours.id),
        mark: session_mark(kind, difference, Some(&ours.data)),
        kind,
        text,
        offers: Vec::new(),
        choices: take.into_iter().chain([choice(KeepMine, keep)]).collect(),
        proposal,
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
    let named = |theirs: &RemoteSession| format!("{}, {}", theirs.title, day(theirs.date));
    let mark =
        |difference: &Difference| session_mark(DifferenceKind::SessionStillThere, difference, None);
    let told = |id: String, mark: String, text: String, them: &str| SyncDifference {
        id,
        mark,
        kind: DifferenceKind::SessionStillThere,
        text,
        offers: Vec::new(),
        choices: vec![
            choice(
                DifferenceAction::KeepMine,
                &format!("Delete {them} there too"),
            ),
            choice(DifferenceAction::TakeTheirs, &format!("Leave {them} there")),
        ],
        proposal: None,
    };
    let deleted: Vec<_> = deleted_here(sessions).collect();
    if let [(_, first, _), .., (_, last, _)] = &deleted[..]
        && deleted.len() > MOST_DELETED
    {
        let text = format!(
            "{} sessions deleted here are still there ({} to {}).",
            deleted.len(),
            named(first),
            named(last)
        );
        // Of every one of them, in whatever order they were found.
        let mut marks: Vec<String> = deleted.iter().map(|(one, ..)| mark(one)).collect();
        marks.sort_unstable();
        let all = content_mark(&json!([ALL_DELETED, marks]));
        return vec![told(ALL_DELETED.to_owned(), all, text, "them")];
    }
    deleted
        .into_iter()
        .map(|(difference, theirs, is_changed)| {
            let why = if is_changed {
                "changed there"
            } else {
                "could not be deleted there"
            };
            let text = format!("{}, was deleted here and {why}.", named(theirs));
            let id = session_key(difference.session());
            told(id, mark(difference), text, "it")
        })
        .collect()
}

/// Day and name as they are there, as far as they are others: "it is on Sat 26 Dec".
fn change_there(ours: &PlannedSession, theirs: &RemoteSession) -> Option<String> {
    if theirs.is_named_as(ours) {
        return None;
    }
    let title = theirs.title.trim();
    let mut changes = Vec::new();
    if theirs.date != ours.date {
        changes.push(format!("is on {}", day(theirs.date)));
    }
    if !title.is_empty() && title != ours.title.trim() {
        changes.push(format!("is called \"{title}\""));
    }
    Some(format!("it {}", changes.join(" and ")))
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

fn figure(
    value: &ProfileValue,
    ours: Option<&ProfileValue>,
    proposal: Option<Id<Proposal>>,
) -> SyncDifference {
    let field = value.field();
    let told = |value: &ProfileValue| {
        let (number, unit) = value_text(value);
        format!("{number} {unit}").trim_end().to_owned()
    };
    let ours = ours.map_or_else(|| "not set".to_owned(), told);
    let take = proposal
        .is_none()
        .then(|| choice(DifferenceAction::TakeTheirs, "Take it over"));
    SyncDifference {
        id: figure_key(field),
        mark: content_mark(&json!([DifferenceKind::Figure, value])),
        kind: DifferenceKind::Figure,
        text: format!("{}: {} there, {ours} here.", field_name(field), told(value)),
        offers: Vec::new(),
        choices: take.into_iter().collect(),
        proposal,
    }
}

/// The rides there that are not here. Those that cannot be read are told in one.
fn rides(
    core: &Core,
    reader: &Reader<'_>,
    theirs: &[RemoteActivity],
) -> Result<Vec<SyncDifference>> {
    let Some(first) = theirs.iter().map(|ride| ride.started_at.date()).min() else {
        return Ok(Vec::new());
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
                let name = if name.trim().is_empty() {
                    "A ride"
                } else {
                    name.trim()
                };
                let long = elapsed_s.map(|s| length(Duration::from_secs(s.into())));
                let long = long.map(|long| format!(" ({long})")).unwrap_or_default();
                let when = ride.started_at.strftime("%a %-d %b, %H:%M");
                let shown = json!([
                    DifferenceKind::Ride,
                    ride.id,
                    ride.started_at,
                    name,
                    elapsed_s
                ]);
                differences.push(SyncDifference {
                    id: ride_key(&ride.id),
                    mark: content_mark(&shown),
                    kind: DifferenceKind::Ride,
                    text: format!("{name}, {when}{long}, is there and not here."),
                    offers: Vec::new(),
                    choices: vec![choice(DifferenceAction::TakeTheirs, "Take it in")],
                    proposal: None,
                });
            }
            ActivityContent::Open { .. } => {}
        }
    }
    if withheld > 0 {
        let text = if withheld == 1 {
            "1 recent ride cannot be read from there (e.g. from Strava). Import its file."
                .to_owned()
        } else {
            format!(
                "{withheld} recent rides cannot be read from there (e.g. from Strava). Import their \
                 files."
            )
        };
        differences.push(SyncDifference {
            id: "withheld".to_owned(),
            mark: content_mark(&json!([DifferenceKind::RidesWithheld, withheld])),
            kind: DifferenceKind::RidesWithheld,
            text,
            offers: Vec::new(),
            choices: Vec::new(),
            proposal: None,
        });
    }
    Ok(differences)
}

fn ride_key(id: &str) -> String {
    format!("ride:{id}")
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

/// What there is to do about a difference.
enum Task {
    /// One session, or all that were deleted here.
    Sessions,
    Figure(ProfileValue),
    Ride(String),
}

const SETTLED: AppError = AppError::NotNow("This difference is not there any more.");
const CHANGED: AppError = AppError::NotNow("This changed meanwhile. Look again.");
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
                Task::Sessions => {
                    app.submit(move |core| settle_sessions(core, &client, &id, &mark, action))
                        .await
                }
                Task::Figure(value) => {
                    app.submit(move |core| {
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
    if !shown.choices.iter().any(|choice| choice.action == action) {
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
            found(core, writer, &seen).and_then(|shown| answerable(shown, id, mark, action));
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
