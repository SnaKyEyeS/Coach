//! The calendar, the plans and the library of workouts.

use std::collections::HashMap;

use coach_app_core::calendar::{CalendarCard, CardNumbers};
use coach_app_core::preview::WorkoutPreview;
use coach_app_core::{App, AppError};
use coach_core::ftp_test::FtpProtocol;
use coach_core::model::settings::FTP_TEST;
use coach_core::model::{Id, LibraryWorkout, Plan, PlannedSession, Record, Standing};
use coach_core::workout::Workout;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, Day, Done, ToolError, date_schema, object, period, tenth, without_nulls};
use crate::formats;

/// Most days of the calendar in one answer.
const MOST_DAYS: i64 = 92;
/// Most weeks of a plan in one answer.
const MOST_WEEKS: usize = 60;
/// Workouts in an answer, unless asked for more.
const WORKOUTS: usize = 30;
const MOST_WORKOUTS: usize = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Period {
    from: Option<Day>,
    to: Option<Day>,
}

pub(super) fn period_schema() -> Value {
    object(
        json!({"from": date_schema("First day."), "to": date_schema("Last day.")}),
        &[],
    )
}

fn numbers(numbers: &CardNumbers) -> Value {
    without_nulls(json!({
        "duration_s": numbers.duration.as_ref().map(|time| time.s),
        "distance_m": numbers.distance_m.map(f64::round),
        "average_heart_rate_bpm": numbers.average_heart_rate.map(f64::round),
        "normalized_power_w": numbers.normalized_power_w.map(f64::round),
        "load": numbers.load.map(f64::round),
    }))
}

/// The steps of a workout, a line each: "3 × 12 min · Sweet spot · 167–175 W".
fn lines(preview: &WorkoutPreview) -> Vec<String> {
    preview
        .lines
        .iter()
        .map(|line| {
            let mut text = line.length.clone();
            for part in [Some(&line.cue), Some(&line.target), line.cadence.as_ref()] {
                if let Some(part) = part.filter(|part| !part.is_empty()) {
                    text += " · ";
                    text += part;
                }
            }
            text
        })
        .collect()
}

/// What a workout amounts to for the rider, briefly.
async fn summary(app: &App, workout: &Workout) -> Value {
    let base = json!({"name": workout.name, "duration_s": workout.duration().as_secs()});
    let Ok(check) = app.check_workout(workout.to_json()).await else {
        return base;
    };
    without_nulls(json!({
        "name": workout.name,
        "duration_s": workout.duration().as_secs(),
        "load": check.preview.load.map(f64::round),
        "steps": lines(&check.preview),
        "problem": check.preview.problem,
    }))
}

/// How the rider rides an FTP test that a session asks for.
fn chosen_protocol(app: &App) -> FtpProtocol {
    let chosen = app.settings().latest().get(&FTP_TEST);
    FtpProtocol::from_setting(&chosen.unwrap_or_default())
}

async fn card(app: &App, card: &CalendarCard) -> Result<Value, ToolError> {
    let mut value = json!({
        "status": card.status,
        "title": card.title,
        "session_id": card.session,
        "ride_id": card.ride,
        "planned": card.planned.as_ref().map(numbers),
        "numbers": numbers(&card.numbers),
        "moved_from": card.moved_from,
        "notes": (!card.notes.is_empty()).then_some(&card.notes),
    });
    if let Some(id) = card.session {
        let session = app.planned_session(id).await?;
        value["revision"] = session.revision.into();
        value["plan_id"] = json!(session.data.plan);
        // What was ridden tells of itself; what is to do is told in full.
        if card.ride.is_none()
            && let Some(workout) = session.data.workout_by(chosen_protocol(app))
        {
            value["workout"] = summary(app, &workout).await;
        }
        value["test"] = json!(session.data.test);
    }
    Ok(without_nulls(value))
}

pub(super) async fn get_calendar(call: Call) -> Result<Done, ToolError> {
    let Period { from, to } = call.arguments()?;
    let today = call.today();
    let (first, last) = period(today, from, to, (7, 20), MOST_DAYS)?;
    let mut weeks = Vec::new();
    for week in call.app.weeks_between(first, last).await? {
        let mut days = Vec::new();
        for day in week
            .days
            .iter()
            .filter(|day| (first..=last).contains(&day.date))
        {
            if day.cards.is_empty() {
                continue;
            }
            let mut cards = Vec::new();
            for one in &day.cards {
                cards.push(card(&call.app, one).await?);
            }
            days.push(json!({"date": day.date, "weekday": day.date.strftime("%a").to_string(), "entries": cards}));
        }
        let totals = &week.totals;
        weeks.push(json!({
            "monday": week.monday,
            "planned_duration_s": totals.planned_time.s,
            "planned_load": totals.planned_load.round(),
            "done_duration_s": totals.done_time.s,
            "done_load": totals.done_load.round(),
            "done_distance_m": totals.done_distance_m.round(),
            "days": days,
        }));
    }
    Ok(json!({"today": today, "from": first, "to": last, "weeks": weeks}).into())
}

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
                "name": plan.data.name,
                "goal": plan.data.goal,
                "weeks": plan.data.weeks,
                "is_followed": is_followed(&plan.data),
            }))
        })
        .collect();
    Ok(json!({"today": call.today(), "plans": plans}).into())
}

fn stored_plans(app: &App) -> Result<Vec<Record<Plan>>, ToolError> {
    let plans = app.store().read(|reader| reader.all::<Plan>());
    Ok(plans.map_err(AppError::from)?)
}

fn is_followed(plan: &Plan) -> bool {
    matches!(plan.standing, Standing::Followed { .. })
}

async fn plan_value(app: &App, id: Id<Plan>) -> Result<Value, ToolError> {
    let overview = app.plan_overview(id).await?;
    let goal = stored_plans(app)?
        .into_iter()
        .find(|plan| plan.id == id)
        .and_then(|plan| plan.data.goal);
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
    let weeks: Vec<Value> = overview
        .weeks
        .iter()
        .take(MOST_WEEKS)
        .map(|week| {
            without_nulls(json!({
                "week": week.week,
                "monday": week.monday_date,
                "planned_duration_s": week.planned_time.s,
                "planned_load": week.planned_load.round(),
                "done_load": week.done_load.round(),
            }))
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
    Ok(without_nulls(json!({
        "id": id,
        "name": overview.name,
        "goal": goal,
        "state": overview.state_text,
        "notes": overview.notes,
        "phases": phases,
        "current_week": overview.current_week.map(|week| week + 1),
        "weeks_in_all": overview.weeks.len(),
        "weeks": weeks,
        "workouts": workouts,
    })))
}

/// The plans that are followed, for the resource: one as it is, several in a list.
pub(crate) async fn active_plan(app: &App) -> Result<Value, ToolError> {
    let mut plans = Vec::new();
    for plan in stored_plans(app)? {
        if is_followed(&plan.data) {
            plans.push(plan_value(app, plan.id).await?);
        }
    }
    Ok(match plans.len() {
        0 => json!({"note": "No plan is followed."}),
        1 => plans.remove(0),
        _ => json!({"plans": plans}),
    })
}

pub(super) async fn get_plan(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        id: Id<Plan>,
    }
    let Arguments { id } = call.arguments()?;
    Ok(plan_value(&call.app, id).await?.into())
}

pub(super) async fn list_workouts(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        text: Option<String>,
        tag: Option<String>,
        #[serde(default)]
        offset: usize,
        limit: Option<usize>,
    }
    let arguments: Arguments = call.arguments()?;
    let library = call.app.library().latest();
    let filter = coach_app_core::library::LibraryFilter {
        text: arguments.text.unwrap_or_default(),
        source: None,
        tag: arguments.tag,
    };
    let found: Vec<_> = library.filtered(&filter).collect();
    let limit = arguments.limit.unwrap_or(WORKOUTS).clamp(1, MOST_WORKOUTS);
    let workouts: Vec<Value> = found
        .iter()
        .skip(arguments.offset)
        .take(limit)
        .map(|card| {
            without_nulls(json!({
                "id": card.id,
                "revision": card.revision,
                "code": card.code,
                "name": card.name,
                "tags": card.tags,
                "plan_id": card.plan.as_ref().map(|plan| plan.id),
                "duration_s": card.preview.duration.s,
                "load": card.preview.load.map(f64::round),
            }))
        })
        .collect();
    Ok(json!({
        "total": found.len(),
        "offset": arguments.offset,
        "workouts": workouts,
        "tags": library.tags,
    })
    .into())
}

/// The library workout that goes by an identifier or a code.
pub(crate) fn find_workout(app: &App, reference: &str) -> Result<Id<LibraryWorkout>, ToolError> {
    let library = app.library().latest();
    if let Ok(id) = reference.parse::<Id<LibraryWorkout>>() {
        return Ok(id);
    }
    let found: Vec<_> = library
        .workouts
        .iter()
        .filter(|card| {
            card.code
                .as_deref()
                .is_some_and(|code| code.eq_ignore_ascii_case(reference))
        })
        .collect();
    match found.as_slice() {
        [one] => Ok(one.id),
        [] => Err(ToolError::new(format!(
            "there is no workout with the code \"{reference}\""
        ))),
        several => Err(ToolError::new(format!(
            "several workouts have the code \"{reference}\": give the id, one of {}",
            several
                .iter()
                .map(|card| card.id.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

pub(super) async fn get_workout(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        id: Option<Id<LibraryWorkout>>,
        code: Option<String>,
    }
    let id = match call.arguments()? {
        Arguments {
            id: Some(id),
            code: None,
        } => id,
        Arguments {
            id: None,
            code: Some(code),
        } => find_workout(&call.app, &code)?,
        _ => return Err(ToolError::new("give either id or code")),
    };
    let stored = call.app.library_workout(id).await?;
    let summary = summary(&call.app, &stored.data.workout).await;
    let workout: Value = serde_json::to_value(&stored.data.workout).map_err(ToolError::new)?;
    Ok(without_nulls(json!({
        "id": stored.id,
        "revision": stored.revision,
        "code": stored.data.code,
        "plan_id": stored.data.plan,
        "workout": workout,
        "for_this_rider": summary,
    }))
    .into())
}

pub(super) async fn get_format(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Kind {
        Workout,
        Plan,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        kind: Kind,
    }
    let Arguments { kind } = call.arguments()?;
    let text = match kind {
        Kind::Workout => formats::WORKOUT,
        Kind::Plan => formats::PLAN,
    };
    Ok(json!({"format": text}).into())
}

pub(super) async fn check_workout(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        workout: Value,
    }
    let Arguments { workout } = call.arguments()?;
    let result = match call.app.check_workout(workout.to_string()).await {
        Ok(check) => {
            let preview = &check.preview;
            let zones: Vec<Value> = preview
                .power_zones
                .iter()
                .filter(|zone| zone.time.s > 0.0)
                .map(|zone| {
                    json!({"zone": zone.zone, "time_s": zone.time.s, "share": tenth(f64::from(zone.share))})
                })
                .collect();
            without_nulls(json!({
                "ok": preview.problem.is_none(),
                "duration_s": check.workout.duration().as_secs(),
                "load": preview.load.map(f64::round),
                "power_zones": zones,
                "steps": lines(preview),
                "problem": preview.problem,
            }))
        }
        Err(coach_app_core::AppError::File { problems, .. }) => {
            let problems: Vec<Value> = problems
                .all()
                .iter()
                .map(|one| json!({"place": one.path, "problem": one.message}))
                .collect();
            json!({"ok": false, "problems": problems})
        }
        Err(error) => return Err(error.into()),
    };
    Ok(result.into())
}

/// A session in full, as the store has it.
pub(crate) async fn session(
    app: &App,
    id: Id<PlannedSession>,
) -> Result<coach_app_core::wire::Stored<PlannedSession>, ToolError> {
    Ok(app.planned_session(id).await?)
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
