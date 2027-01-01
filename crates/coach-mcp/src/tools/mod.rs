//! The tools: their list, and what every one of them needs.
//!
//! A tool is a function from a [`Call`] to a JSON result, and an entry in
//! [`all`] with its name, what the rider reads while it runs, what the coach is
//! told of it and the shape of its arguments.

mod calendar;
mod live;
mod log;
mod plans;
mod proposals;
mod rider;
mod rides;

pub use proposals::Standing;
use std::fmt::Display;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use coach_app_core::{App, AppError};
use coach_store::Reader;
use jiff::civil::Date;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tokio_util::sync::CancellationToken;

use crate::ServeOptions;

pub(crate) use calendar::{find_workout, session};
pub(crate) use plans::{active_plan, plan_names};
pub(crate) use rider::rider_today;

/// One call of a tool.
pub(crate) struct Call {
    pub(crate) app: App,
    pub(crate) options: Arc<ServeOptions>,
    /// Cancelled when the client gives the call up.
    pub(crate) cancelled: CancellationToken,
    /// Cancelled when the server stops.
    pub(crate) stopped: CancellationToken,
    pub(crate) arguments: Value,
}

impl Call {
    /// The arguments as the tool takes them.
    pub(crate) fn arguments<T: DeserializeOwned>(&self) -> Result<T, ToolError> {
        serde_path_to_error::deserialize(&self.arguments).map_err(|error| {
            let path = error.path().to_string();
            let problem = error.into_inner();
            if path == "." {
                ToolError(format!("invalid arguments: {problem}"))
            } else {
                ToolError(format!("invalid arguments: {path}: {problem}"))
            }
        })
    }

    /// The day it is for the app.
    pub(crate) fn today(&self) -> Date {
        self.app.calendar().latest().today
    }
}

/// What a tool did.
pub(crate) struct Done {
    pub(crate) result: Value,
    /// For the record: "ok", or what became of a proposal.
    pub(crate) outcome: String,
}

impl From<Value> for Done {
    fn from(result: Value) -> Self {
        Self {
            result,
            outcome: "ok".to_owned(),
        }
    }
}

/// Why a tool did not do it, in words for the coach.
#[derive(Debug)]
pub(crate) struct ToolError(pub(crate) String);

impl ToolError {
    pub(crate) fn new(message: impl Display) -> Self {
        Self(message.to_string())
    }
}

/// Only what cannot hold a path or an address of a device is passed on.
impl From<AppError> for ToolError {
    fn from(error: AppError) -> Self {
        use coach_store::Error as Store;
        match &error {
            // The coach is a program's reader: it keeps the check's own words.
            AppError::Store(
                inner @ (Store::Invalid { .. }
                | Store::NotFound { .. }
                | Store::Stale { .. }
                | Store::NotPending(_)
                | Store::Duplicate { .. }
                | Store::Ridden
                | Store::DoneStays
                | Store::CannotLink
                | Store::GoalNotAfterStart { .. }
                | Store::Setting(_)),
            ) => Self(inner.to_string()),
            AppError::File { problems, .. } => Self(problems.to_string()),
            // Every other refusal says what it is: its words are made for a reader, and
            // hold neither a path nor a library's own text.
            _ => Self(error.to_string()),
        }
    }
}

/// Reads the store for a tool, on a thread that may wait: it may be held for seconds, by a
/// page that is made or by another program that writes, and a tool runs on a thread that all of
/// the app's tasks share.
pub(crate) async fn read<T: Send + 'static>(
    app: &App,
    look: impl FnOnce(&Reader<'_>) -> Result<T, coach_store::Error> + Send + 'static,
) -> Result<T, ToolError> {
    let store = app.store().clone();
    let looked = spawn_blocking(move || store.read(look)).await;
    // A defect in it is this call's alone.
    let read = looked.map_err(|_| AppError::Closed)?;
    Ok(read.map_err(AppError::from)?)
}

type Running = Pin<Box<dyn Future<Output = Result<Done, ToolError>> + Send>>;

/// A tool.
pub(crate) struct Tool {
    pub(crate) name: &'static str,
    /// What the rider reads while it runs.
    pub(crate) label: &'static str,
    /// What the coach is told of it.
    pub(crate) description: &'static str,
    /// Whether it can change anything.
    pub(crate) writes: bool,
    /// What the rider reads once it has worked.
    pub(crate) done: &'static str,
    /// What he reads of it after the coach's answer, among what the coach looked at;
    /// `None` for a tool that changes something or only helps him to write.
    pub(crate) seen: Option<&'static str>,
    /// The JSON schema of its arguments.
    pub(crate) schema: fn() -> Value,
    pub(crate) run: fn(Call) -> Running,
}

/// A tool as a client of the server names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolInfo {
    /// Its name.
    pub name: &'static str,
    /// What the rider reads while it runs.
    pub label: &'static str,
    /// What he reads once it has worked.
    pub done: &'static str,
    /// Whether it can change anything.
    pub writes: bool,
}

/// Every tool there is.
#[must_use]
pub fn tools() -> Vec<ToolInfo> {
    all()
        .iter()
        .map(|tool| ToolInfo {
            name: tool.name,
            label: tool.label,
            done: tool.done,
            writes: tool.writes,
        })
        .collect()
}

/// Where a call stands, for the words the rider reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolState {
    /// Under way. A proposal's call lasts until the rider has answered, so
    /// this is also where it says that it waits for him.
    Running,
    /// It has worked.
    Done,
    /// It could not do it.
    Failed,
}

/// What the rider reads of a call of the tool of this name.
#[must_use]
pub fn tool_label(name: &str, state: ToolState) -> String {
    let Some(tool) = find(name) else {
        return another_s(name, state);
    };
    let (running, done) = (tool.label, tool.done);
    match state {
        ToolState::Running => running.to_owned(),
        ToolState::Done => done.to_owned(),
        // Without "(waiting for you)": nothing is waited for any more.
        ToolState::Failed => {
            let what = running.split_once(" (").map_or(running, |(what, _)| what);
            format!("{what}: it did not work")
        }
    }
}

/// The same of a tool that is not the app's, which an agent may have of its own: it is said to
/// be another, by its own name where it has one.
fn another_s(name: &str, state: ToolState) -> String {
    // What stands for one without a name.
    let named = match name {
        "" | "other" => String::new(),
        name => format!(": {name}"),
    };
    match state {
        ToolState::Running => format!("Using another tool{named}"),
        ToolState::Done => format!("Used another tool{named}"),
        ToolState::Failed => format!("Using another tool{named}: it did not work"),
    }
}

/// What the coach looked at when he called the tool of this name, to be said after his
/// answer: "your calendar". None for a tool that changes something or only helps him to
/// write.
#[must_use]
pub fn tool_seen(name: &str) -> Option<&'static str> {
    find(name).and_then(|tool| tool.seen)
}

pub(crate) fn find(name: &str) -> Option<&'static Tool> {
    all().iter().find(|tool| tool.name == name)
}

/// The schema of an object with these properties.
pub(crate) fn object(properties: Value, required: &[&str]) -> Value {
    let properties = match properties {
        Value::Object(properties) => properties,
        _ => Map::new(),
    };
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

pub(crate) fn nothing() -> Value {
    object(json!({}), &[])
}

pub(crate) fn date_schema(description: &str) -> Value {
    json!({"type": "string", "format": "date", "description": description})
}

/// A day in the arguments, with a message that says how to write one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Day(pub(crate) Date);

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        match text.parse() {
            Ok(date) if text.len() == 10 => Ok(Self(date)),
            _ => Err(D::Error::custom(format!(
                "must be a day like 2026-12-31, not \"{text}\""
            ))),
        }
    }
}

/// The days of a period: `from` to `to`, both included, at most `most` of them.
/// Missing ends are `before` days before and `after` days after today.
pub(crate) fn period(
    today: Date,
    from: Option<Day>,
    to: Option<Day>,
    (before, after): (i64, i64),
    most: i64,
) -> Result<(Date, Date), ToolError> {
    use jiff::ToSpan as _;
    let shift = |date: Date, days: i64| date.saturating_add(days.days());
    let (first, last) = match (from, to) {
        (Some(from), Some(to)) => (from.0, to.0),
        (Some(from), None) => (from.0, shift(from.0, before + after)),
        (None, Some(to)) => (shift(to.0, -(before + after)), to.0),
        (None, None) => (shift(today, -before), shift(today, after)),
    };
    if first > last {
        return Err(ToolError::new(format!(
            "from ({first}) is after to ({last})"
        )));
    }
    let days = first
        .until(last)
        .map_or(i64::MAX, |span| i64::from(span.get_days()) + 1);
    if days > most {
        return Err(ToolError::new(format!(
            "the period has {days} days; ask for at most {most} at a time"
        )));
    }
    Ok((first, last))
}

/// A number with one digit after the point: more only costs the reader.
pub(crate) fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Leaves out what is not there.
pub(crate) fn without_nulls(mut value: Value) -> Value {
    if let Value::Object(fields) = &mut value {
        fields.retain(|_, value| !value.is_null());
    }
    value
}

macro_rules! tool {
    ($function:path) => {
        |call| Box::pin($function(call))
    };
}

/// Every tool, reading first.
#[expect(clippy::too_many_lines, reason = "one entry for each tool")]
pub(crate) fn all() -> &'static [Tool] {
    &[
        Tool {
            name: "get_rider",
            label: "Looking at your figures",
            done: "Looked at your figures",
            seen: Some("your figures"),
            description: "The rider's profile on a date (default today): weight, FTP, heart-rate \
                          figures with the day each was set, power and heart-rate zones, the bike, \
                          the next FTP test.",
            writes: false,
            schema: || object(json!({"date": date_schema("Default today.")}), &[]),
            run: tool!(rider::get_rider),
        },
        Tool {
            name: "get_calendar",
            label: "Reading your calendar",
            done: "Read your calendar",
            seen: Some("your calendar"),
            description: "Planned sessions (status, id, revision, workout steps) and rides done, \
                          day by day with weekly totals. Default: last week and the three from \
                          this one on. At most 92 days.",
            writes: false,
            schema: calendar::period_schema,
            run: tool!(calendar::get_calendar),
        },
        Tool {
            name: "list_rides",
            label: "Looking through your rides",
            done: "Looked through your rides",
            seen: Some("your rides"),
            description: "Ride summaries of a period (default the last 90 days), the latest first, \
                          paged.",
            writes: false,
            schema: rides::list_schema,
            run: tool!(rides::list_rides),
        },
        Tool {
            name: "get_ride",
            label: "Studying a ride",
            done: "Studied a ride",
            seen: Some("a ride"),
            description: "One ride in detail: figures, the efforts against the plan, time in \
                          zones, and what the rider says: their effort (1 very easy to 10 \
                          maximal), how it felt (from best to worst: Strong, Good, Normal, \
                          Poor, Weak) and their note. With \
                          series_points, power, heart rate, cadence and target over time, \
                          averaged over step_s seconds.",
            writes: false,
            schema: || {
                object(
                    json!({
                        "id": {"type": "string", "description": "Id from list_rides or get_calendar."},
                        "series_points": {"type": "integer", "minimum": 0, "maximum": 300,
                                          "description": "Default 0: no series."},
                    }),
                    &["id"],
                )
            },
            run: tool!(rides::get_ride),
        },
        Tool {
            name: "get_fitness",
            label: "Looking at your fitness",
            done: "Looked at your fitness",
            seen: Some("your fitness"),
            description: "Daily load, fitness (42 days), fatigue (7 days), form and its zone \
                          over a period (default the last 42 days), from the rides in this app, \
                          and where they go if the followed plans are ridden as written.",
            writes: false,
            schema: calendar::period_schema,
            run: tool!(rides::get_fitness),
        },
        Tool {
            name: "get_power_curve",
            label: "Looking at your best powers",
            done: "Looked at your best powers",
            seen: Some("your best powers"),
            description: "Best average power by duration over a period (default the last 90 days), \
                          from the rides in this app.",
            writes: false,
            schema: calendar::period_schema,
            run: tool!(rides::get_power_curve),
        },
        Tool {
            name: "list_plans",
            label: "Looking at your plans",
            done: "Looked at your plans",
            seen: Some("your plans"),
            description: "The training plans: id, name, weeks, goal and standing (not_followed; \
                          followed, from a Monday with a first week; or stopped after a week). \
                          Only followed plans are on the calendar.",
            writes: false,
            schema: nothing,
            run: tool!(plans::list_plans),
        },
        Tool {
            name: "get_plan",
            label: "Reading a plan",
            done: "Read a plan",
            seen: Some("a plan"),
            description: "One plan as a whole: goal, standing, notes, phases, the codes of its \
                          workouts, and week by week its sessions (id, revision, day, workout, \
                          load) with what each is on the calendar (date, status, ride), if it is. \
                          Ask for one week (from_week = to_week) to see the steps too.",
            writes: false,
            schema: plans::get_plan_schema,
            run: tool!(plans::get_plan),
        },
        Tool {
            name: "list_workouts",
            label: "Looking through the workouts",
            done: "Looked through the workouts",
            seen: Some("the workouts"),
            description: "The workout library, paged; filter by text (name, code or tag) or tag.",
            writes: false,
            schema: || {
                object(
                    json!({
                        "text": {"type": "string"},
                        "tag": {"type": "string"},
                        "offset": {"type": "integer", "minimum": 0},
                        "limit": {"type": "integer", "minimum": 1, "maximum": 100},
                    }),
                    &[],
                )
            },
            run: tool!(calendar::list_workouts),
        },
        Tool {
            name: "get_workout",
            label: "Reading a workout",
            done: "Read a workout",
            seen: Some("a workout"),
            description: "A library workout as its JSON tree, by id or by code.",
            writes: false,
            schema: || {
                object(
                    json!({"id": {"type": "string"}, "code": {"type": "string"}}),
                    &[],
                )
            },
            run: tool!(calendar::get_workout),
        },
        Tool {
            name: "get_format",
            label: "Reading a file format",
            done: "Read a file format",
            seen: None,
            description: "How a workout or a plan is written, with an example. Read it before \
                          writing one.",
            writes: false,
            schema: || {
                object(
                    json!({"kind": {"type": "string", "enum": ["workout", "plan"]}}),
                    &["kind"],
                )
            },
            run: tool!(calendar::get_format),
        },
        Tool {
            name: "check_workout",
            label: "Checking a workout",
            done: "Checked a workout",
            seen: None,
            description: "Dry run of a workout: every mistake with its place, or its duration, \
                          load and time in zones for this rider. Changes nothing.",
            writes: false,
            schema: || object(json!({"workout": {"type": "object"}}), &["workout"]),
            run: tool!(calendar::check_workout),
        },
        Tool {
            name: "list_proposals",
            label: "Looking at the proposals",
            done: "Looked at the proposals",
            seen: Some("the proposals"),
            description: "Proposals that wait for the rider, and recent ones with their outcome \
                          and the rider's comment.",
            writes: false,
            schema: nothing,
            run: tool!(proposals::list_proposals),
        },
        Tool {
            name: "get_coach_log",
            label: "Reading the coaching log",
            done: "Read the coaching log",
            seen: Some("the coaching log"),
            description: "The coaching log of a period (default the last 60 days), the latest \
                          first.",
            writes: false,
            schema: log::list_schema,
            run: tool!(log::get_coach_log),
        },
        Tool {
            name: "get_live_ride",
            label: "Following your ride",
            done: "Followed your ride",
            seen: Some("your ride"),
            description: "The ride in progress: step, power, heart rate, time in zones. Refused \
                          unless the rider has turned live following on.",
            writes: false,
            schema: nothing,
            run: tool!(live::get_live_ride),
        },
        Tool {
            name: "propose",
            label: "Proposing a change (waiting for you)",
            done: "Proposed a change",
            seen: None,
            description: "Put one proposal to the rider: a reason in a sentence or two and a list \
                          of changes, all applied or none. The call returns when the rider has answered: \
                          accepted, declined (with any comment), applied (the rider lets you make this \
                          kind without asking) or pending (see list_proposals). Always asked: \
                          what removes something, follow_plan, stop_plan, set_profile, \
                          set_setting. Each change is an object with one field.\n\
                          On the calendar only (the plan stays as written):\n\
                          create_session {date, title?, workout?, test?, duration_s?, notes?}\n\
                          change_session {id, date?, title?, workout?, test?, duration_s?, notes?}\n\
                          move_session {id, to}\n\
                          remove_session {id}\n\
                          link_ride {id, ride_id}: says a ride brought in from a file, not \
                          linked to any session, was the session id; always asked\n\
                          Plans (weeks from 1, days \"monday\" to \"sunday\"):\n\
                          follow_plan {id, starts?, ends_on_goal?, from_week?}: starts is a \
                          Monday, or give ends_on_goal: true\n\
                          stop_plan {id}\n\
                          duplicate_plan {id, name?}\n\
                          change_plan {id, name?, goal?, weeks?, phases?, notes?}\n\
                          remove_plan {id}\n\
                          add_plan_session {plan_id, week, day, title?, workout?, test?, \
                          duration_s?, notes?}\n\
                          change_plan_session {id, week?, day?, title?, workout?, test?, \
                          duration_s?, notes?}: also moves it\n\
                          remove_plan_session {id}\n\
                          Library and rider:\n\
                          create_workout {workout, code?, plan_id?}\n\
                          replace_workout {id, workout, code?}\n\
                          remove_workout {id}\n\
                          set_profile {value: {ftp_w|weight_kg|max_heart_rate_bpm|...: n}, from?, note?}\n\
                          set_setting {key, value}\n\
                          Changes to what exists take revision? too. workout is a library id or \
                          code, or a whole workout; test: \"ftp\" is an FTP test by the rider's \
                          protocol; without either a new session needs title.",
            writes: true,
            schema: proposals::propose_schema,
            run: tool!(proposals::propose),
        },
        Tool {
            name: "propose_plan",
            label: "Proposing a plan (waiting for you)",
            done: "Proposed a plan",
            seen: None,
            description: "Propose a whole plan (weeks and days, goal, phases, workouts, sessions) \
                          in the plan format of get_format. A new plan is not put on the calendar \
                          unless `follow` is given, which always asks the rider. With \
                          replaces_plan_id it takes that plan's place, which always asks: the \
                          plan stays followed if it is, and its sessions not ridden are placed \
                          anew (leave follow out then); what was ridden stays. Same answers as \
                          propose.",
            writes: true,
            schema: proposals::propose_plan_schema,
            run: tool!(proposals::propose_plan),
        },
        Tool {
            name: "add_log_entry",
            label: "Writing in the coaching log",
            done: "Wrote in the coaching log",
            seen: None,
            description: "A dated note in your own coaching log: what was decided and why. No \
                          approval needed. At most 2000 characters, not about a future day. The first paragraph of your latest note is what the \
                          rider reads on the home screen for two weeks: make it one or two plain \
                          sentences to the rider (what went well, or what changes next), without \
                          headings or lists. After an empty line, write what you want to \
                          remember.",
            writes: true,
            schema: log::add_schema,
            run: tool!(log::add_log_entry),
        },
    ]
}
