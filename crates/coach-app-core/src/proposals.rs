//! Proposals that wait for the rider, and the answers. What each says is in `lines`.

mod lines;

use std::collections::BTreeMap;
use std::sync::Arc;

use coach_core::model::settings::{self, COACH_FREEDOM};
use coach_core::model::{
    Change, Decision, Draft, EntityLink, Id, LibraryWorkout, Plan, PlanDay, PlanSession,
    PlannedSession, Profile, ProfileEntry, ProfileField, ProfileValue, Proposal, ProposalStatus,
    Record, Reversal, SessionStatus, Source, Standing, monday_of,
};
use coach_core::units::Watts;
use coach_store::{Entity, Reader, Writer};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::plan::{going, leaves_intervals_text};
use crate::reply::{Reply, Watch};
use crate::ride::{in_hand, would_touch, write_sparing};
use crate::rider::{ZoneRange, power_zone_ranges};
use crate::sync;
use crate::view::format::day;

use lines::{Before, before, describe};
pub use lines::{ChangeLine, FieldChange, WorkoutChange};

/// How many proposals that were decided on are shown.
const RECENT: usize = 20;
/// The targets that show what a new FTP would mean, in percent of it.
const EXAMPLES: [(&str, f64); 3] = [
    ("Endurance", 65.0),
    ("Sweet spot", 90.0),
    ("Threshold", 100.0),
];

/// What became of a proposal of the coach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposed {
    /// Which it is.
    pub id: Id<Proposal>,
    /// Pending, or accepted if the coach had the freedom for it.
    pub status: ProposalStatus,
}

/// The proposals.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProposalsState {
    /// Those the rider has not decided on, oldest first.
    pub pending: Arc<[ProposalCard]>,
    /// Those decided on lately, the latest first.
    pub recent: Arc<[ProposalCard]>,
}

impl ProposalsState {
    /// The proposal with this identifier, if it is among those shown.
    #[must_use]
    pub fn find(&self, id: Id<Proposal>) -> Option<&ProposalCard> {
        self.pending
            .iter()
            .chain(self.recent.iter())
            .find(|card| card.id == id)
    }
}

/// A proposal as it is put to the rider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalCard {
    /// Which.
    pub id: Id<Proposal>,
    /// Who makes it.
    pub source: Source,
    /// When it was made.
    pub made_at_unix_ms: i64,
    /// Each change in a line: "Maximum heart rate 198 → 201 bpm".
    pub changes: Vec<String>,
    /// The same with the day of each apart from its text.
    pub lines: Vec<ChangeLine>,
    /// What has fallen out of it while it waited, because a newer proposal has decided it:
    /// to be shown struck through. Accepting the proposal does nothing of it.
    pub fallen: Vec<FallenLine>,
    /// Why.
    pub reason: String,
    /// What it rests on.
    pub evidence: Vec<String>,
    /// What gave rise to it, such as a ride.
    pub about: Option<EntityLink>,
    /// What a new FTP would mean for some targets.
    pub examples: Vec<TargetExample>,
    /// The power zones as they would be with a new FTP, in the rows of
    /// [`RiderState::power_zones`](crate::rider::RiderState::power_zones); empty if it changes
    /// none.
    pub power_zones_after: Vec<ZoneRange>,
    /// What those are, which depends on what became of the proposal: "Zones if you apply it".
    /// None without any.
    pub power_zones_after_text: Option<String>,
    /// When it is no longer worth deciding on.
    pub expires_at_unix_ms: Option<i64>,
    /// Where it stands.
    pub status: ProposalStatus,
    /// That in a sentence: "Declined. Nothing changed."
    pub status_text: String,
    /// What is left to show of one he declined with words, in one line:
    /// "Declined · Not Saturday". None of any other.
    pub closed_text: Option<String>,
    /// What it is about, each once.
    pub topics: Vec<ProposalTopic>,
    /// The plans it concerns: those it makes, changes or removes, and those whose sessions
    /// or workouts it does.
    pub plans: Vec<Id<Plan>>,
    /// What the rider said to it.
    pub answer: String,
    /// Why the app closed it before the rider answered, such as "replaced by a newer
    /// proposal". Its status is then expired.
    pub closed_because: Option<String>,
    /// When it was decided on.
    pub decided_at_unix_ms: Option<i64>,
    /// The coach had the freedom for it, so it was carried out without asking: "the coach
    /// moved", and not "you accepted".
    pub applied_without_asking: bool,
    /// Whether it can be taken back: it was carried out, nobody has taken it back, and what
    /// it changed is as it left it.
    pub can_undo: bool,
    /// Why it cannot be, though it was carried out: what of it has changed since.
    pub cannot_undo: Option<String>,
    /// What to know before accepting it: that it would add something in the past, or that
    /// an earlier proposal gave way to it, with everything else that one said.
    pub warnings: Vec<String>,
    /// When it was taken back. It still counts as accepted.
    pub undone_at_unix_ms: Option<i64>,
    /// When it was made.
    pub made_unix_ms: i64,
    /// That in words: "Tue 22 Dec, 18:41".
    pub made_text: String,
    /// When it is no longer worth deciding on.
    pub expires_unix_ms: Option<i64>,
    /// That in words.
    pub expires_text: Option<String>,
    /// When it was decided on.
    pub decided_unix_ms: Option<i64>,
    /// That in words.
    pub decided_text: Option<String>,
    /// When it was taken back.
    pub undone_unix_ms: Option<i64>,
    /// That in words.
    pub undone_text: Option<String>,
    /// What gave rise to it, in a word; none if nothing did.
    pub about_kind: Option<AboutKind>,
    /// Which one of them.
    pub about_id: Option<String>,
    /// What can be done with it: answer it, or take it back.
    pub offers: Vec<Offer>,
}

/// What a proposal can come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AboutKind {
    /// A ride.
    Ride,
    /// A planned session.
    Session,
    /// A plan.
    Plan,
    /// A session of a plan.
    PlanSession,
    /// A workout of the library.
    Workout,
    /// An imported route.
    Course,
    /// Another proposal.
    Proposal,
    /// A conversation with the coach.
    Conversation,
}

/// A change that has fallen out of a proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FallenLine {
    /// Where it stood among all the lines at first, from 0: it goes back there when the
    /// lines and these are shown together.
    pub place: u32,
    /// What it said.
    pub line: ChangeLine,
    /// Why it is gone: "Replaced by a newer proposal".
    pub because_text: String,
}

/// What a proposal is about: where in the app it belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalTopic {
    /// The rider's figures.
    Rider,
    /// The settings.
    Settings,
    /// Sessions of the calendar.
    Calendar,
    /// Workouts of the library.
    Library,
    /// A plan.
    Plan,
}

impl ProposalTopic {
    fn of(change: &Change) -> Self {
        match change {
            Change::SetProfile(_) => Self::Rider,
            Change::SetSetting(_) => Self::Settings,
            Change::CreateSession(_)
            | Change::ReplaceSession { .. }
            | Change::MoveSession { .. }
            | Change::LinkRide { .. }
            | Change::RemoveSession { .. } => Self::Calendar,
            Change::CreateWorkout(_)
            | Change::ReplaceWorkout { .. }
            | Change::RemoveWorkout { .. } => Self::Library,
            Change::CreatePlan { .. }
            | Change::ReplacePlan { .. }
            | Change::RewritePlan { .. }
            | Change::RemovePlan { .. }
            | Change::FollowPlan { .. }
            | Change::StopPlan { .. }
            | Change::DuplicatePlan { .. }
            | Change::AddPlanSession(_)
            | Change::ChangePlanSession { .. }
            | Change::RemovePlanSession { .. } => Self::Plan,
        }
    }
}

/// A target now and after a change of the FTP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetExample {
    /// What kind of riding: "Sweet spot, 90 %".
    pub name: String,
    /// In watts now.
    pub now_w: i16,
    /// That in words: "171 W".
    pub now_text: String,
    /// In watts with the new FTP.
    pub then_w: i16,
    /// That in words.
    pub then_text: String,
}

/// Why an answer cannot be given now, or an undoing done, by proposal: a ride is on
/// whose session it [would touch](would_touch).
pub(crate) type Held = BTreeMap<Id<Proposal>, &'static str>;

/// The proposals that are held back by the ride that is in hand.
pub(crate) fn held_back(core: &Core) -> Result<Held> {
    if in_hand(core).is_empty() {
        return Ok(Held::new());
    }
    Ok(core.store.rehearse(|writer| {
        let mut held = Held::new();
        for record in writer.all::<Proposal>()? {
            let id = record.id;
            let why = match record.data.status {
                ProposalStatus::Pending => would_touch(core, writer, |w| w.accept(id, ""))?,
                ProposalStatus::Accepted => would_touch(core, writer, |w| w.undo(id))?,
                ProposalStatus::Declined | ProposalStatus::Expired => None,
            };
            held.extend(why.map(|why| (id, why)));
        }
        Ok(held)
    })?)
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>, held: &Held) -> Result<ProposalsState> {
    let rider = core.rider(reader)?;
    let all = reader.all::<Proposal>()?;
    let card = |record: &Record<Proposal>| {
        let mut card = card(core, record, &rider, reader, held.get(&record.id).copied());
        if record.data.status == ProposalStatus::Pending {
            card.warnings
                .extend(replaced_by(record, &all).filter_map(|earlier| {
                    let said = self::card(core, earlier, &rider, reader, None).changes;
                    lost_with(earlier, &said, record)
                }));
        }
        card
    };
    let (pending, mut decided): (Vec<_>, Vec<_>) = all
        .iter()
        .partition(|proposal| proposal.data.status == ProposalStatus::Pending);
    decided.sort_by_key(|proposal| proposal.data.decision.as_ref().map(|decision| decision.at));
    Ok(ProposalsState {
        pending: pending.into_iter().map(card).collect(),
        recent: decided.into_iter().rev().take(RECENT).map(card).collect(),
    })
}

pub(crate) fn card(
    core: &Core,
    record: &Record<Proposal>,
    rider: &Rider,
    reader: &Reader<'_>,
    held: Option<&'static str>,
) -> ProposalCard {
    let profile = &rider.profile;
    let Proposal {
        draft,
        fallen,
        status,
        decision,
    } = &record.data;
    let before = Before {
        core,
        rider,
        reversal: decision.as_ref().map_or(&[], |decision| &decision.reversal),
        reader,
    };
    let lines: Vec<ChangeLine> = draft
        .changes
        .iter()
        .map(|change| describe(change, profile, &before))
        .collect();
    let fallen = fallen.iter().map(|fallen| FallenLine {
        place: fallen.place,
        line: describe(&fallen.change, profile, &before),
        because_text: plain::capitalised(&fallen.because),
    });
    // None if there is nothing to take back, or it was.
    let obstacle = decision
        .as_ref()
        .filter(|d| !d.reversal.is_empty() && d.undone_at.is_none())
        .map(|d| obstacle(d, &draft.changes, reader).or_else(|| held.map(str::to_owned)));
    let mut topics: Vec<ProposalTopic> = Vec::new();
    for topic in draft.changes.iter().map(ProposalTopic::of) {
        if !topics.contains(&topic) {
            topics.push(topic);
        }
    }
    let created = decision.as_ref().map_or(&[][..], |d| &d.created);
    let plans = before.plans(&draft.changes, created);
    // Why it cannot be applied while a ride is on.
    let ridden = (*status == ProposalStatus::Pending)
        .then(|| held.map(str::to_owned))
        .flatten();
    let offers = match (status, &obstacle) {
        (ProposalStatus::Pending, _) => vec![
            Offer {
                refused_text: ridden.clone(),
                ..Offer::new(Action::Accept, "Apply", Command::Accept { id: record.id })
            },
            Offer::new(
                Action::Decline,
                "Decline",
                Command::Decline {
                    id: record.id,
                    note: String::new(),
                },
            ),
        ],
        (_, Some(obstacle)) => vec![
            Offer::new(Action::Undo, "Undo", Command::Undo { id: record.id })
                .unless(obstacle.clone()),
        ],
        (_, None) => Vec::new(),
    };
    let made_unix_ms = record.created_at.as_millisecond();
    let expires_unix_ms = draft.expires_at.map(|at| at.as_millisecond());
    let decided_unix_ms = decision.as_ref().map(|d| d.at.as_millisecond());
    let undone_at = decision.as_ref().and_then(|decision| decision.undone_at);
    let undone_unix_ms = undone_at.map(|at| at.as_millisecond());
    let in_words = |at: Option<i64>| at.map(|at| core.moment_text(at));
    let (about_kind, about_id) = draft.about.map(about).unzip();
    let power_zones_after = zones_after(&draft.changes, profile);
    ProposalCard {
        made_unix_ms,
        made_text: core.moment_text(made_unix_ms),
        expires_unix_ms,
        expires_text: in_words(expires_unix_ms),
        decided_unix_ms,
        decided_text: in_words(decided_unix_ms),
        undone_unix_ms,
        undone_text: in_words(undone_unix_ms),
        about_kind,
        about_id,
        offers,
        id: record.id,
        source: record.source,
        made_at_unix_ms: record.created_at.as_millisecond(),
        changes: lines.iter().map(ChangeLine::whole).collect(),
        lines,
        fallen: fallen.collect(),
        reason: draft.reason.clone(),
        evidence: draft.evidence.clone(),
        about: draft.about,
        power_zones_after_text: (!power_zones_after.is_empty()).then(|| {
            let is_in_force = *status == ProposalStatus::Accepted && undone_at.is_none();
            match status {
                ProposalStatus::Pending => "Zones if you apply it",
                _ if is_in_force => "Zones with the new FTP",
                _ => "Zones it would have given",
            }
            .to_owned()
        }),
        power_zones_after,
        examples: draft
            .changes
            .iter()
            .flat_map(|change| examples(change, profile, before.reversal))
            .collect(),
        expires_at_unix_ms: draft.expires_at.map(|at| at.as_millisecond()),
        status: *status,
        status_text: status_text(*status, decision.as_ref()),
        closed_text: closed_text(*status, decision.as_ref()),
        topics,
        plans,
        answer: decision
            .as_ref()
            .map(|decision| decision.note.clone())
            .unwrap_or_default(),
        closed_because: decision
            .as_ref()
            .map(|decision| decision.closed_because.clone())
            .filter(|because| !because.is_empty()),
        decided_at_unix_ms: decision.as_ref().map(|d| d.at.as_millisecond()),
        applied_without_asking: decision
            .as_ref()
            .is_some_and(|decision| decision.without_asking),
        can_undo: obstacle == Some(None),
        cannot_undo: obstacle.flatten(),
        warnings: if *status == ProposalStatus::Pending {
            let going = going_by(reader, &draft.changes).unwrap_or(0);
            let there = leaves_intervals_text(core, going).map(str::to_owned);
            warnings(&draft.changes, rider.today)
                .into_iter()
                .chain(there)
                .chain(ridden)
                .collect()
        } else {
            Vec::new()
        },
        undone_at_unix_ms: decision
            .as_ref()
            .and_then(|d| Some(d.undone_at?.as_millisecond())),
    }
}

fn about(link: EntityLink) -> (AboutKind, String) {
    match link {
        EntityLink::Ride(id) => (AboutKind::Ride, id.to_string()),
        EntityLink::Session(id) => (AboutKind::Session, id.to_string()),
        EntityLink::Plan(id) => (AboutKind::Plan, id.to_string()),
        EntityLink::Workout(id) => (AboutKind::Workout, id.to_string()),
        EntityLink::Course(id) => (AboutKind::Course, id.to_string()),
        EntityLink::PlanSession(id) => (AboutKind::PlanSession, id.to_string()),
        EntityLink::Proposal(id) => (AboutKind::Proposal, id.to_string()),
        EntityLink::Conversation(id) => (AboutKind::Conversation, id.to_string()),
    }
}

/// Where a proposal stands, in a sentence.
fn status_text(status: ProposalStatus, decision: Option<&Decision>) -> String {
    let is_undone = decision.is_some_and(|decision| decision.undone_at.is_some());
    let was_free = decision.is_some_and(|decision| decision.without_asking);
    let because = decision.map_or("", |decision| &*decision.closed_because);
    match status {
        ProposalStatus::Pending => "Waits for your answer.".to_owned(),
        ProposalStatus::Accepted if is_undone => "Undone.".to_owned(),
        ProposalStatus::Accepted if was_free => "Done by your coach.".to_owned(),
        ProposalStatus::Accepted => "Applied.".to_owned(),
        ProposalStatus::Declined => "Declined.".to_owned(),
        ProposalStatus::Expired if because.is_empty() => "Expired.".to_owned(),
        ProposalStatus::Expired => format!("Closed: {because}. Nothing changed."),
    }
}

/// The one line that stands for a proposal declined with words.
fn closed_text(status: ProposalStatus, decision: Option<&Decision>) -> Option<String> {
    let words: Vec<&str> = decision?.note.split_whitespace().collect();
    (status == ProposalStatus::Declined && !words.is_empty())
        .then(|| format!("Declined · {}", words.join(" ")))
}

/// The zones that would follow from a new FTP; empty if none is among the changes.
fn zones_after(changes: &[Change], profile: &Profile) -> Vec<ZoneRange> {
    let new_ftp = changes.iter().find_map(|change| match change {
        Change::SetProfile(entry) => {
            let field = entry.value.field();
            matches!(field, ProfileField::Ftp | ProfileField::IndoorFtp).then_some(entry)
        }
        _ => None,
    });
    let Some(entry) = new_ftp else {
        return Vec::new();
    };
    let mut rider = profile.on(entry.from);
    rider.set(entry.value.clone());
    let ftp = rider.ftp_indoors();
    ftp.map(|ftp| power_zone_ranges(&rider.power_zones, ftp))
        .unwrap_or_default()
}

fn examples(change: &Change, profile: &Profile, reversal: &[Reversal]) -> Vec<TargetExample> {
    let Change::SetProfile(entry) = change else {
        return Vec::new();
    };
    let watts = |value: &ProfileValue| match value {
        ProfileValue::Ftp(watts) | ProfileValue::IndoorFtp(Some(watts)) => Some(f64::from(*watts)),
        _ => None,
    };
    let now = before(profile, entry, reversal).as_ref().and_then(watts);
    let Some((now, then)) = now.zip(watts(&entry.value)) else {
        return Vec::new();
    };
    EXAMPLES
        .into_iter()
        .map(|(name, percent)| {
            let of = |ftp: f64| Watts::rounded(ftp * percent / 100.0).0;
            TargetExample {
                name: format!("{name}, {percent} %"),
                now_w: of(now),
                now_text: format!("{} W", of(now)),
                then_w: of(then),
                then_text: format!("{} W", of(then)),
            }
        })
        .collect()
}

/// What keeps a proposal that was carried out from being taken back, as the store would
/// say it when it is tried ([`Writer::undo`]); none if nothing does.
fn obstacle(decision: &Decision, changes: &[Change], reader: &Reader<'_>) -> Option<String> {
    fn revision<T: Entity>(reader: &Reader<'_>, id: &str) -> Option<u32> {
        let found = reader.find::<T>(id.parse().ok()?).ok()??;
        Some(found.revision)
    }
    let reversal = &*decision.reversal;
    if let Ok(Some(why)) = reader.plan_undo_obstacle(reversal, decision.at) {
        return Some(format!("{}.", plain::capitalised(why)));
    }
    // Of what was changed several times, how it was left counts.
    let mut seen: Vec<&str> = Vec::new();
    for step in reversal.iter().rev() {
        let (key, is_as_left) = match step {
            Reversal::Thing {
                kind, id, after, ..
            } => {
                let now = match &**kind {
                    ProfileEntry::TABLE => revision::<ProfileEntry>(reader, id),
                    PlannedSession::TABLE => revision::<PlannedSession>(reader, id),
                    PlanSession::TABLE => revision::<PlanSession>(reader, id),
                    LibraryWorkout::TABLE => revision::<LibraryWorkout>(reader, id),
                    Plan::TABLE => revision::<Plan>(reader, id),
                    _ => return Some(SINCE.to_owned()),
                };
                (id, now == *after)
            }
            Reversal::Setting { key, after, .. } => {
                let settings = reader.settings().unwrap_or_default();
                let now = settings.into_iter().find(|state| state.spec.key == *key);
                (key, now.is_some_and(|now| now.value == *after))
            }
        };
        if seen.contains(&&**key) {
            continue;
        }
        seen.push(key);
        if !is_as_left {
            return Some(SINCE.to_owned());
        }
    }
    let is_new_plan = changes.iter().any(|change| {
        matches!(
            change,
            Change::CreatePlan { .. } | Change::DuplicatePlan { .. }
        )
    });
    if is_new_plan && has_grown(reversal, reader) {
        return Some("Sessions or workouts have been added to its plan since.".to_owned());
    }
    None
}

const SINCE: &str = "Changed again since.";

/// Whether a plan that a proposal made has sessions or workouts by now that it did not
/// make.
fn has_grown(reversal: &[Reversal], reader: &Reader<'_>) -> bool {
    let made = |id: &str| {
        reversal
            .iter()
            .any(|step| matches!(step, Reversal::Thing { id: made, .. } if made == id))
    };
    let plans = reversal.iter().filter_map(|step| match step {
        Reversal::Thing { kind, id, .. } if kind == Plan::TABLE => id.parse::<Id<Plan>>().ok(),
        _ => None,
    });
    // A plan that was there before is not one the proposal made.
    let is_new = |plan: &Id<Plan>| {
        let id = plan.to_string();
        reversal.iter().any(
            |step| matches!(step, Reversal::Thing { id: made, before: None, .. } if *made == id),
        )
    };
    plans.filter(is_new).any(|plan| {
        let sessions = reader.sessions_of(plan).unwrap_or_default();
        let of_the_plan = reader.plan_sessions_of(plan).unwrap_or_default();
        let workouts = reader.workouts_of(plan).unwrap_or_default();
        sessions
            .iter()
            .any(|session| !made(&session.id.to_string()))
            || of_the_plan
                .iter()
                .any(|session| !made(&session.id.to_string()))
            || workouts
                .iter()
                .any(|workout| !made(&workout.id.to_string()))
    })
}

/// What to know before accepting: sessions that would be put on a day that is over, as
/// with a proposal that has waited for long.
fn warnings(changes: &[Change], today: Date) -> Vec<String> {
    let past = |title: &str, date: Date| {
        (date < today).then(|| format!("{title} would fall on {}, which is past.", day(date)))
    };
    let from_before = |starts: Option<Date>| {
        let starts = starts.filter(|starts| *starts < monday_of(today))?;
        Some(format!(
            "The plan would start on {}: past days are skipped.",
            day(starts)
        ))
    };
    changes
        .iter()
        .filter_map(|change| match change {
            Change::CreateSession(session) | Change::ReplaceSession { session, .. } => {
                past(&session.title, session.date)
            }
            Change::MoveSession { to, .. } => past("A session", *to),
            Change::CreatePlan { follow, .. } | Change::RewritePlan { follow, .. } => {
                from_before(follow.and_then(|f| f.starts))
            }
            Change::FollowPlan { follow, .. } => from_before(follow.starts),
            _ => None,
        })
        .collect()
}

/// How many entries of a plan on the calendar carrying the changes out would take off, as
/// far as their kinds tell: those of a plan that is stopped, removed or rewritten, and of
/// a session that is taken off the calendar, taken out of its plan or moved into a week
/// that is left out.
fn going_by(reader: &Reader<'_>, changes: &[Change]) -> Result<usize> {
    let is_open = |row: &Record<PlannedSession>| row.data.status != SessionStatus::Done;
    // The entry that stands for a session of a plan, if it is not done.
    let of_session = |id: Id<PlanSession>| -> Result<bool> {
        let Some(session) = reader.find(id)? else {
            return Ok(false);
        };
        let entries = reader.entries_by_session(session.data.plan)?;
        Ok(entries.get(&id).is_some_and(is_open))
    };
    let mut count = 0;
    for change in changes {
        count += match change {
            Change::StopPlan { id, .. }
            | Change::RemovePlan { id, .. }
            | Change::RewritePlan { id, .. } => match reader.find(*id)? {
                Some(_) => going(reader, *id)?,
                None => 0,
            },
            Change::RemoveSession { id, .. } => {
                usize::from(reader.find(*id)?.is_some_and(|row| is_open(&row)))
            }
            Change::RemovePlanSession { id, .. } => usize::from(of_session(*id)?),
            Change::ChangePlanSession { id, session, .. } => {
                let plan = reader.find(session.plan)?;
                let is_left_out = plan.is_some_and(|plan| {
                    matches!(plan.data.standing,
                        Standing::Followed { from_week, .. } if session.week < from_week)
                });
                usize::from(is_left_out && of_session(*id)?)
            }
            _ => 0,
        };
    }
    Ok(count)
}

/// Says what a draft would make a second time: an accepted proposal may have waited beside
/// another with the same in it, or be an old one.
fn made_before(reader: &Reader<'_>, draft: &Draft) -> Result<Option<String>> {
    let goes = |id: Id<Plan>| {
        let is_it =
            |change: &Change| matches!(change, Change::RemovePlan { id: gone, .. } if *gone == id);
        draft.changes.iter().any(is_it)
    };
    for change in &draft.changes {
        match change {
            Change::CreateSession(new) => {
                let is_twin = |known: &PlannedSession| {
                    let steps = |session: &PlannedSession| {
                        let planned = session.workout.as_ref();
                        planned.map(|planned| planned.workout.clone())
                    };
                    known.title == new.title && known.test == new.test && steps(known) == steps(new)
                };
                let there = reader.sessions_between(new.date, new.date)?;
                if there.iter().any(|known| is_twin(&known.data)) {
                    let when = day(new.date);
                    return Ok(Some(format!(
                        "{} is in the calendar on {when} already.",
                        new.title
                    )));
                }
            }
            Change::CreateWorkout(new) => {
                let there = reader.all::<LibraryWorkout>()?;
                let is_twin =
                    |known: &LibraryWorkout| known.workout == new.workout && known.plan == new.plan;
                if there.iter().any(|known| is_twin(&known.data)) {
                    let name = &new.workout.name;
                    return Ok(Some(format!(
                        "The workout {name} is in the library already."
                    )));
                }
            }
            Change::CreatePlan { plan: new, .. } => {
                let there = reader.all::<Plan>()?;
                let is_twin = |known: &Record<Plan>| {
                    let data = &known.data;
                    (&data.name, &data.goal) == (&new.name, &new.goal) && !goes(known.id)
                };
                if there.iter().any(is_twin) {
                    return Ok(Some(format!("The plan {} is there already.", new.name)));
                }
            }
            Change::AddPlanSession(new) => {
                let there = reader.plan_sessions_of(new.plan)?;
                if there.iter().any(|known| known.data == *new) {
                    let title = &new.title;
                    return Ok(Some(format!("{title} is in the plan there already.")));
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

/// Whether the coach may make a change without asking, with this much freedom. Figures and
/// settings are always asked about, and so is whatever deletes something, follows a plan
/// or stops one. Whatever else a proposal would cost the calendar is asked about too:
/// see [`Writer::takes_from_the_calendar`].
fn is_free(
    reader: &Reader<'_>,
    change: &Change,
    freedom: &str,
) -> std::result::Result<bool, coach_store::Error> {
    Ok(match change {
        Change::SetProfile(_)
        | Change::SetSetting(_)
        | Change::RemoveSession { .. }
        | Change::LinkRide { .. }
        | Change::RemoveWorkout { .. }
        | Change::RemovePlan { .. }
        | Change::RemovePlanSession { .. }
        | Change::FollowPlan { .. }
        | Change::StopPlan { .. }
        // Its sessions and workouts give way.
        | Change::RewritePlan { .. }
        | Change::CreatePlan {
            follow: Some(_), ..
        } => false,
        Change::CreateSession(_) | Change::ReplaceSession { .. } | Change::MoveSession { .. } => {
            matches!(freedom, "sessions" | "plan")
        }
        Change::CreateWorkout(_)
        | Change::ReplaceWorkout { .. }
        | Change::CreatePlan { follow: None, .. }
        | Change::DuplicatePlan { .. }
        | Change::AddPlanSession(_)
        | Change::ChangePlanSession { .. } => freedom == "plan",
        Change::ReplacePlan { id, plan, .. } => {
            let takes_goal = plan.goal.is_none()
                && reader
                    .find(*id)?
                    .is_some_and(|known| known.data.goal.is_some());
            freedom == "plan" && !takes_goal
        }
    })
}

/// What a change decides on. Two changes of the same cannot both hold.
#[derive(Debug, Clone, PartialEq)]
enum Subject<'a> {
    Figure(ProfileField),
    Setting(&'a str),
    Session(Id<PlannedSession>),
    Workout(Id<LibraryWorkout>),
    Plan(Id<Plan>),
    PlanSession(Id<PlanSession>),
    /// Whether a plan is followed.
    Following(Id<Plan>),
    Copy(Id<Plan>),
    /// The same thing made twice.
    NewSession(Date, &'a str),
    NewWorkout(&'a str),
    NewPlan(&'a str),
    NewPlanSession(Id<Plan>, u16, PlanDay, &'a str),
}

/// What a change leaves no room for beside it.
fn subject(change: &Change) -> Subject<'_> {
    match change {
        Change::SetProfile(entry) => Subject::Figure(entry.value.field()),
        Change::SetSetting(setting) => Subject::Setting(&setting.key),
        Change::ReplaceSession { id, .. }
        | Change::MoveSession { id, .. }
        | Change::LinkRide { id, .. }
        | Change::RemoveSession { id, .. } => Subject::Session(*id),
        Change::ReplaceWorkout { id, .. } | Change::RemoveWorkout { id, .. } => {
            Subject::Workout(*id)
        }
        Change::ReplacePlan { id, .. }
        | Change::RewritePlan { id, .. }
        | Change::RemovePlan { id, .. } => Subject::Plan(*id),
        Change::CreateSession(session) => Subject::NewSession(session.date, &session.title),
        Change::CreateWorkout(workout) => Subject::NewWorkout(&workout.workout.name),
        Change::CreatePlan { plan, .. } => Subject::NewPlan(&plan.name),
        Change::FollowPlan { id, .. } | Change::StopPlan { id, .. } => Subject::Following(*id),
        Change::DuplicatePlan { id, .. } => Subject::Copy(*id),
        Change::ChangePlanSession { id, .. } | Change::RemovePlanSession { id, .. } => {
            Subject::PlanSession(*id)
        }
        Change::AddPlanSession(session) => {
            Subject::NewPlanSession(session.plan, session.week, session.day, &session.title)
        }
    }
}

/// What a newer proposal of `source` decides of an earlier one of `before`. A figure of
/// the profile that waits for the rider is not decided by another source: both stand, and
/// he answers each (a measured one and the one at a service, say).
fn decided_by(newer: &Draft, source: Source, before: Source) -> Vec<Subject<'_>> {
    let mut subjects: Vec<_> = newer.changes.iter().map(subject).collect();
    if source != before {
        subjects.retain(|subject| !matches!(subject, Subject::Figure(_)));
    }
    subjects
}

/// Whether two proposals cannot both hold.
fn is_at_odds(newer: &Record<Proposal>, earlier: &Record<Proposal>) -> bool {
    let subjects = decided_by(&newer.data.draft, newer.source, earlier.source);
    let mut others = earlier.data.draft.changes.iter().map(subject);
    others.any(|other| subjects.contains(&other))
}

/// The proposals that gave way to this one: a closed one gave way to the first after it
/// that it could not hold beside. `all` in the order they were made.
fn replaced_by<'a>(
    record: &'a Record<Proposal>,
    all: &'a [Record<Proposal>],
) -> impl Iterator<Item = &'a Record<Proposal>> {
    all.iter().enumerate().filter_map(move |(at, earlier)| {
        let decision = earlier.data.decision.as_ref()?;
        let replaced = decision.closed_because == REPLACED;
        let mut later = all[at + 1..].iter();
        let by = later.find(|later| is_at_odds(later, earlier))?;
        (replaced && by.id == record.id).then_some(earlier)
    })
}

/// What an earlier proposal said besides what this one is about, and is gone with it;
/// none if it said nothing else.
fn lost_with(
    earlier: &Record<Proposal>,
    said: &[String],
    record: &Record<Proposal>,
) -> Option<String> {
    let subjects: Vec<_> = record.data.draft.changes.iter().map(subject).collect();
    let changes = earlier.data.draft.changes.iter();
    let lost: Vec<&str> = changes
        .zip(said)
        .filter(|(change, _)| !subjects.contains(&subject(change)))
        .map(|(_, text)| &**text)
        .collect();
    (!lost.is_empty()).then(|| {
        format!(
            "It takes the place of an earlier proposal, which also said: {}.",
            lost.join("; ")
        )
    })
}

/// Why a proposal gave way to another.
const REPLACED: &str = "replaced by a newer proposal";

/// Whether what is left of a proposal hangs on what would fall out of it. A plan is judged as
/// a whole. And where something is added and something else deleted, the one may be for the
/// other: a swap must not become a mere deletion.
fn hangs_together(fallen: &[&Change], rest: &[&Change]) -> bool {
    use Change::{
        AddPlanSession, CreatePlan, CreateSession, CreateWorkout, DuplicatePlan, FollowPlan,
        RemovePlan, RemovePlanSession, RemoveSession, RemoveWorkout, ReplacePlan, RewritePlan,
        StopPlan,
    };
    let any = |changes: &[&Change], is_it: fn(&Change) -> bool| changes.iter().any(|c| is_it(c));
    let is_of_a_plan = |change: &Change| {
        matches!(
            change,
            CreatePlan { .. }
                | ReplacePlan { .. }
                | RewritePlan { .. }
                | RemovePlan { .. }
                | FollowPlan { .. }
                | StopPlan { .. }
                | DuplicatePlan { .. }
        )
    };
    let adds = |change: &Change| {
        matches!(
            change,
            CreateSession(_) | CreateWorkout(_) | AddPlanSession(_)
        )
    };
    let deletes = |change: &Change| {
        matches!(
            change,
            RemoveSession { .. }
                | RemoveWorkout { .. }
                | RemovePlan { .. }
                | RemovePlanSession { .. }
        )
    };
    any(fallen, is_of_a_plan) || (any(fallen, adds) && any(rest, deletes))
}

/// Has an earlier proposal give way to a newer one: only what the newer one decides falls
/// out of it, and the rest stays open (the owner, 2026-12-24). It is closed if nothing is
/// left, if the rest hangs on what falls, or if the rest cannot be carried out any more.
fn give_way(
    writer: &mut Writer<'_>,
    newer: &Record<Proposal>,
    earlier: &Record<Proposal>,
) -> std::result::Result<(), coach_store::Error> {
    let subjects = decided_by(&newer.data.draft, newer.source, earlier.source);
    let changes = &earlier.data.draft.changes;
    let (fallen, rest): (Vec<_>, Vec<_>) = changes
        .iter()
        .enumerate()
        .partition(|(_, change)| subjects.contains(&subject(change)));
    let only = |of: &[(usize, _)]| of.iter().map(|(_, change)| *change).collect::<Vec<_>>();
    let places: Vec<usize> = fallen.iter().map(|(place, _)| *place).collect();
    let is_whole = rest.is_empty() || hangs_together(&only(&fallen), &only(&rest));
    if is_whole || writer.give_way(earlier.id, &places, REPLACED).is_err() {
        writer.close_proposal(earlier.id, REPLACED)?;
    }
    Ok(())
}

/// Makes a proposal, whoever it is from. Earlier ones that wait and cannot hold beside it,
/// those about the same session, figure, setting, workout or plan, and those that would
/// make the same, give way as far as they have to. What is lost with one that is closed is
/// told on the newer one.
pub(crate) fn put(
    writer: &mut Writer<'_>,
    source: Source,
    draft: Draft,
) -> std::result::Result<Record<Proposal>, coach_store::Error> {
    let made = writer.propose(source, draft)?;
    for earlier in writer.proposals(ProposalStatus::Pending)? {
        if earlier.id != made.id && is_at_odds(&made, &earlier) {
            give_way(writer, &made, &earlier)?;
        }
    }
    Ok(made)
}

/// Why nobody may even suggest this change, if so: a setting that is the rider's alone
/// ([`settings::RIDER_ALONE`]). A key that is no setting at all is for the check of the
/// draft to name.
fn refused_to_the_coach(change: &Change) -> Option<&'static str> {
    let Change::SetSetting(setting) = change else {
        return None;
    };
    let key = setting.key.as_str();
    if settings::find(key).is_none() || settings::coach_may_propose(key) {
        None
    } else if sync::is_of_account(key) {
        Some("Only you can change what is sent to intervals.icu.")
    } else {
        Some("Only you can change this setting, in Settings.")
    }
}

impl App {
    /// The proposals.
    #[must_use]
    pub fn proposals(&self) -> Watch<ProposalsState> {
        self.core().states.proposals.watch()
    }

    /// The rider says yes: the proposal is carried out, all of it or nothing.
    pub fn accept(&self, id: Id<Proposal>) -> Reply<()> {
        self.submit(move |core| {
            // It stays as it is, to be accepted when the ride is over.
            core.store.write(|writer| {
                if let Some(why) = would_touch(core, writer, |w| w.accept(id, ""))? {
                    return Ok(Err(AppError::NotNow(why)));
                }
                let draft = writer.get(id)?.data.draft;
                let twin = made_before(writer, &draft);
                Ok(match twin {
                    Ok(None) => writer.accept(id, "").map(|_| Ok(()))?,
                    Ok(Some(twin)) => Err(AppError::Conflict(twin)),
                    Err(error) => Err(error),
                })
            })?
        })
    }

    /// The rider says no, with a word for whoever made it or none.
    pub fn decline(&self, id: Id<Proposal>, note: impl Into<String>) -> Reply<()> {
        let note = note.into();
        self.submit(move |core| {
            core.store.write(|writer| writer.decline(id, note))?;
            Ok(())
        })
    }

    /// The coach's proposals that the rider declined with words which the coach has not
    /// been given.
    pub fn untold_answers(&self) -> Reply<Vec<Id<Proposal>>> {
        self.submit(|core| {
            let all = core.store.read(|reader| reader.all::<Proposal>())?;
            let is_untold = |record: &Record<Proposal>| {
                let decision = record.data.decision.as_ref();
                record.source == Source::Coach
                    && record.data.status == ProposalStatus::Declined
                    && decision.is_some_and(|d| !d.note.is_empty() && !d.told)
            };
            let untold = all.into_iter().filter(is_untold);
            Ok(untold.map(|record| record.id).collect())
        })
    }

    /// Notes that the coach has been given what the rider said to these.
    pub fn answers_were_told(&self, ids: Vec<Id<Proposal>>) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| {
                for id in ids {
                    writer.answer_was_told(id)?;
                }
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Takes back what an accepted proposal has changed, all of it or nothing. Refused,
    /// with the reason, if something of it has changed since.
    pub fn undo(&self, id: Id<Proposal>) -> Reply<()> {
        self.submit(move |core| {
            write_sparing(core, |writer| writer.undo(id))?;
            Ok(())
        })
    }

    /// The coach suggests something. It is carried out at once if the rider has
    /// given the coach the freedom for every change in it, and waits for his
    /// answer otherwise: the status says which. The proposal is kept either way. An
    /// earlier one that cannot hold beside it is closed.
    pub fn propose_as_coach(&self, draft: Draft) -> Reply<Proposed> {
        self.submit(move |core: &Arc<Core>| {
            if let Some(why) = draft.changes.iter().find_map(refused_to_the_coach) {
                return Err(AppError::Conflict(why.to_owned()));
            }
            if let Some(about) = &draft.about
                && !core.store.read(|reader| reader.exists(about))?
            {
                return Err(AppError::Invalid(
                    "What the proposal is about is not there: name a ride or session that is."
                        .to_owned(),
                ));
            }
            let twin = core
                .store
                .read(|reader| Ok(made_before(reader, &draft)))??;
            if let Some(twin) = twin {
                return Err(AppError::Conflict(twin));
            }
            let proposal = core.store.write(|writer| {
                let freedom = writer.setting(&COACH_FREEDOM)?;
                // In a look nobody is there: he only proposes, whatever the freedom.
                let mut asks = core.unattended.load(std::sync::atomic::Ordering::Relaxed);
                for change in &draft.changes {
                    asks |= !is_free(writer, change, &freedom)?;
                }
                let proposal = put(writer, Source::Coach, draft)?;
                // Freedom to change is none to take off the calendar.
                // Nor to touch what is being ridden.
                let is_held = would_touch(core, writer, |w| w.accept(proposal.id, ""))?.is_some();
                if asks || is_held || writer.takes_from_the_calendar(proposal.id)? {
                    Ok(proposal)
                } else {
                    writer.accept_without_asking(proposal.id)
                }
            })?;
            Ok(Proposed {
                id: proposal.id,
                status: proposal.data.status,
            })
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use coach_core::model::{ProfileEntry, ProfileValue};
    use coach_store::{DataDir, Store};
    use jiff::civil::date;

    use super::*;

    fn maximum(bpm: u16, reason: &str) -> Draft {
        Draft {
            changes: vec![Change::SetProfile(ProfileEntry {
                from: date(2026, 12, 25),
                value: ProfileValue::MaxHeartRate(bpm),
                note: reason.to_owned(),
            })],
            reason: reason.to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        }
    }

    /// The reasons of what waits, in the order it was made.
    fn waiting(store: &Store) -> Vec<String> {
        let all = store
            .read(|reader| reader.proposals(ProposalStatus::Pending))
            .unwrap();
        all.into_iter().map(|p| p.data.draft.reason).collect()
    }

    #[test]
    fn a_figure_that_waits_is_closed_by_its_own_source_alone() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(DataDir::at(folder.path())).unwrap();
        let make = |source, draft| {
            store.write(|writer| put(writer, source, draft)).unwrap();
        };
        make(Source::App, maximum(189, "measured"));
        make(Source::Sync, maximum(188, "there"));
        assert_eq!(waiting(&store), ["measured", "there"]);
        make(Source::Coach, maximum(190, "coach"));
        assert_eq!(waiting(&store), ["measured", "there", "coach"]);
        // Each takes the place of what its own source said before.
        make(Source::Sync, maximum(187, "there again"));
        assert_eq!(waiting(&store), ["measured", "coach", "there again"]);
        make(Source::App, maximum(191, "measured again"));
        assert_eq!(waiting(&store), ["coach", "there again", "measured again"]);
    }
}
