//! Proposals that wait for the rider: what each would change, in words, and the
//! answers.

use std::sync::Arc;

use coach_core::model::settings::{COACH_FREEDOM, find};
use coach_core::model::{
    Change, Draft, EntityLink, Id, PlannedSession, Profile, ProfileField, ProfileValue, Proposal,
    ProposalStatus, Record, Source,
};
use coach_core::units::Watts;
use coach_store::{Reader, Writer};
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
    /// What the rider said to it.
    pub answer: String,
    /// When it was decided on.
    pub decided_at_unix_ms: Option<i64>,
    /// Whether it may be taken back: it was carried out and nobody has taken it back.
    /// What it changed may have changed since, which only trying tells.
    pub can_undo: bool,
    /// When it was taken back. It still counts as accepted.
    pub undone_at_unix_ms: Option<i64>,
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

fn card(record: &Record<Proposal>, profile: &Profile, reader: &Reader<'_>) -> ProposalCard {
    let Proposal {
        draft,
        status,
        decision,
    } = &record.data;
    ProposalCard {
        id: record.id,
        source: record.source,
        made_at_unix_ms: record.created_at.as_millisecond(),
        changes: draft
            .changes
            .iter()
            .map(|change| describe(change, profile, reader))
            .collect(),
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
        answer: decision
            .as_ref()
            .map(|decision| decision.note.clone())
            .unwrap_or_default(),
        decided_at_unix_ms: decision.as_ref().map(|d| d.at.as_millisecond()),
        can_undo: decision
            .as_ref()
            .is_some_and(|d| !d.reversal.is_empty() && d.undone_at.is_none()),
        undone_at_unix_ms: decision
            .as_ref()
            .and_then(|d| Some(d.undone_at?.as_millisecond())),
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

/// A change in words. What it acts on may be gone by now.
fn describe(change: &Change, profile: &Profile, reader: &Reader<'_>) -> String {
    let session = |id: Id<PlannedSession>| reader.find(id).ok().flatten().map(|r| r.data);
    let named = |id: Id<PlannedSession>| {
        session(id).map_or_else(
            || "A session".to_owned(),
            |s| format!("{}: {}", day(s.date), s.title),
        )
    };
    match change {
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
            format!("{}: {} is added", day(session.date), session.title)
        }
        Change::ReplaceSession { id, session, .. } => {
            format!(
                "{} becomes {}, {}",
                named(*id),
                session.title,
                day(session.date)
            )
        }
        Change::MoveSession { id, to, .. } => format!("{} moves to {}", named(*id), day(*to)),
        Change::RemoveSession { id, .. } => format!("{} is removed", named(*id)),
        Change::CreateWorkout(workout) => format!("New workout: {}", workout.workout.name),
        Change::ReplaceWorkout { workout, .. } => {
            format!("The workout {} is changed", workout.workout.name)
        }
        Change::RemoveWorkout { id, .. } => {
            let name = reader.find(*id).ok().flatten();
            let name = name.map_or_else(|| "a workout".to_owned(), |w| w.data.workout.name);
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
            let name = reader.find(*id).ok().flatten();
            let name = name.map_or_else(|| "a plan".to_owned(), |plan| plan.data.name);
            format!("The plan {name} is removed")
        }
    }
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

/// Puts a proposal of the app to the rider. What it said earlier about the same
/// figure, and was not answered, is out of date with it.
pub(crate) fn propose_measured(
    writer: &mut Writer<'_>,
    draft: Draft,
) -> std::result::Result<(), coach_store::Error> {
    let field: Option<ProfileField> = crate::measure::field_of(&draft);
    for earlier in writer.proposals(ProposalStatus::Pending)? {
        if earlier.source == Source::App && crate::measure::field_of(&earlier.data.draft) == field {
            writer.decline(earlier.id, "A later ride says otherwise.")?;
        }
    }
    writer.propose(Source::App, draft)?;
    Ok(())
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
    /// answer otherwise: the status says which. The proposal is kept either way.
    pub fn propose_as_coach(&self, draft: Draft) -> Reply<Proposed> {
        self.submit(move |core: &Arc<Core>| {
            let proposal = core.store.write(|writer| {
                let freedom = writer.setting(&COACH_FREEDOM)?;
                let is_free = draft.changes.iter().all(|change| is_free(change, &freedom));
                let proposal = writer.propose(Source::Coach, draft)?;
                if is_free {
                    writer.accept(proposal.id, "")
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
