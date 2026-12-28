//! One plan, opened: its head, its weeks and phases, and the days of the week that is shown
//! with their sessions. A plan is written in weeks and days, so it can be looked at and
//! changed whether it is followed or not; a followed one also has dates and, for each of its
//! sessions, the entry of the calendar that stands for it. One plan is open at a time.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use coach_core::model::{
    Id, LibraryWorkout, Plan, PlanDay, PlanSession, PlannedSession, PlannedWorkout, Record,
    SessionStatus, Standing, date_of,
};
use coach_store::{RIDDEN, Reader, Writer};
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider};
use crate::calendar::{CalendarCard, Moved, make_move, monday, session_card};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plan::{
    self, PlanProgress, Stands, WeekSum, asked, date_in, hours_text, numbers, week_sums, weeks_text,
};
use crate::preview::WorkoutPreview;
use crate::reply::{Reply, Watch};
use crate::ride::{in_hand, write_sparing};
use crate::view::format::{day, days as days_text, length, whole};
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
    /// What stands under its name: where it stands and its goal, "Following · week 3 of 17 ·
    /// Gran Fondo · Sat 3 Apr 2027 · in 101 days"; one that is not followed says its length
    /// too: "Not followed · 8 weeks · 5 to 8 h a week · no goal date".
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
    /// The days of it that take a session that is dragged: all of a plan that is not
    /// followed; of a followed one those from today on.
    pub drop_days: Vec<PlanDay>,
    /// What its bar says to a session held over it: "Hold to open week 6".
    pub hold_text: String,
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
    /// What the bar of a week that takes this day adds for a session of it held there:
    /// "drop to move to its Tuesday".
    pub bar_text: String,
}

/// The week that is shown, with its days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShownWeek {
    /// Which, from 1.
    pub week: u16,
    /// The week, with its days if it has dates: "Week 3 · 21 Dec to 27 Dec", "Week 6".
    pub heading_text: String,
    /// What is planned in it and, once ridden in, what was done: "2 h 20 of 7 h 20 · load
    /// 123", "7 h 20 · load 308". None for a week without a length.
    pub totals_text: Option<String>,
    /// Its phase and what that is for: "Restart: Back to riding."
    pub about_text: Option<String>,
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
    /// What a session of another day held over it says, if it has sessions already:
    /// "Sunday will hold both".
    pub holds_text: Option<String>,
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
    /// Its load as a card names it: "Est. load 72".
    pub load_label: Option<String>,
    /// The entry of the calendar that stands for it, with what can be done with that.
    pub card: Option<Box<CalendarCard>>,
    /// The day that entry stands on; None without one.
    pub calendar_date: Option<Date>,
    /// Why it has no entry, or where else it is: "Not on the calendar", "In the calendar on
    /// Thu 24 Dec". None if it is where the plan says, or the plan is not followed.
    pub calendar_text: Option<String>,
    /// What can be done with it in the plan.
    pub offers: Vec<Offer>,
    /// It can be dragged to another day or week: it was not ridden and is not being
    /// ridden.
    pub is_draggable: bool,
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

/// The Monday of a week of the plan on the calendar.
fn monday_in(plan: &Plan, week: u16) -> Option<Date> {
    match plan.standing {
        Standing::Followed { starts, from_week } => {
            date_of(starts, from_week, week, PlanDay::Monday)
        }
        Standing::NotFollowed | Standing::Stopped { .. } => None,
    }
}

/// What was ridden in a week.
#[derive(Debug, Clone, Copy, Default)]
struct Done {
    load: f64,
    time: Duration,
}

/// What was ridden in each week of the plan that has dates, by its Monday.
fn done_weeks(reader: &Reader<'_>, plan: &Plan) -> Result<BTreeMap<Date, Done>> {
    let mondays: Vec<Date> = (1..=plan.weeks)
        .filter_map(|week| monday_in(plan, week))
        .collect();
    let (Some(first), Some(last)) = (mondays.first(), mondays.last()) else {
        return Ok(BTreeMap::new());
    };
    let mut weeks: BTreeMap<Date, Done> = BTreeMap::new();
    for ride in reader.rides_between(*first, last.saturating_add(6.days()))? {
        let facts = &ride.data.facts;
        let week = weeks.entry(monday(facts.date)).or_default();
        week.load += facts.load.unwrap_or(0.0);
        week.time += Duration::from_secs(facts.timer_s.into());
    }
    Ok(weeks)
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
        .map(|(first, last)| days_text(first, last.saturating_add(6.days())));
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

pub(crate) fn item(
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
    // What was ridden stays as it is: the store refuses all of these then.
    let ridden = is_ridden.then_some(RIDDEN);
    let going = usize::from(entry.is_some_and(|row| row.data.status != SessionStatus::Done));
    Ok(PlanSessionItem {
        id,
        week: session.week,
        weekday: session.day,
        title: session.title.clone(),
        notes: session.notes.clone(),
        duration: numbers.duration,
        load: numbers.load,
        load_label: numbers
            .load_text
            .as_ref()
            .map(|load| format!("Est. load {load}")),
        load_text: numbers.load_text,
        workout,
        facts_text: facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        is_draggable: !reader.is_ridden(id)?
            && entry.is_none_or(|row| !in_hand(core).contains(&row.id)),
        card,
        calendar_date: entry.map(|row| row.data.date),
        calendar_text,
        offers: vec![
            Offer::to_ask(Action::Move, "Move").unless(ridden),
            Offer::to_ask(Action::ChooseWorkout, "Replace workout").unless(ridden),
            Offer::new(Action::Remove, "Remove", Command::RemovePlanSession { id })
                .asking(asked(
                    core,
                    going,
                    format!("Remove the session \"{}\" from the plan?", session.title),
                ))
                .unless(ridden),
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
    let entries = reader.entries_by_session(record.id)?;
    let skipped: BTreeSet<Id<PlanSession>> = entries
        .iter()
        .filter(|(_, row)| row.data.status == SessionStatus::Skipped)
        .map(|(slot, _)| *slot)
        .collect();
    let sums = week_sums(core, &rider, plan, &sessions, &skipped);
    let done = done_weeks(reader, plan)?;
    let current = match stands {
        Stands::Running(week) => Some(week),
        _ => None,
    };
    let weeks: Vec<PlanWeek> = (1..=plan.weeks)
        .zip(&sums)
        .map(|(week, sum)| {
            let monday = monday_in(plan, week);
            let monday_text = monday.map(|monday| monday.strftime("%-d %b").to_string());
            let done_load = monday.and_then(|monday| done.get(&monday).map(|done| done.load));
            let drop_days = drop_days(plan, week, today, stands.is_followed());
            PlanWeek {
                drop_days,
                ..plan_week(week, sum, monday, monday_text, done_load, current)
            }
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
    let shown_done = monday_in(plan, week).and_then(|monday| done.get(&monday).copied());
    let shown = shown_week(
        plan,
        week,
        today,
        items,
        &sums[usize::from(week) - 1],
        shown_done,
    );
    let hours_text = hours_text(&sums);
    let length = (!stands.is_followed()).then(|| (weeks_text(plan.weeks), hours_text.clone()));
    let (weeks_said, hours_said) = length.map_or((None, None), |(w, h)| (Some(w), h));
    let goal = plan::goal_line(today, plan).unwrap_or_else(|| "no goal date".to_owned());
    let facts = [
        Some(stands.text(plan.weeks)),
        weeks_said,
        hours_said,
        Some(goal),
    ];
    Ok(OpenedPlan {
        id: record.id,
        name: plan.name.clone(),
        facts_text: facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        is_followed: stands.is_followed(),
        state_text: stands.text(plan.weeks),
        progress: stands.progress(plan.weeks),
        weeks_text: weeks_text(plan.weeks),
        hours_text,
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
                bar_text: format!("drop to move to its {}", day_name(day)),
            })
            .collect(),
        weeks,
        highest_load,
        current_week: current.map(|week| usize::from(week) - 1),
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
        drop_days: Vec::new(),
        hold_text: format!("Hold to open week {week}"),
    }
}

fn drop_days(plan: &Plan, week: u16, today: Date, is_followed: bool) -> Vec<PlanDay> {
    let monday = monday_in(plan, week);
    PlanDay::ALL
        .into_iter()
        .filter(|day| {
            // A week of a followed plan that has no dates was left out of it.
            !is_followed
                || monday
                    .is_some_and(|monday| monday.saturating_add(day.after_monday().days()) >= today)
        })
        .collect()
}

/// "2 h 20 of 7 h 20 · load 123", or what is planned alone before anything was ridden.
fn totals_text(sum: &WeekSum, done: Option<Done>) -> Option<String> {
    let planned = (!sum.time.is_zero()).then(|| length(sum.time));
    match done.filter(|done| !done.time.is_zero()) {
        Some(done) => {
            let of = planned.map_or_else(String::new, |planned| format!(" of {planned}"));
            Some(format!(
                "{}{of} · load {}",
                length(done.time),
                whole(done.load)
            ))
        }
        // Sessions that only say how long they are have no load to tell.
        None => planned.map(|planned| match sum.load {
            load if load > 0.0 => format!("{planned} · load {}", whole(load)),
            _ => planned,
        }),
    }
}

fn shown_week(
    plan: &Plan,
    week: u16,
    today: Date,
    mut items: Vec<PlanSessionItem>,
    sum: &WeekSum,
    done: Option<Done>,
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
                holds_text: match sessions.len() {
                    0 => None,
                    1 => Some(format!("{} will hold both", day_name(day_of_week))),
                    _ => Some(format!("{} will hold them all", day_name(day_of_week))),
                },
                sessions,
            }
        })
        .collect();
    let phase = phase_of(plan, week);
    let heading_text = match first {
        Some(first) => format!(
            "Week {week} · {}",
            days_text(first, first.saturating_add(6.days()))
        ),
        None => format!("Week {week}"),
    };
    ShownWeek {
        week,
        heading_text,
        totals_text: totals_text(sum, done),
        about_text: phase.map(|phase| match &*phase.notes {
            "" => phase.name.clone(),
            notes => format!("{}: {notes}", phase.name),
        }),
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

/// Puts a workout of the library in the place of a session's. A title that was the name of
/// what was there follows.
pub(crate) fn with_workout(session: PlanSession, known: &Record<LibraryWorkout>) -> PlanSession {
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
    /// Nothing comes of it if it is on that day.
    pub fn move_plan_session(
        &self,
        id: Id<PlanSession>,
        week: u16,
        day: PlanDay,
    ) -> Reply<Option<Moved>> {
        self.submit(move |core| {
            let text = format!("Moved to {}, week {week}", day_name(day));
            make_move(core, id.to_string(), text, |writer| {
                edit_session(writer, id, |session| PlanSession {
                    week,
                    day,
                    ..session
                })
            })
        })
    }

    /// Takes a session out of a plan, and off the calendar what of it was not ridden.
    pub fn remove_plan_session(&self, id: Id<PlanSession>) -> Reply<()> {
        self.submit(move |core| write_sparing(core, |writer| writer.remove_plan_session(id)))
    }

    /// Puts a workout of the library in the place of a session's.
    pub fn replace_plan_session_workout(
        &self,
        id: Id<PlanSession>,
        workout: Id<LibraryWorkout>,
    ) -> Reply<()> {
        self.submit(move |core| {
            write_sparing(core, |writer| {
                let known = writer.get(workout)?;
                edit_session(writer, id, |session| with_workout(session, &known))
            })
        })
    }
}
