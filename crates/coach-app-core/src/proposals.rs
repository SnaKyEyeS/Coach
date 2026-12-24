//! Proposals that wait for the rider: what each would change, in words, and the
//! answers.

use std::sync::Arc;

use coach_core::model::settings::{COACH_FREEDOM, find};
use coach_core::model::{
    Change, Decision, Draft, EntityLink, Id, LibraryWorkout, Plan, PlannedSession, Profile,
    ProfileField, ProfileValue, Proposal, ProposalStatus, Record, Reversal, Source,
};
use coach_core::units::Watts;
use coach_store::{Entity, Reader, Writer};
use jiff::civil::Date;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::error::Result;
use crate::reply::{Reply, Watch};
use crate::rider::{field_name, value_text};
use crate::view::format::day;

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
    /// Why.
    pub reason: String,
    /// What it rests on.
    pub evidence: Vec<String>,
    /// What gave rise to it, such as a ride.
    pub about: Option<EntityLink>,
    /// What a new FTP would mean for some targets.
    pub examples: Vec<TargetExample>,
    /// When it is no longer worth deciding on.
    pub expires_at_unix_ms: Option<i64>,
    /// Where it stands.
    pub status: ProposalStatus,
    /// That in a sentence: "Declined. Nothing changed."
    pub status_text: String,
    /// What it is about, each once.
    pub topics: Vec<ProposalTopic>,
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
    /// Whether it may be taken back: it was carried out and nobody has taken it back.
    /// What it changed may have changed since, which only trying tells.
    pub can_undo: bool,
    /// When it was taken back. It still counts as accepted.
    pub undone_at_unix_ms: Option<i64>,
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
            | Change::RemoveSession { .. } => Self::Calendar,
            Change::CreateWorkout(_)
            | Change::ReplaceWorkout { .. }
            | Change::RemoveWorkout { .. } => Self::Library,
            Change::CreatePlan(_) | Change::ReplacePlan { .. } | Change::RemovePlan { .. } => {
                Self::Plan
            }
        }
    }
}

/// A change in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeLine {
    /// The day of the calendar it is about, as it was before the change, also when the
    /// change has been made; none if it is about something else.
    pub date: Option<Date>,
    /// That in words: "Fri 25 Dec".
    pub day: Option<String>,
    /// What changes: "Sweet spot 3 × 12 moves to Sat 26 Dec".
    pub text: String,
}

impl ChangeLine {
    fn new(date: Option<Date>, text: String) -> Self {
        Self {
            date,
            day: date.map(day),
            text,
        }
    }

    /// Both in one line.
    fn whole(&self) -> String {
        match &self.day {
            Some(day) => format!("{day}: {}", self.text),
            None => self.text.clone(),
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
    /// In watts with the new FTP.
    pub then_w: i16,
}

pub(crate) fn load(reader: &Reader<'_>) -> Result<ProposalsState> {
    let profile = reader.profile()?;
    let card = |record: &Record<Proposal>| card(record, &profile, reader);
    let all = reader.all::<Proposal>()?;
    let (pending, mut decided): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|proposal| proposal.data.status == ProposalStatus::Pending);
    decided.sort_by_key(|proposal| proposal.data.decision.as_ref().map(|decision| decision.at));
    Ok(ProposalsState {
        pending: pending.iter().map(card).collect(),
        recent: decided.iter().rev().take(RECENT).map(card).collect(),
    })
}

pub(crate) fn card(
    record: &Record<Proposal>,
    profile: &Profile,
    reader: &Reader<'_>,
) -> ProposalCard {
    let Proposal {
        draft,
        status,
        decision,
    } = &record.data;
    let before = Before {
        reversal: decision.as_ref().map_or(&[], |decision| &decision.reversal),
        reader,
    };
    let lines: Vec<ChangeLine> = draft
        .changes
        .iter()
        .map(|change| describe(change, profile, &before))
        .collect();
    let mut topics: Vec<ProposalTopic> = Vec::new();
    for topic in draft.changes.iter().map(ProposalTopic::of) {
        if !topics.contains(&topic) {
            topics.push(topic);
        }
    }
    ProposalCard {
        id: record.id,
        source: record.source,
        made_at_unix_ms: record.created_at.as_millisecond(),
        changes: lines.iter().map(ChangeLine::whole).collect(),
        lines,
        reason: draft.reason.clone(),
        evidence: draft.evidence.clone(),
        about: draft.about,
        examples: draft
            .changes
            .iter()
            .flat_map(|change| examples(change, profile))
            .collect(),
        expires_at_unix_ms: draft.expires_at.map(|at| at.as_millisecond()),
        status: *status,
        status_text: status_text(*status, decision.as_ref()),
        topics,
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
        can_undo: decision
            .as_ref()
            .is_some_and(|d| !d.reversal.is_empty() && d.undone_at.is_none()),
        undone_at_unix_ms: decision
            .as_ref()
            .and_then(|d| Some(d.undone_at?.as_millisecond())),
    }
}

/// Where a proposal stands, in a sentence.
fn status_text(status: ProposalStatus, decision: Option<&Decision>) -> String {
    let is_undone = decision.is_some_and(|decision| decision.undone_at.is_some());
    let was_free = decision.is_some_and(|decision| decision.without_asking);
    let because = decision.map_or("", |decision| &*decision.closed_because);
    match status {
        ProposalStatus::Pending => "Waits for your answer.".to_owned(),
        ProposalStatus::Accepted if is_undone => "Undone: it is as it was before.".to_owned(),
        ProposalStatus::Accepted if was_free => "Done by your coach.".to_owned(),
        ProposalStatus::Accepted => "Applied.".to_owned(),
        ProposalStatus::Declined => "Declined. Nothing changed.".to_owned(),
        ProposalStatus::Expired if because.is_empty() => "Expired. Nothing changed.".to_owned(),
        ProposalStatus::Expired => format!("Closed: {because}. Nothing changed."),
    }
}

/// The value the figure had when the proposal was made for it.
fn before(profile: &Profile, entry: &coach_core::model::ProfileEntry) -> Option<ProfileValue> {
    let field = entry.value.field();
    let earlier = profile
        .series(field)
        .take_while(|known| known.from <= entry.from)
        // Once accepted, its own value is the last.
        .filter(|known| *known != entry)
        .last();
    earlier.map(|known| known.value.clone())
}

fn examples(change: &Change, profile: &Profile) -> Vec<TargetExample> {
    let Change::SetProfile(entry) = change else {
        return Vec::new();
    };
    let watts = |value: &ProfileValue| match value {
        ProfileValue::Ftp(watts) | ProfileValue::IndoorFtp(Some(watts)) => Some(f64::from(*watts)),
        _ => None,
    };
    let now = before(profile, entry).as_ref().and_then(watts);
    let Some((now, then)) = now.zip(watts(&entry.value)) else {
        return Vec::new();
    };
    EXAMPLES
        .into_iter()
        .map(|(name, percent)| TargetExample {
            name: format!("{name}, {percent} %"),
            now_w: Watts::rounded(now * percent / 100.0).0,
            then_w: Watts::rounded(then * percent / 100.0).0,
        })
        .collect()
}

/// What a proposal acts on, as it was before it was carried out.
struct Before<'a> {
    /// What it has changed, with what was there; nothing if it was not carried out.
    reversal: &'a [Reversal],
    reader: &'a Reader<'a>,
}

impl Before<'_> {
    /// `None` if it is gone and nobody has kept it.
    fn find<T: Entity + DeserializeOwned>(&self, id: Id<T>) -> Option<T> {
        let key = id.to_string();
        let former = self.reversal.iter().find_map(|step| match step {
            // The first: a proposal may change the same thing twice.
            Reversal::Thing { id, before, .. } if *id == key => before.as_ref(),
            _ => None,
        });
        match former {
            Some(former) => serde_json::from_value(former.data.clone()).ok(),
            None => self.reader.find(id).ok().flatten().map(|found| found.data),
        }
    }
}

/// A change in words. What it acts on may be gone by now.
fn describe(change: &Change, profile: &Profile, things: &Before<'_>) -> ChangeLine {
    // What happens to a session, on the line of its day.
    let session = |id: Id<PlannedSession>, what: &str| {
        let session = things.find(id);
        let title = session
            .as_ref()
            .map_or("A session", |session| &session.title);
        ChangeLine::new(session.as_ref().map(|s| s.date), format!("{title} {what}"))
    };
    let text = match change {
        Change::SetProfile(entry) => {
            let field = entry.value.field();
            let old = before(profile, entry).map(|value| value_text(&value));
            let old = old
                .map(|(number, _)| format!("{number} → "))
                .unwrap_or_default();
            let (new, unit) = value_text(&entry.value);
            let mut text = format!("{} {old}{new}", field_name(field));
            if !unit.is_empty() {
                text += &format!(" {unit}");
            }
            text
        }
        Change::SetSetting(setting) => {
            let label = find(&setting.key).map_or(&*setting.key, |spec| spec.label);
            format!("Setting \"{label}\" becomes {}", setting.value)
        }
        Change::CreateSession(session) => {
            let text = format!("{} is added", session.title);
            return ChangeLine::new(Some(session.date), text);
        }
        Change::ReplaceSession {
            id, session: new, ..
        } => return session(*id, &format!("becomes {}, {}", new.title, day(new.date))),
        Change::MoveSession { id, to, .. } => {
            return session(*id, &format!("moves to {}", day(*to)));
        }
        Change::RemoveSession { id, .. } => return session(*id, "is removed"),
        Change::CreateWorkout(workout) => format!("New workout: {}", workout.workout.name),
        Change::ReplaceWorkout { workout, .. } => {
            format!("The workout {} is changed", workout.workout.name)
        }
        Change::RemoveWorkout { id, .. } => {
            let name = things.find(*id).map(|found| found.workout.name);
            let name = name.unwrap_or_else(|| "a workout".to_owned());
            format!("{name} is taken out of the library")
        }
        Change::CreatePlan(plan) => format!(
            "New plan: {}, {} sessions and {} workouts",
            plan.name,
            plan.sessions.len(),
            plan.workouts.len()
        ),
        Change::ReplacePlan { plan, .. } => format!("The plan {} is changed", plan.name),
        Change::RemovePlan { id, .. } => {
            let name = things.find(*id).map(|plan| plan.name);
            let name = name.unwrap_or_else(|| "a plan".to_owned());
            format!("The plan {name} is removed")
        }
    };
    ChangeLine::new(None, text)
}

/// How much a change needs of the coach's freedom.
fn is_free(change: &Change, freedom: &str) -> bool {
    match change {
        // Always asked: see the setting's own words.
        Change::SetProfile(_) | Change::SetSetting(_) => false,
        Change::CreateSession(_)
        | Change::ReplaceSession { .. }
        | Change::MoveSession { .. }
        | Change::RemoveSession { .. } => matches!(freedom, "sessions" | "plan"),
        Change::CreateWorkout(_)
        | Change::ReplaceWorkout { .. }
        | Change::RemoveWorkout { .. }
        | Change::CreatePlan(_)
        | Change::ReplacePlan { .. }
        | Change::RemovePlan { .. } => freedom == "plan",
    }
}

/// What a change decides on. Two changes of the same cannot both hold.
#[derive(Debug, Clone, PartialEq)]
enum Subject<'a> {
    Figure(ProfileField),
    Setting(&'a str),
    Session(Id<PlannedSession>),
    Workout(Id<LibraryWorkout>),
    Plan(Id<Plan>),
}

/// `None` for what adds something: it leaves room for everything else.
fn subject(change: &Change) -> Option<Subject<'_>> {
    match change {
        Change::SetProfile(entry) => Some(Subject::Figure(entry.value.field())),
        Change::SetSetting(setting) => Some(Subject::Setting(&setting.key)),
        Change::ReplaceSession { id, .. }
        | Change::MoveSession { id, .. }
        | Change::RemoveSession { id, .. } => Some(Subject::Session(*id)),
        Change::ReplaceWorkout { id, .. } | Change::RemoveWorkout { id, .. } => {
            Some(Subject::Workout(*id))
        }
        Change::ReplacePlan { id, .. } | Change::RemovePlan { id, .. } => Some(Subject::Plan(*id)),
        Change::CreateSession(_) | Change::CreateWorkout(_) | Change::CreatePlan(_) => None,
    }
}

/// Why a proposal gave way to another.
const REPLACED: &str = "replaced by a newer proposal";

/// Makes a proposal, whoever it is from. Earlier ones that wait and cannot hold beside it
/// are closed: those about the same session, figure, setting, workout or plan. The others
/// stay open.
pub(crate) fn put(
    writer: &mut Writer<'_>,
    source: Source,
    draft: Draft,
) -> std::result::Result<Record<Proposal>, coach_store::Error> {
    let made = writer.propose(source, draft)?;
    let subjects: Vec<_> = made.data.draft.changes.iter().filter_map(subject).collect();
    for earlier in writer.proposals(ProposalStatus::Pending)? {
        let mut theirs = earlier.data.draft.changes.iter().filter_map(subject);
        if earlier.id != made.id && theirs.any(|theirs| subjects.contains(&theirs)) {
            writer.close_proposal(earlier.id, REPLACED)?;
        }
    }
    Ok(made)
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
            core.store.write(|writer| writer.accept(id, ""))?;
            Ok(())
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

    /// Takes back what an accepted proposal has changed, all of it or nothing. Refused,
    /// with the reason, if something of it has changed since.
    pub fn undo(&self, id: Id<Proposal>) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| writer.undo(id))?;
            Ok(())
        })
    }

    /// The coach suggests something. It is carried out at once if the rider has
    /// given the coach the freedom for every change in it, and waits for his
    /// answer otherwise: the status says which. The proposal is kept either way. An
    /// earlier one that cannot hold beside it is closed.
    pub fn propose_as_coach(&self, draft: Draft) -> Reply<Proposed> {
        self.submit(move |core: &Arc<Core>| {
            let proposal = core.store.write(|writer| {
                let freedom = writer.setting(&COACH_FREEDOM)?;
                let is_free = draft.changes.iter().all(|change| is_free(change, &freedom));
                let proposal = put(writer, Source::Coach, draft)?;
                if is_free {
                    writer.accept_without_asking(proposal.id)
                } else {
                    Ok(proposal)
                }
            })?;
            Ok(Proposed {
                id: proposal.id,
                status: proposal.data.status,
            })
        })
    }
}
