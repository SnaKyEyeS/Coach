//! The changes of plans and of their sessions.
//!
//! What the store refuses (a week the plan does not have, what was ridden, following a
//! plan that is followed) is left to it: the proposal is rehearsed when it is made.

use coach_app_core::{App, AppError};
use coach_core::model::{
    Change, Follow, GoalEvent, Id, Phase, Plan, PlanDay, PlanSession, PlannedTest, PlannedWorkout,
    monday_of,
};
use serde_json::Value;

use super::{Working, gone, planned};
use crate::tools::{Day, ToolError};

/// How a plan is to be followed, as the coach writes it.
#[derive(serde::Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct FollowInput {
    starts: Option<Day>,
    #[serde(default)]
    ends_on_goal: bool,
    from_week: Option<u16>,
}

impl FollowInput {
    pub(super) fn new(starts: Option<Day>, ends_on_goal: bool, from_week: Option<u16>) -> Self {
        Self {
            starts,
            ends_on_goal,
            from_week,
        }
    }

    /// The wish as the store takes it, for a plan with this goal. A Monday that the goal
    /// is not after is a mistake: the plan would be ridden towards nothing.
    pub(crate) fn follow(self, goal: Option<&GoalEvent>) -> Result<Follow, ToolError> {
        let starts = self.starts.map(|day| day.0);
        if let Some(starts) = starts.filter(|starts| monday_of(*starts) == *starts)
            && let Some(day) = goal.and_then(|goal| goal.date)
            && day <= starts
        {
            return Err(ToolError::new(format!(
                "starts: the goal's day ({day}) is not after {starts}: change the goal first, or \
                 take an earlier Monday"
            )));
        }
        Ok(Follow {
            starts,
            ends_on_goal: self.ends_on_goal,
            from_week: self.from_week,
        })
    }
}

/// The plan as it stands after the changes so far.
pub(super) fn current(app: &App, working: &Working, id: Id<Plan>) -> Result<Plan, ToolError> {
    match working.plans.get(&id) {
        Some(Some(plan)) => Ok(plan.clone()),
        Some(None) => Err(gone("the plan")),
        None => {
            let found = app.store().read(|reader| reader.find(id));
            let found = found.map_err(AppError::from)?;
            let found = found.ok_or_else(|| ToolError::new(format!("there is no plan {id}")))?;
            Ok(found.data)
        }
    }
}

/// The workout of a session of a plan, as [`planned`]; a code is taken to mean the plan's
/// own workout of that code first, for other plans may use the same codes.
async fn planned_in(
    app: &App,
    plan: Id<Plan>,
    workout: Value,
) -> Result<PlannedWorkout, ToolError> {
    let own = workout.as_str().and_then(|code| {
        let library = app.library().latest();
        let found = library.workouts.iter().find(|card| {
            card.plan.as_ref().is_some_and(|of| of.id == plan)
                && card
                    .code
                    .as_deref()
                    .is_some_and(|own| own.eq_ignore_ascii_case(code))
        });
        found.map(|card| Value::String(card.id.to_string()))
    });
    planned(app, own.unwrap_or(workout)).await
}

/// What a session of a plan says, as far as the coach writes it.
pub(super) struct Content {
    pub(super) title: Option<String>,
    pub(super) workout: Option<Value>,
    pub(super) test: Option<PlannedTest>,
    pub(super) duration_s: Option<u32>,
    pub(super) notes: Option<String>,
}

pub(super) struct Properties {
    pub(super) name: Option<String>,
    pub(super) goal: Option<GoalEvent>,
    pub(super) weeks: Option<u16>,
    pub(super) phases: Option<Vec<Phase>>,
    pub(super) notes: Option<String>,
}

/// The name, goal, length, phases or notes of a plan.
pub(super) fn change(
    app: &App,
    working: &mut Working,
    id: Id<Plan>,
    revision: Option<u32>,
    new: Properties,
) -> Result<Change, ToolError> {
    let before = current(app, working, id)?;
    let plan = Plan {
        name: new.name.unwrap_or(before.name),
        goal: new.goal.or(before.goal),
        phases: new.phases.unwrap_or(before.phases),
        notes: new.notes.unwrap_or(before.notes),
        weeks: new.weeks.unwrap_or(before.weeks),
        standing: before.standing,
    };
    working.plans.insert(id, Some(plan.clone()));
    Ok(Change::ReplacePlan { id, revision, plan })
}

pub(super) async fn add_session(
    app: &App,
    working: &mut Working,
    (plan, week, day): (Id<Plan>, u16, PlanDay),
    content: Content,
) -> Result<Change, ToolError> {
    current(app, working, plan)?;
    let workout = match content.workout {
        Some(workout) => Some(planned_in(app, plan, workout).await?),
        None => None,
    };
    let title = content
        .title
        .or_else(|| workout.as_ref().map(|w| w.workout.name.clone()))
        .or_else(|| content.test.map(|test| test.name().to_owned()))
        .ok_or_else(|| ToolError::new("title: is needed without a workout"))?;
    Ok(Change::AddPlanSession(PlanSession {
        plan,
        week,
        day,
        title,
        workout,
        test: content.test,
        duration_s: content.duration_s,
        notes: content.notes.unwrap_or_default(),
    }))
}

/// The session of a plan after the changes so far, with its stored revision.
fn session(
    app: &App,
    working: &Working,
    id: Id<PlanSession>,
) -> Result<(u32, PlanSession), ToolError> {
    let found = app.store().read(|reader| reader.find(id));
    let found = found.map_err(AppError::from)?;
    let found = found.ok_or_else(|| ToolError::new(format!("there is no plan session {id}")))?;
    let session = match working.plan_sessions.get(&id) {
        Some(Some(session)) => session.clone(),
        Some(None) => return Err(gone("the session")),
        None => found.data,
    };
    current(app, working, session.plan)?;
    Ok((found.revision, session))
}

/// A session of a plan with what is mentioned changed. A title that was the name of the
/// workout or test it had follows the new one, as when the rider replaces a workout.
pub(super) async fn change_session(
    app: &App,
    working: &mut Working,
    (id, revision): (Id<PlanSession>, Option<u32>),
    (week, day): (Option<u16>, Option<PlanDay>),
    content: Content,
) -> Result<Change, ToolError> {
    let (stored, mut session) = session(app, working, id)?;
    let named = |session: &PlanSession| {
        let workout = session.workout.as_ref();
        workout
            .map(|planned| planned.workout.name.clone())
            .or_else(|| session.test.map(|test| test.name().to_owned()))
    };
    let was_named_after = named(&session).is_some_and(|name| name == session.title);
    session.week = week.unwrap_or(session.week);
    session.day = day.unwrap_or(session.day);
    if let Some(workout) = content.workout {
        session.workout = Some(planned_in(app, session.plan, workout).await?);
        (session.test, session.duration_s) = (None, None);
    }
    if content.test.is_some() {
        session.test = content.test;
        (session.workout, session.duration_s) = (None, None);
    }
    if content.duration_s.is_some() {
        session.duration_s = content.duration_s;
    }
    if let Some(title) = content.title {
        session.title = title;
    } else if let Some(name) = named(&session).filter(|_| was_named_after) {
        session.title = name;
    }
    if let Some(notes) = content.notes {
        session.notes = notes;
    }
    working.plan_sessions.insert(id, Some(session.clone()));
    Ok(Change::ChangePlanSession {
        id,
        revision: Some(revision.unwrap_or(stored)),
        session,
    })
}

pub(super) fn remove_session(
    app: &App,
    working: &mut Working,
    id: Id<PlanSession>,
    revision: Option<u32>,
) -> Result<Change, ToolError> {
    let (stored, _) = session(app, working, id)?;
    working.plan_sessions.insert(id, None);
    Ok(Change::RemovePlanSession {
        id,
        revision: Some(revision.unwrap_or(stored)),
    })
}
