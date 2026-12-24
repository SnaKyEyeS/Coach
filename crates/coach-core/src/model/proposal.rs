//! Changes that somebody suggests and the rider decides on.

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::settings::{self, SettingValue};
use super::{
    EntityLink, Id, LINE, LibraryWorkout, NOTE, Plan, PlanFile, PlannedSession, ProfileEntry,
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
    /// Add a plan with its workouts and sessions.
    CreatePlan(PlanFile),
    /// Change a plan's name, goal, phases or notes.
    ReplacePlan {
        /// Which.
        id: Id<Plan>,
        /// The revision that was seen (see [`Change`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u32>,
        /// The new content.
        plan: Plan,
    },
    /// Remove a plan with its workouts and the sessions still to do.
    RemovePlan {
        /// Which.
        id: Id<Plan>,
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
            | Self::CreatePlan(_) => None,
            Self::ReplaceSession { id, revision, .. }
            | Self::MoveSession { id, revision, .. }
            | Self::RemoveSession { id, revision } => Some((EntityLink::Session(*id), revision)),
            Self::ReplaceWorkout { id, revision, .. } | Self::RemoveWorkout { id, revision } => {
                Some((EntityLink::Workout(*id), revision))
            }
            Self::ReplacePlan { id, revision, .. } | Self::RemovePlan { id, revision } => {
                Some((EntityLink::Plan(*id), revision))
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
                report.field("create_session", |report| session.check(report));
            }
            Self::CreateWorkout(workout) => {
                report.field("create_workout", |report| workout.check(report));
            }
            Self::CreatePlan(plan) => report.field("create_plan", |report| plan.check(report)),
            Self::ReplaceSession { session, .. } => report.field("replace_session", |report| {
                report.field("session", |report| session.check(report));
            }),
            Self::ReplaceWorkout { workout, .. } => report.field("replace_workout", |report| {
                report.field("workout", |report| workout.check(report));
            }),
            Self::ReplacePlan { plan, .. } => report.field("replace_plan", |report| {
                report.field("plan", |report| plan.check(report));
            }),
            Self::MoveSession { .. }
            | Self::RemoveSession { .. }
            | Self::RemoveWorkout { .. }
            | Self::RemovePlan { .. } => {}
        }
    }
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
    /// The rider said yes, and it was carried out.
    Accepted,
    /// The rider said no.
    Declined,
    /// Nobody decided in time.
    Expired,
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
    /// What was made by carrying it out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub created: Vec<EntityLink>,
}

/// A suggestion to the rider, by the coach or by the app: who made it is the
/// record's [`Source`](super::Source).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    /// What is suggested.
    pub draft: Draft,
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
