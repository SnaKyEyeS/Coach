//! Reading the plans: the list of them, and one as a whole with its weeks, their sessions
//! and what became of them on the calendar.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use coach_app_core::{App, AppError};
use coach_core::model::{Id, Plan, PlanSession, PlannedSession, Record, SessionStatus, Standing};
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};

use super::calendar::{chosen_protocol, summary};
use super::{Call, Done, ToolError, object, without_nulls};

/// The plans, with where each stands.
pub(super) async fn list_plans(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct None {}
    let None {} = call.arguments()?;
    let plans: Vec<Value> = stored_plans(&call.app)?
        .into_iter()
        .map(|plan| {
            without_nulls(json!({
                "id": plan.id,
                "revision": plan.revision,
                "name": plan.data.name,
                "goal": plan.data.goal,
                "weeks": plan.data.weeks,
                "standing": plan.data.standing,
            }))
        })
        .collect();
    Ok(json!({"today": call.today(), "plans": plans}).into())
}

fn stored_plans(app: &App) -> Result<Vec<Record<Plan>>, ToolError> {
    let plans = app.store().read(|reader| reader.all::<Plan>());
    Ok(plans.map_err(AppError::from)?)
}

pub(super) fn get_plan_schema() -> Value {
    let week =
        |description: &str| json!({"type": "integer", "minimum": 1, "description": description});
    object(
        json!({
            "id": {"type": "string"},
            "from_week": week("First week to tell. Default 1."),
            "to_week": week("Last week to tell. Default the plan's last."),
        }),
        &["id"],
    )
}

pub(super) async fn get_plan(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        id: Id<Plan>,
        from_week: Option<u16>,
        to_week: Option<u16>,
    }
    let Arguments {
        id,
        from_week,
        to_week,
    } = call.arguments()?;
    Ok(plan_value(&call.app, id, (from_week, to_week))
        .await?
        .into())
}

/// The plans that are followed, for the resource: one as it is, several in a list.
pub(crate) async fn active_plan(app: &App) -> Result<Value, ToolError> {
    let mut plans = Vec::new();
    for plan in stored_plans(app)? {
        if matches!(plan.data.standing, Standing::Followed { .. }) {
            plans.push(plan_value(app, plan.id, (None, None)).await?);
        }
    }
    Ok(match plans.len() {
        0 => json!({"note": "No plan is followed."}),
        1 => plans.remove(0),
        _ => json!({"plans": plans}),
    })
}

/// The names of the plans, by identifier.
pub(crate) fn plan_names(app: &App) -> HashMap<Id<Plan>, String> {
    let state = app.plan().latest();
    state
        .plans
        .iter()
        .map(|plan| (plan.id, plan.name.clone()))
        .collect()
}

/// A plan and what is written and was done of it.
struct Read {
    plan: Record<Plan>,
    sessions: Vec<Record<PlanSession>>,
    /// Its entries of the calendar, by day.
    rows: Vec<Record<PlannedSession>>,
}

impl Read {
    fn of(app: &App, id: Id<Plan>) -> Result<Self, ToolError> {
        let read = app.store().read(|reader| {
            Ok(Self {
                plan: reader.get(id)?,
                sessions: reader.plan_sessions_of(id)?,
                rows: reader.sessions_of(id)?,
            })
        });
        Ok(read.map_err(AppError::from)?)
    }

    /// The entries that stand for sessions: of a followed plan those of this following,
    /// of another what was ridden. Of two, the later.
    fn entries(&self) -> BTreeMap<Id<PlanSession>, &Record<PlannedSession>> {
        let starts = match self.plan.data.standing {
            Standing::Followed { starts, .. } => Some(starts),
            Standing::NotFollowed | Standing::Stopped { .. } => None,
        };
        let is_present = |row: &PlannedSession| {
            let planned_for: Date = row.moved_from.unwrap_or(row.date);
            starts.is_none_or(|starts| planned_for >= starts)
        };
        self.rows
            .iter()
            .filter(|row| is_present(&row.data))
            .filter_map(|row| Some((row.data.slot?, row)))
            .collect()
    }
}

fn entry(row: &Record<PlannedSession>) -> Value {
    without_nulls(json!({
        "session_id": row.id,
        "date": row.data.date,
        "status": row.data.status,
        "ride_id": row.data.ride,
    }))
}

/// A session of the plan with what it stands as on the calendar. `is_detailed`: with the
/// steps of its workout.
async fn session_value(
    app: &App,
    record: &Record<PlanSession>,
    row: Option<&Record<PlannedSession>>,
    is_detailed: bool,
) -> Value {
    let session = &record.data;
    let planned = session.planned_on(Date::ZERO, None);
    let workout = match planned.workout_by(chosen_protocol(app)) {
        Some(workout) => Some(summary(app, &workout).await),
        None => None,
    };
    let of_workout = |key: &str| workout.as_ref().and_then(|workout| workout.get(key));
    let told = workout.as_ref().map(|workout| {
        let mut told = workout.clone();
        if let Value::Object(fields) = &mut told {
            fields.retain(|key, _| key == "name" || is_detailed && key == "steps");
        }
        told
    });
    without_nulls(json!({
        "id": record.id,
        "revision": record.revision,
        "day": session.day,
        "title": session.title,
        "test": session.test,
        "duration_s": of_workout("duration_s").cloned().unwrap_or(json!(session.duration_s)),
        "load": of_workout("load"),
        "workout": told,
        "notes": (!session.notes.is_empty()).then_some(&session.notes),
        "calendar": row.map(entry),
    }))
}

/// Which weeks are asked for, within the plan.
fn range(weeks: u16, asked: (Option<u16>, Option<u16>)) -> Result<(u16, u16), ToolError> {
    for week in [asked.0, asked.1].into_iter().flatten() {
        if !(1..=weeks).contains(&week) {
            return Err(ToolError::new(format!(
                "there is no week {week}: the plan has {weeks}"
            )));
        }
    }
    let (first, last) = (asked.0.unwrap_or(1), asked.1.unwrap_or(weeks));
    if first > last {
        return Err(ToolError::new(format!(
            "from_week ({first}) is after to_week ({last})"
        )));
    }
    Ok((first, last))
}

async fn plan_value(
    app: &App,
    id: Id<Plan>,
    asked: (Option<u16>, Option<u16>),
) -> Result<Value, ToolError> {
    let overview = app.plan_overview(id).await?;
    let read = Read::of(app, id)?;
    let (first, last) = range(read.plan.data.weeks, asked)?;
    // One week alone is read to be looked into.
    let is_detailed = first == last && asked.0.is_some();
    let entries = read.entries();

    let mut weeks = Vec::new();
    for week in &overview.weeks {
        if !(first..=last).contains(&week.week) {
            continue;
        }
        let mut sessions = Vec::new();
        let mut of_week: Vec<_> = read
            .sessions
            .iter()
            .filter(|session| session.data.week == week.week)
            .collect();
        of_week.sort_by_key(|session| session.data.day);
        for session in of_week {
            let row = entries.get(&session.id).copied();
            sessions.push(session_value(app, session, row, is_detailed).await);
        }
        weeks.push(without_nulls(json!({
            "week": week.week,
            "monday": week.monday_date,
            "planned_duration_s": week.planned_time.s,
            "planned_load": week.planned_load.round(),
            "done_load": week.done_load.round(),
            "sessions": sessions,
        })));
    }

    // Ridden, and no session of the plan as it is written stands for it: before this
    // following, or before the plan was rewritten.
    let shown: BTreeSet<_> = entries.values().map(|row| row.id).collect();
    let ridden_besides: Vec<Value> = read
        .rows
        .iter()
        .filter(|row| row.data.status == SessionStatus::Done && !shown.contains(&row.id))
        .map(|row| {
            let mut told = entry(row);
            told["title"] = json!(row.data.title);
            told
        })
        .collect();

    let phases: Vec<Value> = overview
        .phases
        .iter()
        .map(|phase| {
            without_nulls(json!({
                "name": phase.name,
                "first_week": phase.first_week,
                "last_week": phase.last_week,
                "notes": (!phase.notes.is_empty()).then_some(&phase.notes),
            }))
        })
        .collect();
    let workouts: Vec<String> = app
        .library()
        .latest()
        .workouts
        .iter()
        .filter(|workout| workout.plan.as_ref().is_some_and(|plan| plan.id == id))
        .map(|workout| {
            format!(
                "{}: {}",
                workout.code.as_deref().unwrap_or("-"),
                workout.name
            )
        })
        .collect();
    let plan = &read.plan.data;
    Ok(without_nulls(json!({
        "id": id,
        "revision": read.plan.revision,
        "name": plan.name,
        "goal": plan.goal,
        "standing": plan.standing,
        "state": overview.state_text,
        "notes": plan.notes,
        "phases": phases,
        "current_week": overview.current_week.map(|week| week + 1),
        "weeks_in_all": plan.weeks,
        "weeks": weeks,
        "ridden_besides": (!ridden_besides.is_empty()).then_some(ridden_besides),
        "workouts": workouts,
    })))
}
