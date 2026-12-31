//! Changes that somebody suggests and the rider decides on.

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::settings::{self, SettingValue};
use super::{
    EntityLink, Follow, Id, LINE, LibraryWorkout, NOTE, Plan, PlanFile, PlanSession,
    PlannedSession, ProfileEntry, Ride, Source,
};
use crate::problem::{Report, Validate};

/// Most changes in one proposal.
const MOST_CHANGES: usize = 200;

/// A change to what is stored.
///
/// A change to something that exists names the `revision` that was seen. If that
/// has changed since, the change does not apply any more. The store fills it in
/// when the change is proposed without it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Give a figure of the profile a value from a day on.
    SetProfile(ProfileEntry),
    /// Give a setting a value.
    SetSetting(SettingChange),
    /// Add a session to the calendar.
    CreateSession(PlannedSession),
    /// Put a session's content in place of what it is.
    ReplaceSession {
        /// Which.
        id: Id<PlannedSession>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// The new content.
        session: PlannedSession,
    },
    /// Put a session on another day.
    MoveSession {
        /// Which.
        id: Id<PlannedSession>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// The new day.
        to: Date,
    },
    /// Say that a ride was a planned session.
    LinkRide {
        /// Which session.
        id: Id<PlannedSession>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// Which ride.
        ride: Id<Ride>,
    },
    /// Take a session out of the calendar.
    RemoveSession {
        /// Which.
        id: Id<PlannedSession>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
    },
    /// Add a workout to the library.
    CreateWorkout(LibraryWorkout),
    /// Put a workout's content in place of what it is. Sessions keep the copy
    /// they have.
    ReplaceWorkout {
        /// Which.
        id: Id<LibraryWorkout>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// The new content.
        workout: LibraryWorkout,
    },
    /// Take a workout out of the library.
    RemoveWorkout {
        /// Which.
        id: Id<LibraryWorkout>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
    },
    /// Add a plan with its workouts and sessions, and follow it if that is said.
    CreatePlan {
        /// The plan.
        plan: PlanFile,
        /// How to follow it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        follow: Option<Follow>,
    },
    /// Change a plan's name, goal, length, phases or notes. Whether it is followed
    /// stays.
    ReplacePlan {
        /// Which.
        id: Id<Plan>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// The new content.
        plan: Plan,
    },
    /// Put the content of a plan file in the place of a plan's: it stays the same plan,
    /// followed or not. What was ridden stays; the rest gives way to what the file says.
    RewritePlan {
        /// Which.
        id: Id<Plan>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// The new content.
        plan: PlanFile,
        /// How to follow it, if it is not followed and is to be.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        follow: Option<Follow>,
    },
    /// Remove a plan with its workouts and the sessions that were not ridden.
    RemovePlan {
        /// Which.
        id: Id<Plan>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
    },
    /// Put a plan's sessions on the calendar.
    FollowPlan {
        /// Which.
        id: Id<Plan>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// From when.
        follow: Follow,
    },
    /// Take what was not ridden of a followed plan off the calendar.
    StopPlan {
        /// Which.
        id: Id<Plan>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
    },
    /// Make a copy of a plan with its workouts and sessions, not followed.
    DuplicatePlan {
        /// Which.
        id: Id<Plan>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// What to call the copy. Default: the name with "(copy)".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Add a session to a plan.
    AddPlanSession(PlanSession),
    /// Put a session of a plan's content in place of what it is, also on another week
    /// or day.
    ChangePlanSession {
        /// Which.
        id: Id<PlanSession>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// The new content. Its plan is the one it has.
        session: PlanSession,
    },
    /// Take a session out of a plan.
    RemovePlanSession {
        /// Which.
        id: Id<PlanSession>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
    },
}

impl Change {
    /// What it acts on, with the revision that was seen; `None` if it makes
    /// something new or sets a value.
    pub fn target_mut(&mut self) -> Option<(EntityLink, &mut Option<u32>)> {
        match self {
            Self::SetProfile(_)
            | Self::SetSetting(_)
            | Self::CreateSession(_)
            | Self::CreateWorkout(_)
            | Self::CreatePlan { .. }
            | Self::AddPlanSession(_) => None,
            Self::ReplaceSession { id, revision, .. }
            | Self::MoveSession { id, revision, .. }
            | Self::LinkRide { id, revision, .. }
            | Self::RemoveSession { id, revision } => Some((EntityLink::Session(*id), revision)),
            Self::ReplaceWorkout { id, revision, .. } | Self::RemoveWorkout { id, revision } => {
                Some((EntityLink::Workout(*id), revision))
            }
            Self::ReplacePlan { id, revision, .. }
            | Self::RewritePlan { id, revision, .. }
            | Self::RemovePlan { id, revision }
            | Self::FollowPlan { id, revision, .. }
            | Self::StopPlan { id, revision }
            | Self::DuplicatePlan { id, revision, .. } => Some((EntityLink::Plan(*id), revision)),
            Self::ChangePlanSession { id, revision, .. }
            | Self::RemovePlanSession { id, revision } => {
                Some((EntityLink::PlanSession(*id), revision))
            }
        }
    }
}

/// A setting and the value it is to have.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingChange {
    /// Its key.
    pub key: String,
    /// The value.
    pub value: SettingValue,
}

impl Validate for Change {
    fn check(&self, report: &mut Report) {
        match self {
            Self::SetProfile(entry) => {
                report.field("set_profile", |report| entry.check(report));
            }
            Self::SetSetting(change) => report.field("set_setting", |report| {
                if let Err(error) = settings::check(&change.key, &change.value) {
                    report.problem(error.to_string());
                }
            }),
            Self::CreateSession(session) => {
                report.field("create_session", |report| {
                    session.check(report);
                    report.ensure(session.slot.is_none(), "slot", "is given by following");
                });
            }
            Self::CreateWorkout(workout) => {
                report.field("create_workout", |report| workout.check(report));
            }
            Self::CreatePlan { plan, follow } => report.field("create_plan", |report| {
                check_file(report, plan, follow.as_ref());
            }),
            Self::RewritePlan { plan, follow, .. } => report.field("rewrite_plan", |report| {
                check_file(report, plan, follow.as_ref());
            }),
            Self::ReplaceSession { session, .. } => report.field("replace_session", |report| {
                report.field("session", |report| session.check(report));
            }),
            Self::ReplaceWorkout { workout, .. } => report.field("replace_workout", |report| {
                report.field("workout", |report| workout.check(report));
            }),
            Self::ReplacePlan { plan, .. } => report.field("replace_plan", |report| {
                report.field("plan", |report| plan.check(report));
            }),
            Self::FollowPlan { follow, .. } => report.field("follow_plan", |report| {
                report.field("follow", |report| follow.check(report));
            }),
            Self::DuplicatePlan { name, .. } => {
                if let Some(name) = name {
                    report.field("duplicate_plan", |report| report.title("name", name, LINE));
                }
            }
            Self::AddPlanSession(session) => {
                report.field("add_plan_session", |report| session.check(report));
            }
            Self::ChangePlanSession { session, .. } => {
                report.field("change_plan_session", |report| {
                    report.field("session", |report| session.check(report));
                });
            }
            Self::MoveSession { .. }
            | Self::LinkRide { .. }
            | Self::RemoveSession { .. }
            | Self::RemoveWorkout { .. }
            | Self::RemovePlan { .. }
            | Self::StopPlan { .. }
            | Self::RemovePlanSession { .. } => {}
        }
    }
}

/// Checks a plan that comes whole, with how it is to be followed.
fn check_file(report: &mut Report, plan: &PlanFile, follow: Option<&Follow>) {
    report.field("plan", |report| plan.check(report));
    let Some(follow) = follow else {
        return;
    };
    report.field("follow", |report| {
        follow.check(report);
        report.ensure(
            follow.from_week.is_none_or(|week| week <= plan.weeks),
            "from_week",
            format!("is after the plan's {} weeks", plan.weeks),
        );
        let goal = plan.goal.as_ref().and_then(|goal| goal.date);
        report.ensure(
            !follow.ends_on_goal || goal.is_some(),
            "ends_on_goal",
            "the plan has no goal with a date",
        );
    });
}

/// What is suggested, before it is put to the rider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// The changes, made in this order, all or none.
    pub changes: Vec<Change>,
    /// Why.
    pub reason: String,
    /// What it rests on: "ramp test of 31 December: 205 W".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<String>,
    /// What gave rise to it, such as a ride.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<EntityLink>,
    /// When it is no longer worth deciding on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
}

impl Validate for Draft {
    fn check(&self, report: &mut Report) {
        report.ensure(
            (1..=MOST_CHANGES).contains(&self.changes.len()),
            "changes",
            format!(
                "must be 1 to {MOST_CHANGES} changes, not {}",
                self.changes.len()
            ),
        );
        report.field("changes", |report| {
            for (index, change) in self.changes.iter().enumerate() {
                report.item(index, |report| change.check(report));
            }
        });
        report.title("reason", &self.reason, NOTE);
        report.field("evidence", |report| {
            for (index, evidence) in self.evidence.iter().enumerate() {
                report.item(index, |report| {
                    if evidence.trim().is_empty() || evidence.chars().count() > LINE {
                        report.problem(format!("must have 1 to {LINE} characters"));
                    }
                });
            }
        });
    }
}

/// Where a proposal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    /// The rider has not decided.
    Pending,
    /// The rider said yes, and it was carried out. It stays so if it is taken back
    /// later: see [`Decision::undone_at`].
    Accepted,
    /// The rider said no.
    Declined,
    /// Nobody decided while it could be decided on: its time has passed, or it was
    /// closed ([`Decision::closed_because`]).
    Expired,
}

/// What it takes to take back one thing that carrying a proposal out has changed.
/// The store writes and reads it; nobody else has to know what is in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Reversal {
    /// A stored thing was made, changed or deleted.
    Thing {
        /// Its kind, as the store calls it.
        kind: String,
        /// Its identifier.
        id: String,
        /// As it was before; none if it was made.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Former>,
        /// The revision it was left at; none if it was deleted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<u32>,
    },
    /// A setting was given a value.
    Setting {
        /// Its key.
        key: String,
        /// The value it had; none if it had its default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<SettingValue>,
        /// The value it was given.
        after: SettingValue,
    },
}

/// A stored thing as it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Former {
    /// Who made it.
    pub source: Source,
    /// When it was made.
    pub created_at: Timestamp,
    /// Its revision then.
    pub revision: u32,
    /// Its content.
    pub data: serde_json::Value,
}

/// The end of a proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// When.
    pub at: Timestamp,
    /// What the rider said to it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Whether the coach has been given those words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub told: bool,
    /// Why the app closed it before the rider decided: "replaced by a newer proposal".
    /// Empty if he decided or its time has passed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub closed_because: String,
    /// Whether it was carried out without asking, in the freedom the rider had given.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_asking: bool,
    /// What was made by carrying it out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub created: Vec<EntityLink>,
    /// How to take it back, in the order it was done. Empty for one that was not
    /// carried out, or before this was kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reversal: Vec<Reversal>,
    /// When it was taken back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_at: Option<Timestamp>,
}

/// A change that has fallen out of a proposal before the rider answered it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fallen {
    /// Where it stood among the changes when the proposal was made, from 0.
    pub place: u32,
    /// The change.
    pub change: Change,
    /// Why: "replaced by a newer proposal".
    pub because: String,
}

/// A suggestion to the rider, by the coach or by the app: who made it is the
/// record's [`Source`](super::Source).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    /// What is suggested. What has fallen out of it is not in it any more.
    pub draft: Draft,
    /// What a newer proposal has decided instead, while this one waited: it is shown, and
    /// not carried out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallen: Vec<Fallen>,
    /// Where it stands.
    pub status: ProposalStatus,
    /// How it ended, unless it is pending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
}

impl From<Draft> for Proposal {
    fn from(draft: Draft) -> Self {
        Self {
            draft,
            fallen: Vec::new(),
            status: ProposalStatus::Pending,
            decision: None,
        }
    }
}

impl Validate for Proposal {
    fn check(&self, report: &mut Report) {
        report.field("draft", |report| self.draft.check(report));
        report.ensure(
            self.decision.is_none() == (self.status == ProposalStatus::Pending),
            "decision",
            "must be there unless the proposal is pending",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::from_json;

    #[test]
    fn changes_are_written_by_name() -> Result<(), Box<dyn core::error::Error>> {
        let json = r#"{
            "changes": [
                {"set_profile": {"from": "2026-12-31", "value": {"ftp_w": 205}}},
                {"move_session": {"id": "019b472d-6280-7f04-84bb-a4ed8541eb11", "to": "2026-12-27"}},
                {"remove_plan": {"id": "019b472d-6280-7f04-84bb-a4ed8541eb11", "revision": 3}}
            ],
            "reason": "The test says so."
        }"#;
        let mut draft: Draft = from_json(json)?;
        assert_eq!(draft.changes.len(), 3);
        let targets: Vec<_> = draft
            .changes
            .iter_mut()
            .map(|change| {
                change
                    .target_mut()
                    .map(|(link, revision)| (link, *revision))
            })
            .collect();
        let uuid = "019b472d-6280-7f04-84bb-a4ed8541eb11";
        assert_eq!(
            targets,
            [
                None,
                Some((EntityLink::Session(uuid.parse()?), None)),
                Some((EntityLink::Plan(uuid.parse()?), Some(3)))
            ]
        );
        Ok(())
    }

    #[test]
    fn the_changes_of_plans_are_written_by_name_and_checked()
    -> Result<(), Box<dyn core::error::Error>> {
        let id = "019b472d-6280-7f04-84bb-a4ed8541eb11";
        let session = format!(r#"{{"plan": "{id}", "week": 2, "day": "monday", "title": "Ride"}}"#);
        let json = format!(
            r#"{{"reason": "r", "changes": [
                {{"follow_plan": {{"id": "{id}", "follow": {{"starts": "2027-01-04"}}}}}},
                {{"stop_plan": {{"id": "{id}", "revision": 2}}}},
                {{"duplicate_plan": {{"id": "{id}", "name": "Again"}}}},
                {{"add_plan_session": {session}}},
                {{"change_plan_session": {{"id": "{id}", "session": {session}}}}},
                {{"remove_plan_session": {{"id": "{id}"}}}}
            ]}}"#
        );
        let mut draft: Draft = from_json(&json)?;
        let targets: Vec<_> = draft
            .changes
            .iter_mut()
            .map(|change| change.target_mut().map(|(link, _)| link))
            .collect();
        let plan = EntityLink::Plan(id.parse()?);
        let slot = EntityLink::PlanSession(id.parse()?);
        assert_eq!(
            targets,
            [
                Some(plan),
                Some(plan),
                Some(plan),
                None,
                Some(slot),
                Some(slot)
            ]
        );
        for (change, problem) in [
            (
                format!(r#"{{"follow_plan": {{"id": "{id}", "follow": {{}}}}}}"#),
                "changes[0].follow_plan.follow.starts: or `ends_on_goal` is needed",
            ),
            (
                format!(r#"{{"duplicate_plan": {{"id": "{id}", "name": " "}}}}"#),
                "changes[0].duplicate_plan.name: ",
            ),
            (
                format!(
                    r#"{{"add_plan_session": {{"plan": "{id}", "week": 0, "day": "monday", "title": "t"}}}}"#
                ),
                "changes[0].add_plan_session.week: ",
            ),
            (
                format!(
                    r#"{{"create_session": {{"date": "2027-01-04", "title": "t", "plan": "{id}", "slot": "{id}"}}}}"#
                ),
                "changes[0].create_session.slot: is given by following",
            ),
            (
                r#"{"create_plan": {"plan": {"name": "p", "weeks": 2},
                    "follow": {"ends_on_goal": true, "from_week": 3}}}"#
                    .to_owned(),
                "changes[0].create_plan.follow.from_week: is after the plan's 2 weeks; \
                 changes[0].create_plan.follow.ends_on_goal: the plan has no goal with a date",
            ),
        ] {
            let json = format!(r#"{{"changes": [{change}], "reason": "r"}}"#);
            let found = from_json::<Draft>(&json).map_err(|error| error.to_string());
            assert!(
                found
                    .as_ref()
                    .is_err_and(|found| found.starts_with(problem)),
                "{found:?} is not {problem}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_mistake_in_a_change_keeps_its_place() {
        for (change, problem) in [
            (
                r#"{"set_profile": {"from": "2026-12-31", "value": {"ftp_w": 20}}}"#,
                "changes[0].set_profile.value.ftp_w: must be from 50 to 600, not 20",
            ),
            (
                r#"{"set_profile": {"from": "2026-12-31", "value": {"ftp": 200}}}"#,
                "changes[0].set_profile.value: unknown variant `ftp`, expected one of `weight_kg`",
            ),
            (
                r#"{"move_session": {"id": "x", "to": "2026-12-31"}}"#,
                "changes[0].move_session.id: ",
            ),
            (
                r#"{"set_setting": {"key": "no.such", "value": 1}}"#,
                "changes[0].set_setting: there is no setting \"no.such\"",
            ),
        ] {
            let json = format!(r#"{{"changes": [{change}], "reason": "r"}}"#);
            let found = from_json::<Draft>(&json).map_err(|error| error.to_string());
            assert!(
                found
                    .as_ref()
                    .is_err_and(|found| found.starts_with(problem)),
                "{found:?} is not {problem}"
            );
        }
    }
}
