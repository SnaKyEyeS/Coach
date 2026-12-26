//! The plans, and the one that is followed: its goal, its phases and how its weeks
//! went.

use std::sync::Arc;

use coach_core::model::{GoalEvent, Id, Phase, Plan, PlannedSession, Record};
use coach_store::Reader;
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::calendar::{Week, WeekTotals, monday, weeks};
use crate::command::Command;
use crate::error::Result;
use crate::offer::{Action, Offer};
use crate::reply::{Reply, Watch};
use crate::view::format::days;

/// The plans.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanState {
    /// Every plan, in the order they were made.
    pub plans: Arc<[PlanCard]>,
    /// The one that is followed.
    pub active: Option<Arc<PlanOverview>>,
}

/// A plan in a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanCard {
    /// Which.
    pub id: Id<Plan>,
    /// Its name.
    pub name: String,
    /// What it works towards.
    pub goal: Option<GoalEvent>,
    /// The day of the goal in words, and how far off it is. None without a goal.
    pub goal_text: Option<String>,
    /// No longer followed.
    pub is_archived: bool,
    /// What to call its file when it is exported: "RVV 2027.json".
    pub file_name: String,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// A plan as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanOverview {
    /// Which.
    pub id: Id<Plan>,
    /// Its name.
    pub name: String,
    /// What it works towards.
    pub goal: Option<GoalEvent>,
    /// Days until the goal; negative once it is over.
    pub days_to_goal: Option<i32>,
    /// The event's day in words, and how far off it is: "Sat 3 Apr 2027 · in 101 days".
    pub goal_text: Option<String>,
    /// The day of the goal and which week it is, in a line: "Sat 3 Apr 2027 · in 101 days ·
    /// Week 3 of 17". Empty without either.
    pub facts_text: String,
    /// Its rules and notes.
    pub notes: String,
    /// The first line of those, where there is no room for all.
    pub notes_start_text: String,
    /// Its phases with their weeks.
    pub phases: Vec<PhaseSpan>,
    /// Its weeks.
    pub weeks: Vec<PlanWeek>,
    /// The highest load of a week, planned or done: where its bars reach the top.
    pub highest_load: f64,
    /// Which of the weeks is now, from 0; none before and after the plan.
    pub current_week: Option<usize>,
    /// That in words: "Week 3 of 17".
    pub week_text: Option<String>,
    /// The same.
    pub current_week_text: Option<String>,
}

/// A phase of a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseSpan {
    /// The phase.
    pub phase: Phase,
    /// Its name.
    pub name: String,
    /// What it is for.
    pub notes: String,
    /// Its first day.
    pub start_date: Date,
    /// Its last day.
    pub end_date: Date,
    /// Both in words: "21 Dec to 3 Jan".
    pub dates_text: String,
    /// The first of its weeks, from 0.
    pub first_week: usize,
    /// The last of its weeks. A week belongs to the phase of its Monday.
    pub last_week: usize,
}

/// A week of a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanWeek {
    /// Its Monday.
    pub monday: Date,
    /// That day in words: "21 Dec".
    pub label: String,
    /// The same as `monday`.
    pub monday_date: Date,
    /// That day in words: "21 Dec".
    pub monday_text: String,
    /// Planned and done. What was done counts every ride of the week.
    pub totals: WeekTotals,
    /// It in a line: "21 Dec · load 335 planned · 123 done".
    pub facts_text: String,
    /// Shows its days: see [`PlanWeekState`](crate::plan_week::PlanWeekState).
    pub open: Offer,
}

/// The first and the last day a plan says anything about.
fn span(plan: &Plan, sessions: &[Record<PlannedSession>]) -> Option<(Date, Date)> {
    let days = sessions.iter().map(|session| session.data.date);
    let phases = plan
        .phases
        .iter()
        .flat_map(|phase| [phase.start, phase.end]);
    let goal = plan.goal.iter().map(|goal| goal.date);
    let days: Vec<Date> = days.chain(phases).chain(goal).collect();
    Some((*days.iter().min()?, *days.iter().max()?))
}

fn days_between(from: Date, to: Date) -> i32 {
    from.until(to).map_or(0, |span| span.get_days())
}

/// A day, and how far off it is.
fn goal_text(today: Date, date: Date) -> String {
    let day = date.strftime("%a %-d %b %Y");
    match days_between(today, date) {
        0 => format!("{day} · today"),
        1 => format!("{day} · tomorrow"),
        days if days > 1 => format!("{day} · in {days} days"),
        _ => day.to_string(),
    }
}

/// The line about a week: what was planned, and what was done as soon as there is any.
fn week_text(week: &Week) -> String {
    let totals = &week.totals;
    let mut text = format!(
        "{} · load {} planned",
        week.monday.strftime("%-d %b"),
        totals.planned_load_text
    );
    if totals.done_time.s > 0.0 {
        text.push_str(&format!(" · {} done", totals.done_load_text));
    }
    text
}

/// The plan as a whole; `None` if it says nothing about any day.
pub(crate) fn overview(
    core: &Core,
    reader: &Reader<'_>,
    record: &Record<Plan>,
) -> Result<Option<PlanOverview>> {
    let plan = &record.data;
    let sessions = reader.sessions_of(record.id)?;
    let Some((first, last)) = span(plan, &sessions) else {
        return Ok(None);
    };
    let today = core.today();
    let start = monday(first);
    let week_of = |date: Date| usize::try_from(days_between(start, date) / 7).unwrap_or(0);
    let count = u8::try_from(week_of(last) + 1).unwrap_or(u8::MAX);
    let weeks: Vec<PlanWeek> = weeks(core, reader, start, count)?
        .into_iter()
        .map(|week| PlanWeek {
            facts_text: week_text(&week),
            label: week.monday.strftime("%-d %b").to_string(),
            monday_date: week.monday,
            monday_text: week.monday.strftime("%-d %b").to_string(),
            open: Offer::new(
                Action::Open,
                "Open",
                Command::OpenPlanWeek {
                    date: Some(week.monday),
                },
            ),
            monday: week.monday,
            totals: week.totals,
        })
        .collect();
    let phases = plan
        .phases
        .iter()
        .map(|phase| {
            let begins_on = monday(phase.start);
            let first_week = week_of(if begins_on == phase.start {
                phase.start
            } else {
                begins_on.saturating_add(7.days())
            });
            PhaseSpan {
                name: phase.name.clone(),
                notes: phase.notes.clone(),
                start_date: phase.start,
                end_date: phase.end,
                dates_text: days(phase.start, phase.end),
                phase: phase.clone(),
                first_week,
                last_week: week_of(phase.end).max(first_week),
            }
        })
        .collect();
    let loads = weeks
        .iter()
        .flat_map(|w| [w.totals.planned_load, w.totals.done_load]);
    let highest_load = loads.fold(0.0, f64::max);
    let is_now = (start..=last).contains(&today);
    let week_text = is_now.then(|| format!("Week {} of {}", week_of(today) + 1, weeks.len()));
    let goal_day = plan.goal.as_ref().map(|goal| goal_text(today, goal.date));
    let facts = [goal_day.as_deref(), week_text.as_deref()];
    Ok(Some(PlanOverview {
        facts_text: facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        notes_start_text: plan.notes.lines().next().unwrap_or_default().to_owned(),
        id: record.id,
        name: plan.name.clone(),
        days_to_goal: plan
            .goal
            .as_ref()
            .map(|goal| days_between(today, goal.date)),
        goal_text: goal_day,
        goal: plan.goal.clone(),
        notes: plan.notes.clone(),
        phases,
        current_week: is_now.then(|| week_of(today)),
        current_week_text: week_text.clone(),
        week_text,
        weeks,
        highest_load,
    }))
}

/// The plan that is followed: of those not archived the one under way, or that
/// begins next, or else the one that ended last.
fn active(today: Date, reader: &Reader<'_>, plans: &[Record<Plan>]) -> Result<Option<usize>> {
    let mut best: Option<((u8, i32), usize)> = None;
    for (index, record) in plans.iter().enumerate() {
        let sessions = reader.sessions_of(record.id)?;
        let Some((first, last)) = span(&record.data, &sessions) else {
            continue;
        };
        if record.data.is_archived {
            continue;
        }
        let rank = if last < today {
            (2, days_between(last, today))
        } else if first > today {
            (1, days_between(today, first))
        } else {
            // Of two under way, the one that ends first.
            (0, days_between(today, last))
        };
        if best.is_none_or(|(known, _)| rank < known) {
            best = Some((rank, index));
        }
    }
    Ok(best.map(|(_, index)| index))
}

/// The plan that is followed, as a whole.
pub(crate) fn followed(core: &Core, reader: &Reader<'_>) -> Result<Option<PlanOverview>> {
    let plans = reader.all::<Plan>()?;
    match active(core.today(), reader, &plans)? {
        Some(index) => overview(core, reader, &plans[index]),
        None => Ok(None),
    }
}

/// The plan that is followed, and its days.
pub(crate) struct Followed {
    pub(crate) id: Id<Plan>,
    pub(crate) first: Date,
    pub(crate) last: Date,
}

/// Which plan is followed; none if none is.
pub(crate) fn followed_days(core: &Core, reader: &Reader<'_>) -> Result<Option<Followed>> {
    let plans = reader.all::<Plan>()?;
    let Some(index) = active(core.today(), reader, &plans)? else {
        return Ok(None);
    };
    let plan = &plans[index];
    let sessions = reader.sessions_of(plan.id)?;
    Ok(span(&plan.data, &sessions).map(|(first, last)| Followed {
        id: plan.id,
        first,
        last,
    }))
}

/// A file name for a plan: its name without what a file system does not take.
fn file_name(name: &str) -> String {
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

/// What can be done with a plan.
fn offers(id: Id<Plan>, plan: &Plan) -> Vec<Offer> {
    let archive = |is_archived| Command::ArchivePlan { id, is_archived };
    vec![
        Offer::new(Action::Export, "Export", Command::ExportPlan { id }),
        if plan.is_archived {
            Offer::new(Action::TakeUpAgain, "Take up again", archive(false))
        } else {
            let about = "Its sessions stay in the calendar.".to_owned();
            Offer {
                about_text: Some(about),
                ..Offer::new(Action::PutAside, "Put aside", archive(true))
            }
        },
        Offer::new(Action::Delete, "Delete", Command::DeletePlan { id }).asking(format!(
            "Delete the plan \"{}\"? Its workouts and the sessions still to do go with it. What \
             was ridden or left out stays in the calendar.",
            plan.name
        )),
    ]
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<PlanState> {
    let plans = reader.all::<Plan>()?;
    let today = core.today();
    let active = match active(today, reader, &plans)? {
        Some(index) => overview(core, reader, &plans[index])?,
        None => None,
    };
    Ok(PlanState {
        active: active.map(Arc::new),
        plans: plans
            .into_iter()
            .map(|record| PlanCard {
                file_name: file_name(&record.data.name),
                offers: offers(record.id, &record.data),
                goal_text: record
                    .data
                    .goal
                    .as_ref()
                    .map(|goal| goal_text(today, goal.date)),
                id: record.id,
                name: record.data.name,
                goal: record.data.goal,
                is_archived: record.data.is_archived,
            })
            .collect(),
    })
}

impl App {
    /// The plans.
    #[must_use]
    pub fn plan(&self) -> Watch<PlanState> {
        self.core().states.plan.watch()
    }

    /// Any plan as a whole; `None` if it says nothing about any day.
    pub fn plan_overview(&self, id: Id<Plan>) -> Reply<Option<PlanOverview>> {
        self.submit(move |core| {
            core.store.read(|reader| {
                let plan = reader.get(id)?;
                Ok(overview(core, reader, &plan))
            })?
        })
    }

    /// A plan as a file: what is planned, without what became of it.
    pub fn export_plan(&self, id: Id<Plan>) -> Reply<String> {
        self.submit(move |core| {
            let plan = core.store.read(|reader| reader.export_plan(id))?;
            Ok(plan.to_json())
        })
    }

    /// Puts a plan aside, or takes it up again. Its sessions stay in the calendar.
    pub fn archive_plan(&self, id: Id<Plan>, is_archived: bool) -> Reply<()> {
        self.submit(move |core| {
            core.store
                .write(|writer| writer.edit(id, |plan| plan.is_archived = is_archived))?;
            Ok(())
        })
    }

    /// Deletes a plan with its workouts and the sessions still to do. Those done or
    /// skipped stay.
    pub fn delete_plan(&self, id: Id<Plan>) -> Reply<()> {
        self.submit(move |core| Ok(core.store.write(|writer| writer.delete(id))?))
    }
}

#[cfg(test)]
mod tests {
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
}
