//! A change as the coach writes it, made into a change of the store.
//!
//! The coach says less than the store takes: it cannot mark a session done, give
//! it a ride or rewrite what was ridden, and a session or workout it changes
//! keeps whatever it does not mention.

use coach_app_core::App;
use coach_core::model::{
    Change, GoalEvent, Id, LibraryWorkout, Phase, Plan, PlannedSession, PlannedWorkout,
    ProfileEntry, ProfileValue, SessionStatus, SettingChange, WorkoutOrigin,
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

/// The changes, or every mistake with the change it is in.
pub(crate) async fn convert(
    app: &App,
    today: Date,
    inputs: Vec<ChangeInput>,
) -> Result<Vec<Change>, ToolError> {
    let mut changes = Vec::new();
    let mut problems = Vec::new();
    for (index, input) in inputs.into_iter().enumerate() {
        match one(app, today, input).await {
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

async fn one(app: &App, today: Date, input: ChangeInput) -> Result<Change, ToolError> {
    Ok(match input {
        ChangeInput::CreateSession {
            date,
            title,
            workout,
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
                .ok_or_else(|| ToolError::new("title: is needed without a workout"))?;
            if let Some(plan) = plan_id
                && !plan_names(app).contains_key(&plan)
            {
                return Err(ToolError::new(format!("there is no plan {plan}")));
            }
            Change::CreateSession(PlannedSession {
                plan: plan_id,
                workout,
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
            duration_s,
            notes,
        } => {
            let (current, mut session) = open_session(app, id).await?;
            if let Some(date) = date {
                session.date = date.0;
            }
            if let Some(title) = title {
                session.title = title;
            }
            if let Some(workout) = workout {
                session.workout = Some(planned(app, workout).await?);
                session.duration_s = None;
            }
            if duration_s.is_some() {
                session.duration_s = duration_s;
            }
            if let Some(notes) = notes {
                session.notes = notes;
            }
            Change::ReplaceSession {
                id,
                revision: Some(revision.unwrap_or(current)),
                session,
            }
        }
        ChangeInput::MoveSession { id, revision, to } => {
            let (current, _) = open_session(app, id).await?;
            Change::MoveSession {
                id,
                revision: Some(revision.unwrap_or(current)),
                to: to.0,
            }
        }
        ChangeInput::RemoveSession { id, revision } => {
            let (current, _) = open_session(app, id).await?;
            Change::RemoveSession {
                id,
                revision: Some(revision.unwrap_or(current)),
            }
        }
        ChangeInput::CreateWorkout {
            workout,
            code,
            plan_id,
        } => Change::CreateWorkout(LibraryWorkout {
            code,
            plan: plan_id,
            workout: written(workout)?,
        }),
        ChangeInput::ReplaceWorkout {
            id,
            revision,
            workout,
            code,
        } => {
            let stored = app.library_workout(id).await?;
            Change::ReplaceWorkout {
                id,
                revision: Some(revision.unwrap_or(stored.revision)),
                workout: LibraryWorkout {
                    code: code.or(stored.data.code),
                    plan: stored.data.plan,
                    workout: written(workout)?,
                },
            }
        }
        ChangeInput::RemoveWorkout { id, revision } => Change::RemoveWorkout { id, revision },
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
            let state = app.plan().latest();
            let card = state
                .plans
                .iter()
                .find(|plan| plan.id == id)
                .ok_or_else(|| ToolError::new(format!("there is no plan {id}")))?;
            let overview = app.plan_overview(id).await?;
            let current = overview.as_ref();
            let plan = Plan {
                name: name.unwrap_or_else(|| card.name.clone()),
                goal: goal.or_else(|| card.goal.clone()),
                phases: phases.unwrap_or_else(|| {
                    current.map_or_else(Vec::new, |plan| {
                        plan.phases.iter().map(|span| span.phase.clone()).collect()
                    })
                }),
                notes: notes
                    .unwrap_or_else(|| current.map_or_else(String::new, |plan| plan.notes.clone())),
                is_archived: is_archived.unwrap_or(card.is_archived),
            };
            Change::ReplacePlan { id, revision, plan }
        }
        ChangeInput::RemovePlan { id, revision } => Change::RemovePlan { id, revision },
    })
}
