//! A change as the coach writes it, made into a change of the store.
//!
//! The coach says less than the store takes: it cannot mark a session done on its own
//! say or rewrite what was ridden (it can say that a ride brought in from a file was a
//! planned session, which is always asked), and a session or workout it changes
//! keeps whatever it does not mention.
//!
//! The changes of one proposal are carried out one after the other, so each is
//! built on what the ones before it leave ([`Working`]): a change holds a whole
//! session, and one built from the stored session would undo an earlier move.

mod plans;

use std::collections::BTreeMap;

use coach_app_core::App;
use coach_core::model::{
    Change, GoalEvent, Id, LibraryWorkout, Phase, Plan, PlanDay, PlanSession, PlannedSession,
    PlannedTest, PlannedWorkout, ProfileEntry, ProfileValue, Ride, SessionStatus, SettingChange,
    WorkoutOrigin, settings::SettingValue,
};
use coach_core::workout::Workout;
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::Value;

pub(crate) use plans::FollowInput;

use crate::tools::{Day, ToolError, find_workout, session};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ChangeInput {
    CreateSession {
        date: Day,
        title: Option<String>,
        workout: Option<Value>,
        test: Option<PlannedTest>,
        duration_s: Option<u32>,
        notes: Option<String>,
    },
    ChangeSession {
        id: Id<PlannedSession>,
        revision: Option<u32>,
        date: Option<Day>,
        title: Option<String>,
        workout: Option<Value>,
        test: Option<PlannedTest>,
        duration_s: Option<u32>,
        notes: Option<String>,
    },
    MoveSession {
        id: Id<PlannedSession>,
        revision: Option<u32>,
        to: Day,
    },
    LinkRide {
        id: Id<PlannedSession>,
        revision: Option<u32>,
        ride_id: Id<Ride>,
    },
    RemoveSession {
        id: Id<PlannedSession>,
        revision: Option<u32>,
    },
    CreateWorkout {
        workout: Value,
        code: Option<String>,
        plan_id: Option<Id<Plan>>,
    },
    ReplaceWorkout {
        id: Id<LibraryWorkout>,
        revision: Option<u32>,
        workout: Value,
        code: Option<String>,
    },
    RemoveWorkout {
        id: Id<LibraryWorkout>,
        revision: Option<u32>,
    },
    SetProfile {
        value: ProfileValue,
        from: Option<Day>,
        note: Option<String>,
    },
    SetSetting {
        key: String,
        value: SettingValue,
    },
    ChangePlan {
        id: Id<Plan>,
        revision: Option<u32>,
        name: Option<String>,
        goal: Option<GoalEvent>,
        weeks: Option<u16>,
        phases: Option<Vec<Phase>>,
        notes: Option<String>,
    },
    RemovePlan {
        id: Id<Plan>,
        revision: Option<u32>,
    },
    FollowPlan {
        id: Id<Plan>,
        revision: Option<u32>,
        starts: Option<Day>,
        #[serde(default)]
        ends_on_goal: bool,
        from_week: Option<u16>,
    },
    StopPlan {
        id: Id<Plan>,
        revision: Option<u32>,
    },
    DuplicatePlan {
        id: Id<Plan>,
        revision: Option<u32>,
        name: Option<String>,
    },
    AddPlanSession {
        plan_id: Id<Plan>,
        week: u16,
        day: PlanDay,
        title: Option<String>,
        workout: Option<Value>,
        test: Option<PlannedTest>,
        duration_s: Option<u32>,
        notes: Option<String>,
    },
    ChangePlanSession {
        id: Id<PlanSession>,
        revision: Option<u32>,
        week: Option<u16>,
        day: Option<PlanDay>,
        title: Option<String>,
        workout: Option<Value>,
        test: Option<PlannedTest>,
        duration_s: Option<u32>,
        notes: Option<String>,
    },
    RemovePlanSession {
        id: Id<PlanSession>,
        revision: Option<u32>,
    },
}

/// What the changes so far leave of what they touch; none for what one removes.
#[derive(Default)]
struct Working {
    sessions: BTreeMap<Id<PlannedSession>, Option<PlannedSession>>,
    workouts: BTreeMap<Id<LibraryWorkout>, Option<LibraryWorkout>>,
    plans: BTreeMap<Id<Plan>, Option<Plan>>,
    plan_sessions: BTreeMap<Id<PlanSession>, Option<PlanSession>>,
}

fn gone(what: &str) -> ToolError {
    ToolError::new(format!(
        "an earlier change of this proposal removes {what}: leave one of the two out"
    ))
}

impl Working {
    /// Refuses to add something to a plan that a change so far removes.
    fn keeps_plan(&self, plan: Option<Id<Plan>>) -> Result<(), ToolError> {
        match plan.and_then(|plan| self.plans.get(&plan)) {
            Some(None) => Err(gone("the plan")),
            _ => Ok(()),
        }
    }

    /// The session as it stands after the changes so far, and the revision it has
    /// in the store, if it may still be planned.
    async fn session(
        &self,
        app: &App,
        id: Id<PlannedSession>,
    ) -> Result<(u32, PlannedSession), ToolError> {
        let (revision, stored) = open_session(app, id).await?;
        let session = match self.sessions.get(&id) {
            Some(Some(session)) => session.clone(),
            Some(None) => return Err(gone("the session")),
            None => stored,
        };
        let removed = |plan| matches!(self.plans.get(&plan), Some(None));
        if session.plan.is_some_and(removed) && session.status == SessionStatus::Planned {
            return Err(gone("the session, with its plan,"));
        }
        Ok((revision, session))
    }

    /// The workout of the library as it stands, and its stored revision.
    async fn workout(
        &self,
        app: &App,
        id: Id<LibraryWorkout>,
    ) -> Result<(u32, LibraryWorkout), ToolError> {
        let stored = app.library_workout(id).await?;
        let workout = match self.workouts.get(&id) {
            Some(Some(workout)) => workout.clone(),
            Some(None) => return Err(gone("the workout")),
            None => stored.data,
        };
        Ok((stored.revision, workout))
    }
}

/// The changes, or every mistake with the change it is in.
pub(crate) async fn convert(
    app: &App,
    today: Date,
    inputs: Vec<ChangeInput>,
) -> Result<Vec<Change>, ToolError> {
    let mut changes = Vec::new();
    let mut problems = Vec::new();
    let mut working = Working::default();
    for (index, input) in inputs.into_iter().enumerate() {
        match one(app, &mut working, today, input).await {
            Ok(change) => changes.push(change),
            Err(error) => problems.push(format!("changes[{index}]: {}", error.0)),
        }
    }
    if problems.is_empty() {
        Ok(changes)
    } else {
        Err(ToolError::new(problems.join("; ")))
    }
}

fn written(workout: Value) -> Result<Workout, ToolError> {
    Workout::from_json(&workout.to_string())
        .map_err(|problems| ToolError::new(format!("workout: {problems}")))
}

/// The workout of a session: one of the library by id or code, or a whole one.
async fn planned(app: &App, workout: Value) -> Result<PlannedWorkout, ToolError> {
    match workout {
        Value::String(reference) => {
            let id = find_workout(app, &reference)?;
            let stored = app.library_workout(id).await?;
            Ok(PlannedWorkout {
                origin: Some(WorkoutOrigin {
                    id,
                    revision: stored.revision,
                }),
                workout: stored.data.workout,
            })
        }
        whole => Ok(written(whole)?.into()),
    }
}

/// The session, if it may still be planned.
async fn open_session(
    app: &App,
    id: Id<PlannedSession>,
) -> Result<(u32, PlannedSession), ToolError> {
    let stored = session(app, id).await?;
    if stored.data.status == SessionStatus::Done {
        return Err(ToolError::new("the session is done: it stays as it was"));
    }
    Ok((stored.revision, stored.data))
}

async fn one(
    app: &App,
    working: &mut Working,
    today: Date,
    input: ChangeInput,
) -> Result<Change, ToolError> {
    Ok(match input {
        ChangeInput::CreateSession {
            date,
            title,
            workout,
            test,
            duration_s,
            notes,
        } => {
            let workout = match workout {
                Some(workout) => Some(planned(app, workout).await?),
                None => None,
            };
            let title = title
                .or_else(|| workout.as_ref().map(|w| w.workout.name.clone()))
                .or_else(|| test.map(|test| test.name().to_owned()))
                .ok_or_else(|| ToolError::new("title: is needed without a workout"))?;
            Change::CreateSession(PlannedSession {
                workout,
                test,
                duration_s,
                notes: notes.unwrap_or_default(),
                ..PlannedSession::new(date.0, title)
            })
        }
        ChangeInput::ChangeSession {
            id,
            revision,
            date,
            title,
            workout,
            test,
            duration_s,
            notes,
        } => {
            let (current, mut session) = working.session(app, id).await?;
            if let Some(date) = date {
                session.date = date.0;
            }
            if let Some(title) = title {
                session.title = title;
            }
            if let Some(workout) = workout {
                session.workout = Some(planned(app, workout).await?);
                (session.test, session.duration_s) = (None, None);
            }
            if test.is_some() {
                session.test = test;
                (session.workout, session.duration_s) = (None, None);
            }
            if duration_s.is_some() {
                session.duration_s = duration_s;
            }
            if let Some(notes) = notes {
                session.notes = notes;
            }
            working.sessions.insert(id, Some(session.clone()));
            Change::ReplaceSession {
                id,
                revision: Some(revision.unwrap_or(current)),
                session,
            }
        }
        ChangeInput::MoveSession { id, revision, to } => {
            let (current, mut session) = working.session(app, id).await?;
            session.move_to(to.0);
            working.sessions.insert(id, Some(session));
            Change::MoveSession {
                id,
                revision: Some(revision.unwrap_or(current)),
                to: to.0,
            }
        }
        ChangeInput::LinkRide {
            id,
            revision,
            ride_id,
        } => {
            let (current, mut session) = working.session(app, id).await?;
            if session.status != SessionStatus::Planned {
                return Err(ToolError::new("the session is not waiting for a ride"));
            }
            let ride = app.ride_review(ride_id, 0).await?;
            if !ride.is_imported {
                return Err(ToolError::new("only a ride from a file can be linked"));
            }
            if ride.planned.is_some() {
                return Err(ToolError::new("the ride is linked to a session already"));
            }
            session.fulfil(ride_id, Some(ride.started_at.date()), true);
            working.sessions.insert(id, Some(session));
            Change::LinkRide {
                id,
                revision: Some(revision.unwrap_or(current)),
                ride: ride_id,
            }
        }
        ChangeInput::RemoveSession { id, revision } => {
            let (current, _) = working.session(app, id).await?;
            working.sessions.insert(id, None);
            Change::RemoveSession {
                id,
                revision: Some(revision.unwrap_or(current)),
            }
        }
        ChangeInput::CreateWorkout {
            workout,
            code,
            plan_id,
        } => {
            working.keeps_plan(plan_id)?;
            Change::CreateWorkout(LibraryWorkout {
                code,
                plan: plan_id,
                workout: written(workout)?,
            })
        }
        ChangeInput::ReplaceWorkout {
            id,
            revision,
            workout,
            code,
        } => {
            let (current, before) = working.workout(app, id).await?;
            let after = LibraryWorkout {
                code: code.or(before.code),
                plan: before.plan,
                workout: written(workout)?,
            };
            working.workouts.insert(id, Some(after.clone()));
            Change::ReplaceWorkout {
                id,
                revision: Some(revision.unwrap_or(current)),
                workout: after,
            }
        }
        ChangeInput::RemoveWorkout { id, revision } => {
            working.workout(app, id).await?;
            working.workouts.insert(id, None);
            Change::RemoveWorkout { id, revision }
        }
        ChangeInput::SetProfile { value, from, note } => Change::SetProfile(ProfileEntry {
            from: from.map_or(today, |day| day.0),
            value,
            note: note.unwrap_or_default(),
        }),
        ChangeInput::SetSetting { key, value } => {
            // How far the coach may act is the rider's alone to set.
            if key.starts_with("coach.") {
                return Err(ToolError::new(format!(
                    "{key}: only the rider changes how the coach may act; tell the rider that it is in \
                     the settings"
                )));
            }
            Change::SetSetting(SettingChange { key, value })
        }
        ChangeInput::ChangePlan {
            id,
            revision,
            name,
            goal,
            weeks,
            phases,
            notes,
        } => {
            plans::change(
                app,
                working,
                id,
                revision,
                plans::Properties {
                    name,
                    goal,
                    weeks,
                    phases,
                    notes,
                },
            )
            .await?
        }
        ChangeInput::RemovePlan { id, revision } => {
            plans::current(app, working, id).await?;
            working.plans.insert(id, None);
            Change::RemovePlan { id, revision }
        }
        ChangeInput::FollowPlan {
            id,
            revision,
            starts,
            ends_on_goal,
            from_week,
        } => {
            plans::current(app, working, id).await?;
            let wish = FollowInput::new(starts, ends_on_goal, from_week);
            Change::FollowPlan {
                id,
                revision,
                follow: wish.follow(),
            }
        }
        ChangeInput::StopPlan { id, revision } => {
            plans::current(app, working, id).await?;
            Change::StopPlan { id, revision }
        }
        ChangeInput::DuplicatePlan { id, revision, name } => {
            plans::current(app, working, id).await?;
            Change::DuplicatePlan { id, revision, name }
        }
        ChangeInput::AddPlanSession {
            plan_id,
            week,
            day,
            title,
            workout,
            test,
            duration_s,
            notes,
        } => {
            let content = plans::Content {
                title,
                workout,
                test,
                duration_s,
                notes,
            };
            plans::add_session(app, working, (plan_id, week, day), content).await?
        }
        ChangeInput::ChangePlanSession {
            id,
            revision,
            week,
            day,
            title,
            workout,
            test,
            duration_s,
            notes,
        } => {
            let content = plans::Content {
                title,
                workout,
                test,
                duration_s,
                notes,
            };
            plans::change_session(app, working, (id, revision), (week, day), content).await?
        }
        ChangeInput::RemovePlanSession { id, revision } => {
            plans::remove_session(app, working, id, revision).await?
        }
    })
}
