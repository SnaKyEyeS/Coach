//! A change as the coach writes it, made into a change of the store.
//!
//! The coach says less than the store takes: it cannot mark a session done, give
//! it a ride or rewrite what was ridden, and a session or workout it changes
//! keeps whatever it does not mention.
//!
//! The changes of one proposal are carried out one after the other, so each is
//! built on what the ones before it leave ([`Working`]): a change holds a whole
//! session, and one built from the stored session would undo an earlier move.

use std::collections::BTreeMap;

use coach_app_core::App;
use coach_core::model::{
    Change, GoalEvent, Id, LibraryWorkout, Phase, Plan, PlannedSession, PlannedTest,
    PlannedWorkout, ProfileEntry, ProfileValue, SessionStatus, SettingChange, WorkoutOrigin,
    settings::SettingValue,
};
use coach_core::workout::Workout;
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::Value;

use crate::tools::{Day, ToolError, find_workout, plan_names, session};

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
        plan_id: Option<Id<Plan>>,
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
        phases: Option<Vec<Phase>>,
        notes: Option<String>,
        is_archived: Option<bool>,
    },
    RemovePlan {
        id: Id<Plan>,
        revision: Option<u32>,
    },
}

/// What the changes so far leave of what they touch; none for what one removes.
#[derive(Default)]
struct Working {
    sessions: BTreeMap<Id<PlannedSession>, Option<PlannedSession>>,
    workouts: BTreeMap<Id<LibraryWorkout>, Option<LibraryWorkout>>,
    plans: BTreeMap<Id<Plan>, Option<Plan>>,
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
            plan_id,
        } => {
            let workout = match workout {
                Some(workout) => Some(planned(app, workout).await?),
                None => None,
            };
            let title = title
                .or_else(|| workout.as_ref().map(|w| w.workout.name.clone()))
                .or_else(|| test.map(|test| test.name().to_owned()))
                .ok_or_else(|| ToolError::new("title: is needed without a workout"))?;
            working.keeps_plan(plan_id)?;
            if let Some(plan) = plan_id
                && !plan_names(app).contains_key(&plan)
            {
                return Err(ToolError::new(format!("there is no plan {plan}")));
            }
            Change::CreateSession(PlannedSession {
                plan: plan_id,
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
                    "{key}: only the rider changes how the coach may act; tell him that it is in \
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
            phases,
            notes,
            is_archived,
        } => {
            let before = match working.plans.get(&id) {
                Some(Some(plan)) => plan.clone(),
                Some(None) => return Err(gone("the plan")),
                None => stored_plan(app, id).await?,
            };
            let plan = Plan {
                name: name.unwrap_or(before.name),
                goal: goal.or(before.goal),
                phases: phases.unwrap_or(before.phases),
                notes: notes.unwrap_or(before.notes),
                is_archived: is_archived.unwrap_or(before.is_archived),
            };
            working.plans.insert(id, Some(plan.clone()));
            Change::ReplacePlan { id, revision, plan }
        }
        ChangeInput::RemovePlan { id, revision } => {
            if matches!(working.plans.get(&id), Some(None)) {
                return Err(gone("the plan"));
            }
            working.plans.insert(id, None);
            Change::RemovePlan { id, revision }
        }
    })
}

/// A plan as it is stored.
async fn stored_plan(app: &App, id: Id<Plan>) -> Result<Plan, ToolError> {
    let state = app.plan().latest();
    let card = state
        .plans
        .iter()
        .find(|plan| plan.id == id)
        .ok_or_else(|| ToolError::new(format!("there is no plan {id}")))?;
    let overview = app.plan_overview(id).await?;
    let current = overview.as_ref();
    Ok(Plan {
        name: card.name.clone(),
        goal: card.goal.clone(),
        phases: current.map_or_else(Vec::new, |plan| {
            plan.phases.iter().map(|span| span.phase.clone()).collect()
        }),
        notes: current.map_or_else(String::new, |plan| plan.notes.clone()),
        is_archived: card.is_archived,
    })
}
