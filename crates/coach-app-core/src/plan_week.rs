//! A week of the plan that is followed, opened to look at: its days with the cards the
//! calendar has. One is open at a time, whichever weeks the calendar shows meanwhile.

use coach_core::model::{Change, Id, Plan};
use coach_store::Reader;
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::calendar::{Day, WeekTotals, monday, weeks};
use crate::error::{AppError, Result};
use crate::plan;
use crate::reply::{Reply, Watch};
use crate::view::format::days;

/// The week that is open.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanWeekState {
    /// It; none if none is.
    pub week: Option<OpenWeek>,
}

/// A week of the plan with its days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenWeek {
    /// Its Monday.
    pub monday_date: Date,
    /// Which one: "This week", or its days: "15 Mar to 21 Mar".
    pub title_text: String,
    /// Where in the plan: "Week 15 of 17".
    pub place_text: String,
    /// The phase it is of; none between two.
    pub phase_name: Option<String>,
    /// What that is for.
    pub phase_notes: Option<String>,
    /// The week, its phase and what that is for, in a line: "This week · Restart: Back to riding
    /// four times a week."; of another one with its place: "1 Feb to 7 Feb · Week 9 of 17 ·
    /// Build: ..."
    pub head_text: String,
    /// Its days with their sessions and rides, as in the calendar.
    pub days: Vec<Day>,
    /// What it adds up to.
    pub totals: WeekTotals,
}

/// The week with this day in it, or that of today; `None` if it is none of the plan's.
fn week(core: &Core, reader: &Reader<'_>, date: Option<Date>) -> Result<Option<OpenWeek>> {
    let today = core.today();
    let Some(plan) = plan::followed(core, reader)? else {
        return Ok(None);
    };
    let last = plan.weeks.len().saturating_sub(1);
    let index = match date {
        Some(date) => {
            let monday = monday(date);
            plan.weeks
                .iter()
                .position(|week| week.monday_date == monday)
        }
        // Before the plan its first week, and after it its last.
        None if plan
            .weeks
            .first()
            .is_some_and(|week| today < week.monday_date) =>
        {
            Some(0)
        }
        None => Some(plan.current_week.unwrap_or(last)),
    };
    let Some((index, shown)) = index.and_then(|index| Some((index, plan.weeks.get(index)?))) else {
        return Ok(None);
    };
    let first = shown.monday_date;
    let Some(week) = weeks(core, reader, first, 1)?.pop() else {
        return Ok(None);
    };
    let mut phases = plan.phases.iter();
    let phase = phases.find(|phase| (phase.first_week..=phase.last_week).contains(&index));
    let title_text = if first == monday(today) {
        "This week".to_owned()
    } else {
        days(first, first.saturating_add(6.days()))
    };
    let place_text = format!("Week {} of {}", index + 1, plan.weeks.len());
    let which = if first == monday(today) {
        title_text.clone()
    } else {
        format!("{title_text} · {place_text}")
    };
    let of_phase = phase.map(|phase| match &*phase.notes {
        "" => format!(" · {}", phase.name),
        notes => format!(" · {}: {notes}", phase.name),
    });
    Ok(Some(OpenWeek {
        head_text: format!("{which}{}", of_phase.unwrap_or_default()),
        title_text,
        place_text,
        phase_name: phase.map(|phase| phase.name.clone()),
        phase_notes: phase.map(|phase| phase.notes.clone()),
        monday_date: first,
        days: week.days,
        totals: week.totals,
    }))
}

/// Shows the open week as it is now; it is closed if the plan does not have it any more.
pub(crate) fn refresh(core: &Core) {
    let open = core.states.plan_week.latest();
    let Some(open) = &open.week else { return };
    let date = Some(open.monday_date);
    match core.store.read(|reader| Ok(week(core, reader, date))) {
        Ok(Ok(week)) => core.states.plan_week.publish(PlanWeekState { week }),
        // What was shown stays.
        Ok(Err(error)) => core.notice(error.to_string()),
        Err(error) => core.notice(error.to_string()),
    }
}

/// Whether a proposal with these changes is about the plan that is followed: about it, its
/// sessions or its workouts, a session put into its time, or a plan in its place. A change of
/// a session that is not there any more tells nothing.
pub(crate) fn is_about_plan(core: &Core, reader: &Reader<'_>, changes: &[Change]) -> Result<bool> {
    let concerns = |change: &Change| -> Result<Concern> {
        Ok(match change {
            Change::SetProfile(_) | Change::SetSetting(_) => Concern::None,
            Change::CreatePlan(_) => Concern::Any,
            Change::ReplacePlan { id, .. } | Change::RemovePlan { id, .. } => Concern::Of(*id),
            Change::CreateWorkout(workout) => workout.plan.map_or(Concern::None, Concern::Of),
            Change::ReplaceWorkout { id, .. } | Change::RemoveWorkout { id, .. } => {
                let known = reader.find(*id)?.and_then(|known| known.data.plan);
                known.map_or(Concern::None, Concern::Of)
            }
            Change::CreateSession(session) => match session.plan {
                Some(plan) => Concern::Of(plan),
                None => Concern::On(session.date),
            },
            Change::ReplaceSession { id, .. }
            | Change::MoveSession { id, .. }
            | Change::RemoveSession { id, .. } => {
                let known = reader.find(*id)?.and_then(|known| known.data.plan);
                known.map_or(Concern::None, Concern::Of)
            }
        })
    };
    let concerns = changes.iter().map(concerns).collect::<Result<Vec<_>>>()?;
    if concerns.iter().all(|concern| *concern == Concern::None) {
        return Ok(false);
    }
    let followed = plan::followed_days(core, reader)?;
    Ok(concerns.iter().any(|concern| match (concern, &followed) {
        (Concern::Any, _) => true,
        (Concern::Of(plan), Some(followed)) => *plan == followed.id,
        (Concern::On(date), Some(followed)) => (followed.first..=followed.last).contains(date),
        (Concern::None, _) | (_, None) => false,
    }))
}

/// Which plan a change is about.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Concern {
    None,
    /// Whichever is followed.
    Any,
    Of(Id<Plan>),
    /// The one of this day.
    On(Date),
}

impl App {
    /// The week of the plan that is open.
    #[must_use]
    pub fn plan_week(&self) -> Watch<PlanWeekState> {
        self.core().states.plan_week.watch()
    }

    /// Opens the week of the plan that has this day in it, or without one that of today, until
    /// [`close_plan_week`](Self::close_plan_week).
    pub fn open_plan_week(&self, date: Option<Date>) -> Reply<()> {
        self.submit(move |core| {
            let week = core.store.read(|reader| Ok(week(core, reader, date)))??;
            let none = || AppError::Conflict("That is not a week of the plan.".to_owned());
            let week = Some(week.ok_or_else(none)?);
            core.states.plan_week.publish(PlanWeekState { week });
            Ok(())
        })
    }

    /// Puts it away.
    pub fn close_plan_week(&self) -> Reply<()> {
        self.submit(|core| {
            core.states.plan_week.publish(PlanWeekState::default());
            Ok(())
        })
    }
}
