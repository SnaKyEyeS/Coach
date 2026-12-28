//! One plan, opened: its head, its weeks and phases, and the days of the week that is shown
//! with their sessions. A plan is written in weeks and days, so it can be looked at and
//! changed whether it is followed or not; a followed one also has dates and, for each of its
//! sessions, the entry of the calendar that stands for it. One plan is open at a time.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use coach_core::model::{
    Id, LibraryWorkout, Plan, PlanDay, PlanSession, PlannedSession, PlannedWorkout, Record,
    SessionStatus, Standing, date_of,
};
use coach_store::{Reader, Writer};
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider};
use crate::calendar::{CalendarCard, monday, session_card};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plan::{
    self, PlanProgress, Stands, WeekSum, date_in, goal_day_text, hours_text, numbers, week_sums,
    weeks_text,
};
use crate::preview::WorkoutPreview;
use crate::reply::{Reply, Watch};
use crate::view::format::{day, days, whole};
use crate::wire::Span;

/// The plan that is open.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OpenPlanState {
    /// It; none if none is.
    pub plan: Option<Arc<OpenedPlan>>,
}

/// A plan as a whole, with one of its weeks in full.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenedPlan {
    /// Which.
    pub id: Id<Plan>,
    /// Its name.
    pub name: String,
    /// What stands at the head: the goal's name, or without one the plan's.
    pub title_text: String,
    /// The goal's day, and how far off it is: "Sat 3 Apr 2027 · in 101 days".
    pub goal_text: Option<String>,
    /// The goal's day and which week it is: "Sat 3 Apr 2027 · in 101 days · Week 3 of 17".
    pub facts_text: String,
    /// It is on the calendar.
    pub is_followed: bool,
    /// As in the list: see [`PlanRow`](crate::plan::PlanRow::state_text).
    pub state_text: String,
    /// How far along it is, while it runs.
    pub progress: Option<PlanProgress>,
    /// "17 weeks".
    pub weeks_text: String,
    /// "2 h 30 to 10 h a week".
    pub hours_text: Option<String>,
    /// Its rules and notes.
    pub notes: String,
    /// The first line of those, where there is no room for all.
    pub notes_start_text: String,
    /// What can be done with it. Stopping and deleting say what they ask first.
    pub offers: Vec<Offer>,
    /// What to call its file when it is exported.
    pub file_name: String,
    /// Its phases.
    pub phases: Vec<PhaseSpan>,
    /// Its weeks, from week 1.
    pub weeks: Vec<PlanWeek>,
    /// The highest load of a week, planned or done: where its bars reach the top.
    pub highest_load: f64,
    /// Which of the weeks is now, from 0; none unless the plan runs.
    pub current_week: Option<usize>,
    /// "Week 3 of 17", while the plan runs.
    pub week_text: Option<String>,
    /// The weeks a session can be moved to.
    pub move_weeks: Vec<MoveWeek>,
    /// The days a session can be moved to.
    pub move_days: Vec<MoveDay>,
    /// The week that is shown.
    pub week: ShownWeek,
}

/// A phase of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseSpan {
    /// Its name.
    pub name: String,
    /// What it is for.
    pub notes: String,
    /// Its first week, from 1.
    pub first_week: u16,
    /// Its last.
    pub last_week: u16,
    /// Its time in words: its days if it has dates, "7 Dec to 31 Jan", else its weeks,
    /// "Weeks 1 to 8".
    pub span_text: String,
}

/// A week of a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanWeek {
    /// Which, from 1.
    pub week: u16,
    /// "Week 3".
    pub label: String,
    /// Its Monday, if the plan is followed and the week is placed.
    pub monday_date: Option<Date>,
    /// That in words: "21 Dec".
    pub monday_text: Option<String>,
    /// The time of its sessions.
    pub planned_time: Span,
    /// Their load.
    pub planned_load: f64,
    /// That in words.
    pub planned_load_text: String,
    /// The load of every ride of its days; nothing for a week without dates.
    pub done_load: f64,
    /// That in words.
    pub done_load_text: String,
    /// It in a line: "Week 3 · 21 Dec · load 335 planned · 123 done".
    pub facts_text: String,
    /// It is the week it is.
    pub is_current: bool,
    /// Shows its days.
    pub open: Offer,
}

/// A week to move a session to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveWeek {
    /// Which, from 1.
    pub week: u16,
    /// "Week 3", with its Monday if it has one: "Week 3 · 21 Dec".
    pub label: String,
}

/// A day to move a session to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveDay {
    /// Which.
    pub weekday: PlanDay,
    /// "Tuesday".
    pub label: String,
}

/// The week that is shown, with its days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShownWeek {
    /// Which, from 1.
    pub week: u16,
    /// "This week", or "Week 15".
    pub title_text: String,
    /// The week, its phase and what that is for, in a line: "This week · Restart: Back to
    /// riding."
    pub head_text: String,
    /// The phase it is of; none between two.
    pub phase_name: Option<String>,
    /// What that is for.
    pub phase_notes: Option<String>,
    /// Its seven days, Monday first.
    pub days: Vec<PlanWeekDay>,
}

/// A day of the shown week.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanWeekDay {
    /// Which.
    pub weekday: PlanDay,
    /// "Tuesday".
    pub weekday_text: String,
    /// Its date, if the week is placed.
    pub date: Option<Date>,
    /// That in words: "Tue 22 Dec".
    pub date_text: Option<String>,
    /// It is the day it is.
    pub is_today: bool,
    /// It is over.
    pub is_past: bool,
    /// "Rest" for a day without sessions.
    pub empty_text: Option<String>,
    /// The plan's sessions of this day.
    pub sessions: Vec<PlanSessionItem>,
}

/// A session of the plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanSessionItem {
    /// Which.
    pub id: Id<PlanSession>,
    /// Its week, from 1.
    pub week: u16,
    /// Its day.
    pub weekday: PlanDay,
    /// Its name.
    pub title: String,
    /// Notes on it.
    pub notes: String,
    /// Its length.
    pub duration: Option<Span>,
    /// Its expected load.
    pub load: Option<f64>,
    /// That in words.
    pub load_text: Option<String>,
    /// What it is ridden by, as it is shown elsewhere.
    pub workout: Option<Arc<WorkoutPreview>>,
    /// Its length and load in a line: "1 h 10 · estimated load 72".
    pub facts_text: String,
    /// The entry of the calendar that stands for it, with what can be done with that.
    pub card: Option<Box<CalendarCard>>,
    /// Why it has no entry, or where else it is: "Not on the calendar", "In the calendar on
    /// Thu 24 Dec". None if it is where the plan says, or the plan is not followed.
    pub calendar_text: Option<String>,
    /// What can be done with it in the plan.
    pub offers: Vec<Offer>,
}

pub(crate) fn day_name(day: PlanDay) -> &'static str {
    match day {
        PlanDay::Monday => "Monday",
        PlanDay::Tuesday => "Tuesday",
        PlanDay::Wednesday => "Wednesday",
        PlanDay::Thursday => "Thursday",
        PlanDay::Friday => "Friday",
        PlanDay::Saturday => "Saturday",
        PlanDay::Sunday => "Sunday",
    }
}

/// The entries of the calendar that stand for the sessions of a plan: of a followed one
/// those of this following, of another what was ridden. Of two, the later.
fn entries(
    reader: &Reader<'_>,
    record: &Record<Plan>,
) -> Result<BTreeMap<Id<PlanSession>, Record<PlannedSession>>> {
    let starts = match record.data.standing {
        Standing::Followed { starts, .. } => Some(starts),
        Standing::NotFollowed | Standing::Stopped { .. } => None,
    };
    Ok(reader
        .sessions_of(record.id)?
        .into_iter()
        .filter(|row| {
            let planned_for = row.data.moved_from.unwrap_or(row.data.date);
            starts.is_none_or(|starts| planned_for >= starts)
        })
        .filter_map(|row| Some((row.data.slot?, row)))
        .collect())
}

/// The Monday of a week of the plan on the calendar.
fn monday_in(plan: &Plan, week: u16) -> Option<Date> {
    match plan.standing {
        Standing::Followed { starts, from_week } => {
            date_of(starts, from_week, week, PlanDay::Monday)
        }
        Standing::NotFollowed | Standing::Stopped { .. } => None,
    }
}

/// The load of the rides of each week of the plan that has dates.
fn done_loads(reader: &Reader<'_>, plan: &Plan) -> Result<BTreeMap<Date, f64>> {
    let mondays: Vec<Date> = (1..=plan.weeks)
        .filter_map(|week| monday_in(plan, week))
        .collect();
    let (Some(first), Some(last)) = (mondays.first(), mondays.last()) else {
        return Ok(BTreeMap::new());
    };
    let mut loads = BTreeMap::new();
    for ride in reader.rides_between(*first, last.saturating_add(6.days()))? {
        *loads.entry(monday(ride.data.facts.date)).or_insert(0.0) +=
            ride.data.facts.load.unwrap_or(0.0);
    }
    Ok(loads)
}

fn phase_of(plan: &Plan, week: u16) -> Option<&coach_core::model::Phase> {
    plan.phases
        .iter()
        .find(|phase| (phase.first_week..=phase.last_week).contains(&week))
}

fn phase_span(plan: &Plan, phase: &coach_core::model::Phase) -> PhaseSpan {
    // Of a phase that the following began within, the days of what was placed.
    let from = match plan.standing {
        Standing::Followed { from_week, .. } => phase.first_week.max(from_week),
        Standing::NotFollowed | Standing::Stopped { .. } => phase.first_week,
    };
    let dates = monday_in(plan, from)
        .zip(monday_in(plan, phase.last_week))
        .filter(|_| from <= phase.last_week)
        .map(|(first, last)| days(first, last.saturating_add(6.days())));
    let span_text = dates.unwrap_or_else(|| {
        if phase.first_week == phase.last_week {
            format!("Week {}", phase.first_week)
        } else {
            format!("Weeks {} to {}", phase.first_week, phase.last_week)
        }
    });
    PhaseSpan {
        name: phase.name.clone(),
        notes: phase.notes.clone(),
        first_week: phase.first_week,
        last_week: phase.last_week,
        span_text,
    }
}

/// The week that is shown unless one is asked for.
fn usual_week(plan: &Plan, stands: Stands) -> u16 {
    let week = match stands {
        Stands::Running(week) => week,
        Stands::Begins(_) => match plan.standing {
            Standing::Followed { from_week, .. } => from_week,
            _ => 1,
        },
        Stands::Finished => plan.weeks,
        Stands::Stopped(after) => after,
        Stands::NotFollowed => 1,
    };
    week.clamp(1, plan.weeks)
}

fn item(
    core: &Core,
    reader: &Reader<'_>,
    rider: &Rider,
    plan: &Plan,
    record: &Record<PlanSession>,
    entry: Option<&Record<PlannedSession>>,
) -> Result<PlanSessionItem> {
    let session = &record.data;
    let id = record.id;
    let date = date_in(plan, session);
    let numbers = numbers(core, rider, session, date);
    let workout = session
        .planned_on(date.unwrap_or(rider.today), None)
        .workout_by(rider.protocol)
        .map(|workout| {
            let judge = rider.judge_on(date.unwrap_or(rider.today).min(rider.today));
            core.preview(&workout, &judge)
        });
    let card = match entry {
        Some(row) => {
            let ride = match row.data.ride {
                Some(ride) => reader.find(ride)?,
                None => None,
            };
            Some(Box::new(session_card(core, row, ride.as_ref(), rider)))
        }
        None => None,
    };
    let is_followed = matches!(plan.standing, Standing::Followed { .. });
    let calendar_text = match (entry, date) {
        _ if !is_followed => None,
        (Some(row), Some(date)) if row.data.date != date => {
            Some(format!("In the calendar on {}", day(row.data.date)))
        }
        (Some(_), _) => None,
        (None, None) => Some("Before the first week that was followed".to_owned()),
        (None, Some(date)) if date < rider.today => None,
        (None, Some(_)) => Some("Not on the calendar".to_owned()),
    };
    let facts = [
        numbers.duration.as_ref().map(|span| span.text.clone()),
        numbers
            .load_text
            .as_ref()
            .map(|load| format!("estimated load {load}")),
    ];
    let is_ridden = is_followed && entry.is_some_and(|row| row.data.status == SessionStatus::Done);
    let move_offer = Offer::to_ask(Action::Move, "Move").unless(is_ridden.then_some(RIDDEN));
    Ok(PlanSessionItem {
        id,
        week: session.week,
        weekday: session.day,
        title: session.title.clone(),
        notes: session.notes.clone(),
        duration: numbers.duration,
        load: numbers.load,
        load_text: numbers.load_text,
        workout,
        facts_text: facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        card,
        calendar_text,
        offers: vec![
            move_offer,
            Offer::to_ask(Action::ChooseWorkout, "Replace workout"),
            Offer::new(Action::Remove, "Remove", Command::RemovePlanSession { id }).asking(
                format!("Remove the session \"{}\" from the plan?", session.title),
            ),
        ],
    })
}

/// A plan as a whole with `shown` as the week in full, or the week that is usual.
pub(crate) fn opened(
    core: &Core,
    reader: &Reader<'_>,
    record: &Record<Plan>,
    shown: Option<u16>,
) -> Result<OpenedPlan> {
    let plan = &record.data;
    let rider = core.rider(reader)?;
    let today = rider.today;
    let stands = Stands::of(plan, today);
    let sessions = reader.plan_sessions_of(record.id)?;
    let entries = entries(reader, record)?;
    let skipped: BTreeSet<Id<PlanSession>> = entries
        .iter()
        .filter(|(_, row)| row.data.status == SessionStatus::Skipped)
        .map(|(slot, _)| *slot)
        .collect();
    let sums = week_sums(core, &rider, plan, &sessions, &skipped);
    let done = done_loads(reader, plan)?;
    let current = match stands {
        Stands::Running(week) => Some(week),
        _ => None,
    };
    let weeks: Vec<PlanWeek> = (1..=plan.weeks)
        .zip(&sums)
        .map(|(week, sum)| {
            let monday = monday_in(plan, week);
            let monday_text = monday.map(|monday| monday.strftime("%-d %b").to_string());
            let done_load = monday.and_then(|monday| done.get(&monday).copied());
            plan_week(week, sum, monday, monday_text, done_load, current)
        })
        .collect();
    let highest_load = weeks
        .iter()
        .flat_map(|week| [week.planned_load, week.done_load])
        .fold(0.0, f64::max);
    let week = shown
        .unwrap_or_else(|| usual_week(plan, stands))
        .clamp(1, plan.weeks);
    let items = sessions
        .iter()
        .filter(|record| record.data.week == week)
        .map(|record| item(core, reader, &rider, plan, record, entries.get(&record.id)))
        .collect::<Result<Vec<_>>>()?;
    let shown = shown_week(plan, week, stands, today, items);
    let week_text = stands.progress(plan.weeks).map(|progress| progress.text);
    let goal_day = plan.goal.as_ref().and_then(|goal| goal.date);
    let goal_text = goal_day.map(|date| goal_day_text(today, date));
    let facts = [goal_text.as_deref(), week_text.as_deref()];
    let title_text = plan
        .goal
        .as_ref()
        .map_or_else(|| plan.name.clone(), |goal| goal.name.clone());
    Ok(OpenedPlan {
        id: record.id,
        name: plan.name.clone(),
        title_text,
        facts_text: facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        goal_text,
        is_followed: stands.is_followed(),
        state_text: stands.text(),
        progress: stands.progress(plan.weeks),
        weeks_text: weeks_text(plan.weeks),
        hours_text: hours_text(&sums),
        notes_start_text: plan.notes.lines().next().unwrap_or_default().to_owned(),
        notes: plan.notes.clone(),
        offers: plan::offers(core, reader, record)?,
        file_name: plan::file_name(&plan.name),
        phases: plan
            .phases
            .iter()
            .map(|phase| phase_span(plan, phase))
            .collect(),
        move_weeks: weeks
            .iter()
            .map(|week| MoveWeek {
                week: week.week,
                label: match &week.monday_text {
                    Some(monday) => format!("{} · {monday}", week.label),
                    None => week.label.clone(),
                },
            })
            .collect(),
        move_days: PlanDay::ALL
            .into_iter()
            .map(|day| MoveDay {
                weekday: day,
                label: day_name(day).to_owned(),
            })
            .collect(),
        weeks,
        highest_load,
        current_week: current.map(|week| usize::from(week) - 1),
        week_text,
        week: shown,
    })
}

fn plan_week(
    week: u16,
    sum: &WeekSum,
    monday: Option<Date>,
    monday_text: Option<String>,
    done_load: Option<f64>,
    current: Option<u16>,
) -> PlanWeek {
    let label = format!("Week {week}");
    let planned_load_text = whole(sum.load);
    let done_load = done_load.unwrap_or(0.0);
    let mut facts_text = label.clone();
    if let Some(monday) = &monday_text {
        facts_text.push_str(&format!(" · {monday}"));
    }
    facts_text.push_str(&format!(" · load {planned_load_text} planned"));
    if done_load > 0.0 {
        facts_text.push_str(&format!(" · {} done", whole(done_load)));
    }
    PlanWeek {
        week,
        label,
        monday_date: monday,
        monday_text,
        planned_time: plan::planned_time(*sum),
        planned_load: sum.load.round(),
        planned_load_text,
        done_load: done_load.round(),
        done_load_text: whole(done_load),
        facts_text,
        is_current: current == Some(week),
        open: Offer::new(Action::Open, "Open", Command::OpenPlanWeek { week }),
    }
}

fn shown_week(
    plan: &Plan,
    week: u16,
    stands: Stands,
    today: Date,
    mut items: Vec<PlanSessionItem>,
) -> ShownWeek {
    let first = monday_in(plan, week);
    let days = PlanDay::ALL
        .into_iter()
        .map(|day_of_week| {
            let date = first.map(|first| first.saturating_add(day_of_week.after_monday().days()));
            let sessions: Vec<PlanSessionItem>;
            (sessions, items) = items
                .drain(..)
                .partition(|session| session.weekday == day_of_week);
            PlanWeekDay {
                weekday: day_of_week,
                weekday_text: day_name(day_of_week).to_owned(),
                date,
                date_text: date.map(day),
                is_today: date == Some(today),
                is_past: date.is_some_and(|date| date < today),
                empty_text: sessions.is_empty().then(|| "Rest".to_owned()),
                sessions,
            }
        })
        .collect();
    let phase = phase_of(plan, week);
    let title_text = if stands == Stands::Running(week) {
        "This week".to_owned()
    } else {
        format!("Week {week}")
    };
    let of_phase = phase.map(|phase| match &*phase.notes {
        "" => format!(" · {}", phase.name),
        notes => format!(" · {}: {notes}", phase.name),
    });
    ShownWeek {
        week,
        head_text: format!("{title_text}{}", of_phase.unwrap_or_default()),
        title_text,
        phase_name: phase.map(|phase| phase.name.clone()),
        phase_notes: phase.map(|phase| phase.notes.clone()),
        days,
    }
}

/// Shows the open plan as it is now; it is closed if it is not there any more.
pub(crate) fn refresh(core: &Core) {
    let open = core.states.open_plan.latest();
    let Some(open) = &open.plan else { return };
    let (id, week) = (open.id, open.week.week);
    let read = core.store.read(|reader| {
        Ok(reader
            .find(id)?
            .map(|record| opened(core, reader, &record, Some(week)))
            .transpose())
    });
    match read {
        Ok(Ok(plan)) => core.states.open_plan.publish(OpenPlanState {
            plan: plan.map(Arc::new),
        }),
        // What was shown stays.
        Ok(Err(error)) => core.notice(error.to_string()),
        Err(error) => core.notice(error.to_string()),
    }
}

/// Why a session that was ridden cannot be moved.
pub(crate) const RIDDEN: &str = "It has been ridden: it stays where it is.";

/// Refuses to move a session of a plan to another week or day once it was ridden in the
/// present following.
pub(crate) fn refuse_moving_ridden(
    reader: &Reader<'_>,
    id: Id<PlanSession>,
    week: u16,
    day: PlanDay,
) -> Result<()> {
    let Some(session) = reader.find(id)? else {
        return Ok(());
    };
    if (session.data.week, session.data.day) == (week, day) {
        return Ok(());
    }
    let Some(record) = reader.find(session.data.plan)? else {
        return Ok(());
    };
    let is_followed = matches!(record.data.standing, Standing::Followed { .. });
    let entries = entries(reader, &record)?;
    let is_ridden = entries
        .get(&id)
        .is_some_and(|row| row.data.status == SessionStatus::Done);
    if is_followed && is_ridden {
        return Err(AppError::Conflict(RIDDEN.to_owned()));
    }
    Ok(())
}

/// Puts a workout of the library in the place of a session's. A title that was the name of
/// what was there follows.
fn with_workout(session: PlanSession, known: &Record<LibraryWorkout>) -> PlanSession {
    let old = session
        .workout
        .as_ref()
        .map(|planned| planned.workout.name.as_str())
        .or(session.test.map(|test| test.name()));
    let title = if old == Some(&*session.title) {
        known.data.workout.name.clone()
    } else {
        session.title.clone()
    };
    PlanSession {
        title,
        workout: Some(PlannedWorkout::from(known)),
        test: None,
        duration_s: None,
        ..session
    }
}

fn edit_session(
    writer: &mut Writer<'_>,
    id: Id<PlanSession>,
    change: impl FnOnce(PlanSession) -> PlanSession,
) -> std::result::Result<(), coach_store::Error> {
    let record = writer.get(id)?;
    writer.change_plan_session(id, change(record.data), Some(record.revision))?;
    Ok(())
}

impl App {
    /// The plan that is open.
    #[must_use]
    pub fn open_plan_state(&self) -> Watch<OpenPlanState> {
        self.core().states.open_plan.watch()
    }

    /// Any plan as a whole, without opening it.
    pub fn plan_overview(&self, id: Id<Plan>) -> Reply<OpenedPlan> {
        self.submit(move |core| {
            core.store.read(|reader| {
                let record = reader.get(id)?;
                Ok(opened(core, reader, &record, None))
            })?
        })
    }

    /// Opens a plan, until [`close_plan`](Self::close_plan): the week it is in, else the
    /// first or last of it.
    pub fn open_plan(&self, id: Id<Plan>) -> Reply<()> {
        self.submit(move |core| {
            let plan = core.store.read(|reader| {
                let record = reader.get(id)?;
                Ok(opened(core, reader, &record, None))
            })??;
            core.states.open_plan.publish(OpenPlanState {
                plan: Some(Arc::new(plan)),
            });
            Ok(())
        })
    }

    /// Puts it away.
    pub fn close_plan(&self) -> Reply<()> {
        self.submit(|core| {
            core.states.open_plan.publish(OpenPlanState::default());
            Ok(())
        })
    }

    /// Shows another week of the open plan.
    pub fn open_plan_week(&self, week: u16) -> Reply<()> {
        self.submit(move |core| {
            let open = core.states.open_plan.latest();
            let Some(open) = &open.plan else {
                return Err(AppError::NotNow("No plan is open."));
            };
            if !(1..=open.weeks.len()).contains(&usize::from(week)) {
                return Err(AppError::Conflict(
                    "That is not a week of the plan.".to_owned(),
                ));
            }
            let id = open.id;
            let plan = core.store.read(|reader| {
                let record = reader.get(id)?;
                Ok(opened(core, reader, &record, Some(week)))
            })??;
            core.states.open_plan.publish(OpenPlanState {
                plan: Some(Arc::new(plan)),
            });
            Ok(())
        })
    }

    /// Puts a session of a plan on another week or day. One that was ridden stays.
    pub fn move_plan_session(&self, id: Id<PlanSession>, week: u16, day: PlanDay) -> Reply<()> {
        self.submit(move |core| {
            core.store
                .read(|reader| Ok(refuse_moving_ridden(reader, id, week, day)))??;
            core.store.write(|writer| {
                edit_session(writer, id, |session| PlanSession {
                    week,
                    day,
                    ..session
                })
            })?;
            Ok(())
        })
    }

    /// Takes a session out of a plan, and off the calendar what of it was not ridden.
    pub fn remove_plan_session(&self, id: Id<PlanSession>) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| writer.remove_plan_session(id))?;
            Ok(())
        })
    }

    /// Puts a workout of the library in the place of a session's.
    pub fn replace_plan_session_workout(
        &self,
        id: Id<PlanSession>,
        workout: Id<LibraryWorkout>,
    ) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| {
                let known = writer.get(workout)?;
                edit_session(writer, id, |session| with_workout(session, &known))
            })?;
            Ok(())
        })
    }
}
