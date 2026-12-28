//! The plans: a list of them, each with where it stands and what can be done with it, and
//! the goals of those that are followed. One plan opened is in
//! [`open_plan`](crate::open_plan), following one in [`follow`](crate::follow).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use coach_core::model::{
    Id, Plan, PlanSession, Record, SessionStatus, Source, Standing, date_of, week_number,
};
use coach_store::Reader;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider};
use crate::calendar::{CardNumbers, session_numbers};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::reply::{Reply, Watch};
use crate::ride::{PLAN_RIDDEN, plans_ridden};
use crate::view::format::{count, day, day_of_year, length};
use crate::wire::Span;

/// The plans.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanState {
    /// Every plan, the followed ones first, else in the order they were made.
    pub plans: Arc<[PlanRow]>,
    /// The goals of the followed plans that are not over, the nearest first.
    pub goals: Vec<GoalLine>,
    /// What stands over them: "Goal", or "Goals".
    pub goals_title_text: String,
}

/// A plan in the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanRow {
    /// Which.
    pub id: Id<Plan>,
    /// Its name.
    pub name: String,
    /// What it works towards: "Gran Fondo · Sat 3 Apr 2027 · in 101 days". None without a
    /// goal.
    pub goal_text: Option<String>,
    /// How many weeks it has.
    pub weeks: u16,
    /// That in words: "17 weeks".
    pub weeks_text: String,
    /// The time of its weeks, from the least to the most: "2 h 30 to 10 h a week". None if
    /// no session says how long it is.
    pub hours_text: Option<String>,
    /// A bar for each week: its planned load as a share of the highest, 0 to 1.
    pub shape: Vec<f64>,
    /// It is on the calendar.
    pub is_followed: bool,
    /// Where it stands: "Not followed", "Following · week 3 of 17", "Begins Mon 4 Jan",
    /// "Finished" or "Stopped after week 5".
    pub state_text: String,
    /// How far along it is, while it runs.
    pub progress: Option<PlanProgress>,
    /// What to call its file when it is exported: "RVV 2027.json".
    pub file_name: String,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// How far along a followed plan is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanProgress {
    /// The week of the plan it is in, from 1.
    pub week: u16,
    /// The weeks it has.
    pub of_weeks: u16,
    /// The share of its weeks that have begun, 0 to 1.
    pub share: f64,
    /// That in words: "Week 3 of 17".
    pub text: String,
}

/// The goal of a followed plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalLine {
    /// Which plan.
    pub plan: Id<Plan>,
    /// The name of the goal.
    pub name: String,
    /// The name of its plan, if that is not the goal's name.
    pub plan_text: Option<String>,
    /// Its day.
    pub goal_date: Date,
    /// That in words: "Sat 3 Apr 2027".
    pub goal_date_text: String,
    /// Days until then.
    pub days_to_goal: i32,
    /// That in words: "today", "tomorrow", "in 101 days".
    pub days_to_goal_text: String,
    /// "Week 3 of 17", while the plan runs.
    pub week_text: Option<String>,
    /// Opens the plan.
    pub open: Offer,
}

/// Where a plan stands today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stands {
    NotFollowed,
    /// After this week of it.
    Stopped(u16),
    /// Followed from this Monday, which is to come.
    Begins(Date),
    /// In this week of it.
    Running(u16),
    /// Followed past its last week.
    Finished,
}

impl Stands {
    pub(crate) fn of(plan: &Plan, today: Date) -> Self {
        match plan.standing {
            Standing::NotFollowed => Self::NotFollowed,
            Standing::Stopped { after_week } => Self::Stopped(after_week),
            Standing::Followed { starts, from_week } => match week_number(starts, today) {
                None => Self::Begins(starts),
                Some(since) => {
                    let week = from_week.saturating_add(since - 1);
                    if week > plan.weeks {
                        Self::Finished
                    } else {
                        Self::Running(week)
                    }
                }
            },
        }
    }

    pub(crate) fn is_followed(self) -> bool {
        matches!(self, Self::Begins(_) | Self::Running(_) | Self::Finished)
    }

    pub(crate) fn text(self, weeks: u16) -> String {
        match self {
            Self::NotFollowed => "Not followed".to_owned(),
            Self::Stopped(week) => format!("Stopped after week {week}"),
            Self::Begins(starts) => format!("Begins {}", day(starts)),
            Self::Running(week) => format!("Following · week {week} of {weeks}"),
            Self::Finished => "Finished".to_owned(),
        }
    }

    pub(crate) fn progress(self, weeks: u16) -> Option<PlanProgress> {
        let Self::Running(week) = self else {
            return None;
        };
        Some(PlanProgress {
            week,
            of_weeks: weeks,
            share: f64::from(week) / f64::from(weeks),
            text: format!("Week {week} of {weeks}"),
        })
    }
}

/// The day of a week and a day of a plan on the calendar; none if the plan is not followed
/// or the week is left out of the following.
pub(crate) fn date_in(plan: &Plan, session: &PlanSession) -> Option<Date> {
    match plan.standing {
        Standing::Followed { starts, from_week } => {
            date_of(starts, from_week, session.week, session.day)
        }
        Standing::NotFollowed | Standing::Stopped { .. } => None,
    }
}

/// What a session of a plan amounts to for the rider: judged with the figures of its day if
/// it has one that is past, else with those of today.
pub(crate) fn numbers(
    core: &Core,
    rider: &Rider,
    session: &PlanSession,
    date: Option<Date>,
) -> CardNumbers {
    let entry = session.planned_on(date.unwrap_or(rider.today), None);
    session_numbers(core, &entry, rider)
}

/// The planned load and time of each week of a plan.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct WeekSum {
    pub(crate) load: f64,
    pub(crate) time: Duration,
}

/// The sums of the weeks of a plan, from week 1. `skipped` are the sessions left out of the
/// calendar on purpose: they count for nothing, as in the calendar's totals.
pub(crate) fn week_sums(
    core: &Core,
    rider: &Rider,
    plan: &Plan,
    sessions: &[Record<PlanSession>],
    skipped: &BTreeSet<Id<PlanSession>>,
) -> Vec<WeekSum> {
    let mut sums = vec![WeekSum::default(); plan.weeks.into()];
    for record in sessions
        .iter()
        .filter(|record| !skipped.contains(&record.id))
    {
        let session = &record.data;
        let Some(sum) = sums.get_mut(usize::from(session.week).saturating_sub(1)) else {
            continue;
        };
        let numbers = numbers(core, rider, session, date_in(plan, session));
        sum.load += numbers.load.unwrap_or(0.0);
        sum.time += numbers.duration.map_or(Duration::ZERO, |span| span.time());
    }
    sums
}

/// A time of a week in few words: "45 min", "2 h 30", "10 h".
fn hours(time: Duration) -> String {
    let minutes = (time.as_secs() + 30) / 60;
    match minutes % 60 {
        0 if minutes > 0 => format!("{} h", minutes / 60),
        _ => length(Duration::from_secs(minutes * 60)),
    }
}

/// The range of the weeks that have any time.
pub(crate) fn hours_text(sums: &[WeekSum]) -> Option<String> {
    let times = sums
        .iter()
        .map(|sum| sum.time)
        .filter(|time| !time.is_zero());
    let least = hours(times.clone().min()?);
    let most = hours(times.max()?);
    Some(if least == most {
        format!("{most} a week")
    } else {
        format!("{least} to {most} a week")
    })
}

fn shape(sums: &[WeekSum]) -> Vec<f64> {
    let highest = sums.iter().map(|sum| sum.load).fold(0.0, f64::max);
    sums.iter()
        .map(|sum| {
            if highest > 0.0 {
                sum.load / highest
            } else {
                0.0
            }
        })
        .collect()
}

pub(crate) fn weeks_text(weeks: u16) -> String {
    count(weeks.into(), "week", "weeks")
}

/// Days from one day to another.
pub(crate) fn days_between(from: Date, to: Date) -> i32 {
    from.until(to).map_or(0, |span| span.get_days())
}

/// How far off a day is that has not passed; none for one that has.
fn away_text(today: Date, date: Date) -> Option<String> {
    match days_between(today, date) {
        0 => Some("today".to_owned()),
        1 => Some("tomorrow".to_owned()),
        days if days > 1 => Some(format!("in {days} days")),
        _ => None,
    }
}

/// A day, and how far off it is: "Sat 3 Apr 2027 · in 101 days"; "was Sat 3 Apr 2027"
/// once it has passed.
pub(crate) fn goal_day_text(today: Date, date: Date) -> String {
    let day = day_of_year(date);
    if date < today {
        return format!("was {day}");
    }
    match away_text(today, date) {
        Some(away) => format!("{day} · {away}"),
        None => day,
    }
}

/// The goal of a plan in a line.
pub(crate) fn goal_line(today: Date, plan: &Plan) -> Option<String> {
    let goal = plan.goal.as_ref()?;
    Some(match goal.date {
        Some(date) => format!("{} · {}", goal.name, goal_day_text(today, date)),
        None => goal.name.clone(),
    })
}

/// A file name for a plan: its name without what a file system does not take.
pub(crate) fn file_name(name: &str) -> String {
    let is_kept = |letter: char| !letter.is_control() && !r#"/\:*?"<>|"#.contains(letter);
    let kept: String = name
        .chars()
        .map(|letter| if is_kept(letter) { letter } else { ' ' })
        .take(100)
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let kept = words.join(" ");
    // Hidden, or the folder itself, with dots before it.
    match kept.trim_start_matches(['.', ' ']) {
        "" => "plan.json".to_owned(),
        name => format!("{name}.json"),
    }
}

/// Refuses what would take these plans off the calendar while one of them is ridden.
pub(crate) fn spare_ridden(
    core: &Core,
    reader: &Reader<'_>,
    plans: impl IntoIterator<Item = Id<Plan>>,
) -> Result<()> {
    let ridden = plans_ridden(core, reader)?;
    if plans.into_iter().any(|plan| ridden.contains(&plan)) {
        return Err(AppError::NotNow(PLAN_RIDDEN));
    }
    Ok(())
}

/// What is said wherever entries of a plan are to leave the calendar, if it is mirrored to
/// intervals.icu: that they leave that too. `going` is how many of them are not done.
pub(crate) fn leaves_intervals_text(core: &Core, going: usize) -> Option<&'static str> {
    (going > 0 && core.sync.mirrors())
        .then_some("Those still to come are taken off intervals.icu too.")
}

/// How many entries of a plan are not done: those that leave the calendar with it.
pub(crate) fn going(reader: &Reader<'_>, id: Id<Plan>) -> Result<usize> {
    let rows = reader.sessions_of(id)?;
    let open = rows
        .iter()
        .filter(|row| row.data.status != SessionStatus::Done);
    Ok(open.count())
}

/// The question, with what it means for intervals.icu after it.
pub(crate) fn asked(core: &Core, going: usize, question: String) -> String {
    match leaves_intervals_text(core, going) {
        Some(there) => format!("{question} {there}"),
        None => question,
    }
}

/// What is asked before a plan is stopped: what will leave the calendar.
fn stop_question(core: &Core, reader: &Reader<'_>, record: &Record<Plan>) -> Result<String> {
    let going = going(reader, record.id)?;
    let what = match going {
        0 => "Nothing of it is left to take off the calendar.".to_owned(),
        1 => "The session of it that was not ridden leaves the calendar.".to_owned(),
        going => format!("Its {going} sessions that were not ridden leave the calendar."),
    };
    let question = format!(
        "Stop following \"{}\"? {what} What was ridden stays.",
        record.data.name
    );
    Ok(asked(core, going, question))
}

/// What can be done with a plan, apart from looking at it.
pub(crate) fn offers(
    core: &Core,
    reader: &Reader<'_>,
    record: &Record<Plan>,
) -> Result<Vec<Offer>> {
    let id = record.id;
    let name = &record.data.name;
    let following = if matches!(record.data.standing, Standing::Followed { .. }) {
        Offer::new(Action::Stop, "Stop following", Command::StopPlan { id })
            .asking(stop_question(core, reader, record)?)
    } else {
        let ask = Command::PreviewFollow {
            id,
            starts: None,
            ends_on_goal: false,
            from_week: None,
        };
        Offer::new(Action::Follow, "Follow…", ask)
    };
    Ok(vec![
        following,
        Offer::new(
            Action::Duplicate,
            "Duplicate",
            Command::DuplicatePlan { id, name: None },
        ),
        Offer::to_ask(Action::Rename, "Rename"),
        Offer::new(Action::Export, "Export", Command::ExportPlan { id }),
        Offer::new(Action::Delete, "Delete", Command::DeletePlan { id }).asking(asked(
            core,
            going(reader, id)?,
            format!(
                "Delete the plan \"{name}\"? Its workouts and the sessions that were not \
                 ridden go with it. What was ridden stays in the calendar."
            ),
        )),
    ])
}

fn row(core: &Core, reader: &Reader<'_>, rider: &Rider, record: &Record<Plan>) -> Result<PlanRow> {
    let plan = &record.data;
    let sessions = reader.plan_sessions_of(record.id)?;
    let sums = week_sums(core, rider, plan, &sessions, &BTreeSet::new());
    let stands = Stands::of(plan, rider.today);
    let open = Offer::new(Action::Open, "Open", Command::OpenPlan { id: record.id });
    let offers = std::iter::once(open)
        .chain(offers(core, reader, record)?)
        .collect();
    Ok(PlanRow {
        id: record.id,
        name: plan.name.clone(),
        goal_text: goal_line(rider.today, plan),
        weeks: plan.weeks,
        weeks_text: weeks_text(plan.weeks),
        hours_text: hours_text(&sums),
        shape: shape(&sums),
        is_followed: stands.is_followed(),
        state_text: stands.text(plan.weeks),
        progress: stands.progress(plan.weeks),
        file_name: file_name(&plan.name),
        offers,
    })
}

/// The goals of the followed plans that are today or later, the nearest first; those of one
/// day in the order of the plans.
fn goals(today: Date, plans: &[Record<Plan>]) -> Vec<GoalLine> {
    let mut goals: Vec<GoalLine> = plans
        .iter()
        .filter_map(|record| {
            let plan = &record.data;
            let stands = Stands::of(plan, today);
            let goal = plan.goal.as_ref().filter(|_| stands.is_followed())?;
            let date = goal.date?;
            Some(GoalLine {
                plan: record.id,
                name: goal.name.clone(),
                plan_text: (plan.name != goal.name).then(|| plan.name.clone()),
                goal_date: date,
                goal_date_text: day_of_year(date),
                days_to_goal: days_between(today, date),
                days_to_goal_text: away_text(today, date)?,
                week_text: stands.progress(plan.weeks).map(|progress| progress.text),
                open: Offer::new(Action::Open, "Open", Command::OpenPlan { id: record.id }),
            })
        })
        .collect();
    goals.sort_by_key(|goal| goal.goal_date);
    goals
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<PlanState> {
    let rider = core.rider(reader)?;
    let plans = reader.all::<Plan>()?;
    let rows = plans
        .iter()
        .map(|record| row(core, reader, &rider, record))
        .collect::<Result<Vec<_>>>()?;
    let goals = goals(rider.today, &plans);
    // The followed ones first, each in the order they were made.
    let mut rows = rows;
    rows.sort_by_key(|row| !row.is_followed);
    Ok(PlanState {
        goals_title_text: if goals.len() > 1 { "Goals" } else { "Goal" }.to_owned(),
        goals,
        plans: rows.into(),
    })
}

/// A plan's length as words and times, for whoever tells them elsewhere.
pub(crate) fn planned_time(sum: WeekSum) -> Span {
    Span::length(sum.time)
}

impl App {
    /// The plans.
    #[must_use]
    pub fn plan(&self) -> Watch<PlanState> {
        self.core().states.plan.watch()
    }

    /// A plan as a file: what is planned, without what became of it.
    pub fn export_plan(&self, id: Id<Plan>) -> Reply<String> {
        self.submit(move |core| {
            let plan = core.store.read(|reader| reader.export_plan(id))?;
            Ok(plan.to_json())
        })
    }

    /// Gives a plan another name.
    pub fn rename_plan(&self, id: Id<Plan>, name: String) -> Reply<()> {
        self.submit(move |core| {
            core.store
                .write(|writer| writer.edit(id, |plan| plan.name = name))?;
            Ok(())
        })
    }

    /// Makes a copy of a plan with its workouts and sessions, not followed, and says which
    /// it is. `name`: what to call it; by default its name with "(copy)".
    pub fn duplicate_plan(&self, id: Id<Plan>, name: Option<String>) -> Reply<Id<Plan>> {
        self.submit(move |core| {
            Ok(core
                .store
                .write(|writer| writer.duplicate_plan(Source::User, id, name))?)
        })
    }

    /// Deletes a plan with its workouts and the sessions that were not ridden. What was
    /// ridden stays in the calendar.
    pub fn delete_plan(&self, id: Id<Plan>) -> Reply<()> {
        self.submit(move |core| {
            core.store
                .read(|reader| Ok(spare_ridden(core, reader, [id])))??;
            Ok(core.store.write(|writer| writer.delete(id))?)
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_plan_s_file_has_its_name() {
        for (name, file) in [
            ("We Ride Flanders 160 km", "We Ride Flanders 160 km.json"),
            ("Été: 3/4 \"base\"", "Été 3 4 base.json"),
            ("../../.config", "config.json"),
            (" . ", "plan.json"),
            ("", "plan.json"),
        ] {
            assert_eq!(file_name(name), file);
        }
        assert_eq!(file_name(&"a".repeat(900)).len(), 105);
    }

    #[test]
    fn a_range_of_hours_is_told_in_few_words() {
        let weeks = |minutes: &[u64]| -> Vec<WeekSum> {
            minutes
                .iter()
                .map(|minutes| WeekSum {
                    load: 0.0,
                    time: Duration::from_secs(minutes * 60),
                })
                .collect()
        };
        for (minutes, text) in [
            (&[150_u64, 600, 0][..], Some("2 h 30 to 10 h a week")),
            (&[300, 300], Some("5 h a week")),
            (&[45], Some("45 min a week")),
            (&[0, 0], None),
            (&[], None),
        ] {
            assert_eq!(hours_text(&weeks(minutes)).as_deref(), text);
        }
    }

    #[test]
    fn a_plan_stands_by_the_weeks_that_have_passed() {
        let plan = Plan {
            weeks: 3,
            standing: Standing::Followed {
                starts: date(2027, 1, 4),
                from_week: 2,
            },
            ..Plan::default()
        };
        for (today, stands, text) in [
            (
                date(2027, 1, 3),
                Stands::Begins(date(2027, 1, 4)),
                "Begins Mon 4 Jan",
            ),
            (
                date(2027, 1, 4),
                Stands::Running(2),
                "Following · week 2 of 3",
            ),
            (
                date(2027, 1, 17),
                Stands::Running(3),
                "Following · week 3 of 3",
            ),
            (date(2027, 1, 18), Stands::Finished, "Finished"),
        ] {
            assert_eq!(Stands::of(&plan, today), stands);
            assert_eq!(stands.text(3), text);
        }
        assert_eq!(
            Stands::Running(2).progress(3).map(|p| (p.text, p.week)),
            Some(("Week 2 of 3".to_owned(), 2))
        );
        assert_eq!(Stands::Finished.progress(3), None);
    }
}
