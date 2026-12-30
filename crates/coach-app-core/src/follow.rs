//! Following a plan and stopping it. [`App::preview_follow`] answers the dialog: what can be
//! chosen, what is chosen, what follows from that, and the offer that does it.
//! `coach-store` says what following and stopping do to the calendar.

use std::collections::BTreeSet;

use coach_core::model::{
    Follow, Id, Plan, PlannedSession, SessionStatus, Standing, Start, ending_on, monday_of,
};
use coach_store::{Reader, Writer};
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::reply::Reply;
use crate::ride::write_sparing;
use crate::view::format::{count, day, day_of_year};

/// How many Mondays are offered, from that of this week on.
const MONDAYS: i64 = 13;

/// What following a plan would be, and what can be chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FollowDialog {
    /// Which plan.
    pub plan: Id<Plan>,
    /// "Follow \"Spring\"".
    pub title_text: String,
    /// The Mondays it can begin on.
    pub mondays: Vec<FollowMonday>,
    /// The weeks of the plan it can begin with.
    pub weeks: Vec<FollowWeek>,
    /// The Monday that is chosen.
    pub starts_date: Date,
    /// The first week that is placed.
    pub from_week: u16,
    /// Whether it is chosen to end on the goal: the Monday and the first week are then
    /// those that make it do so.
    pub ends_on_goal: bool,
    /// Whether that can be chosen.
    pub can_end_on_goal: bool,
    /// What the choice says, or why it cannot be made: "So that it ends on the goal, Sat 3
    /// Apr 2027". None without a goal with a date that is still to come.
    pub end_on_goal_text: Option<String>,
    /// Ticks or unticks "ends on the goal": what the box asks for then. Unticked, it starts
    /// on the Monday that was chosen before it was ticked, and on the usual one if none was.
    /// None where there is nothing to tick.
    pub goal_offer: Option<Offer>,
    /// That the goal's day has passed, so that it plays no part.
    pub goal_passed_text: Option<String>,
    /// That sessions would fall after the goal's day: "Runs past the goal, Sat 3 Apr 2027."
    /// None if none would, or without a goal that is still to come.
    pub past_goal_text: Option<String>,
    /// The weeks before the first that are not placed: "Weeks 1 to 3 are left out."
    pub left_out_text: Option<String>,
    /// What goes on the calendar: "25 sessions go on the calendar, from Mon 28 Dec to Sun
    /// 3 Apr."
    pub places_text: String,
    /// The days on which another followed plan has a session too: "Another followed plan
    /// has a session on Mon 28 Dec and Wed 30 Dec too." None if on none.
    pub shared_days_text: Option<String>,
    /// What happens at intervals.icu, if the calendar is mirrored there.
    pub mirror_text: Option<String>,
    /// Follows it as chosen.
    pub offer: Offer,
}

/// A Monday to begin on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowMonday {
    /// It.
    pub starts_date: Date,
    /// "This week · 21 Dec", "Next week · 28 Dec", "4 Jan".
    pub label: String,
    /// It is the chosen one.
    pub is_chosen: bool,
}

/// A week of the plan to begin with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowWeek {
    /// Which, from 1.
    pub week: u16,
    /// "5", or "5, after where you stopped".
    pub label: String,
    /// It is the chosen one.
    pub is_chosen: bool,
}

/// What is wished for in the dialog.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wish {
    pub(crate) starts: Option<Date>,
    pub(crate) ends_on_goal: bool,
    pub(crate) from_week: Option<u16>,
}

/// The Monday after today, or today if it is one.
fn next_monday(today: Date) -> Date {
    let monday = monday_of(today);
    if monday == today {
        today
    } else {
        monday.saturating_add(1.week())
    }
}

fn monday_label(monday: Date, today: Date) -> String {
    let date = monday.strftime("%-d %b").to_string();
    let this = monday_of(today);
    if monday == this {
        format!("This week · {date}")
    } else if monday == this.saturating_add(1.week()) {
        format!("Next week · {date}")
    } else if monday.year() == today.year() {
        date
    } else {
        format!("{date} {}", monday.year())
    }
}

/// The week to begin with unless another is wished for: where it was stopped, else 1.
fn usual_week(plan: &Plan) -> u16 {
    match plan.standing {
        Standing::Stopped { after_week } if after_week < plan.weeks => after_week + 1,
        _ => 1,
    }
}

/// Whether the dialog opens with "ends on the goal" chosen: it does wherever that can be
/// done from this week.
pub(crate) fn opens_ending_on_goal(plan: &Plan, today: Date) -> bool {
    let goal = plan.goal.as_ref().and_then(|goal| goal.date);
    goal.filter(|goal| *goal >= today).is_some_and(|goal| {
        ending_on(plan.weeks, goal, today, usual_week(plan))
            .is_some_and(|start| start.starts < goal)
    })
}

/// Where the wish leads, or why it cannot be met.
fn chosen(plan: &Plan, today: Date, wish: Wish) -> Result<Start> {
    let follow = Follow {
        starts: (!wish.ends_on_goal).then(|| wish.starts.unwrap_or_else(|| next_monday(today))),
        ends_on_goal: wish.ends_on_goal,
        from_week: Some(wish.from_week.unwrap_or_else(|| usual_week(plan))),
    };
    let goal = plan.goal.as_ref().and_then(|goal| goal.date);
    let start = follow
        .start(plan.weeks, goal, today)
        .map_err(|why| AppError::Invalid(plain::following(&why)))?;
    if monday_of(start.starts) != start.starts {
        return Err(AppError::Invalid(
            "A following begins on a Monday.".to_owned(),
        ));
    }
    Ok(start)
}

/// Follows the plan as chosen, in a rehearsal that is taken back with all else. The days
/// that got an entry by it, and what the store refuses it with.
fn placed(
    writer: &mut Writer<'_>,
    id: Id<Plan>,
    start: Start,
) -> Result<(Vec<Date>, Option<String>)> {
    let before: BTreeSet<Id<PlannedSession>> = writer
        .sessions_of(id)?
        .into_iter()
        .map(|row| row.id)
        .collect();
    match writer.follow(id, start.starts, start.from_week) {
        Ok(_) => {}
        Err(
            refusal @ (coach_store::Error::Invalid { .. }
            | coach_store::Error::GoalNotAfterStart { .. }),
        ) => return Ok((Vec::new(), Some(plain::store(&refusal)))),
        Err(error) => return Err(error.into()),
    }
    let days = writer
        .sessions_of(id)?
        .into_iter()
        .filter(|row| !before.contains(&row.id))
        .map(|row| row.data.date)
        .collect();
    Ok((days, None))
}

/// The days of these on which another followed plan has a session, too.
fn shared_days(reader: &Reader<'_>, id: Id<Plan>, days: &[Date]) -> Result<Vec<Date>> {
    let (Some(first), Some(last)) = (days.iter().min(), days.iter().max()) else {
        return Ok(Vec::new());
    };
    let followed: BTreeSet<Id<Plan>> = reader
        .all::<Plan>()?
        .into_iter()
        .filter(|other| other.id != id && matches!(other.data.standing, Standing::Followed { .. }))
        .map(|other| other.id)
        .collect();
    let shared: BTreeSet<Date> = reader
        .sessions_between(*first, *last)?
        .into_iter()
        .filter(|row| {
            row.data.status == SessionStatus::Planned
                && row.data.plan.is_some_and(|plan| followed.contains(&plan))
                && days.contains(&row.data.date)
        })
        .map(|row| row.data.date)
        .collect();
    Ok(shared.into_iter().collect())
}

/// How many of the shared days are named; the others are counted.
const NAMED_DAYS: usize = 3;

fn shared_days_text(shared: &[Date]) -> Option<String> {
    let named: Vec<String> = shared
        .iter()
        .take(NAMED_DAYS)
        .map(|date| day(*date))
        .collect();
    let rest = shared.len() - named.len();
    let mut days = named.join(", ");
    if rest > 0 {
        days = format!("{days} and {}", count(rest, "more day", "more days"));
    } else if let Some((head, last)) = days.rsplit_once(", ") {
        days = format!("{head} and {last}");
    }
    (!shared.is_empty()).then(|| format!("Another plan also has sessions on {days}."))
}

fn places_text(days: &[Date]) -> String {
    let (Some(first), Some(last)) = (days.iter().min(), days.iter().max()) else {
        return "Nothing goes on the calendar.".to_owned();
    };
    let sessions = count(days.len(), "session", "sessions");
    let go = if days.len() == 1 { "goes" } else { "go" };
    if first == last {
        format!("{sessions} {go} on the calendar, on {}.", day(*first))
    } else {
        format!(
            "{sessions} {go} on the calendar, from {} to {}.",
            day(*first),
            day(*last)
        )
    }
}

fn left_out_text(from_week: u16) -> Option<String> {
    match from_week {
        0 | 1 => None,
        2 => Some("Week 1 is left out.".to_owned()),
        from => Some(format!("Weeks 1 to {} are left out.", from - 1)),
    }
}

/// The dialog, from within a rehearsal of the store: it follows the plan to tell what
/// that does.
fn dialog(core: &Core, writer: &mut Writer<'_>, id: Id<Plan>, wish: Wish) -> Result<FollowDialog> {
    let record = writer.get::<Plan>(id)?;
    let plan = &record.data;
    if matches!(plan.standing, Standing::Followed { .. }) {
        return Err(AppError::Conflict("It is followed already.".to_owned()));
    }
    let today = core.today();
    let start = chosen(plan, today, wish)?;
    let dated = plan.goal.as_ref().and_then(|goal| goal.date);
    // A goal that has passed plays no part in a following.
    let goal = dated.filter(|goal| *goal >= today);
    let goal_passed_text = dated.filter(|goal| *goal < today).map(|goal| {
        format!(
            "The goal ({}) has passed and is ignored.",
            day_of_year(goal)
        )
    });
    // Ending on a goal that is the very Monday the last week begins on would start too late.
    let can_end_on_goal = goal.is_some_and(|goal| {
        ending_on(plan.weeks, goal, today, 1).is_some_and(|start| start.starts < goal)
    });
    let end_on_goal_text = goal.map(|goal| {
        if can_end_on_goal {
            format!("So that it ends on the goal, {}", day_of_year(goal))
        } else {
            "It is too late to end on the goal.".to_owned()
        }
    });
    let this = monday_of(today);
    let mut mondays: BTreeSet<Date> = (0..MONDAYS)
        .map(|week| this.saturating_add((week * 7).days()))
        .collect();
    mondays.insert(start.starts);
    let stopped_after = match plan.standing {
        Standing::Stopped { after_week } => Some(after_week),
        _ => None,
    };
    let weeks = (1..=plan.weeks)
        .map(|week| FollowWeek {
            week,
            label: if stopped_after.is_some_and(|after| week == after + 1) {
                format!("{week}, after where you stopped")
            } else {
                week.to_string()
            },
            is_chosen: week == start.from_week,
        })
        .collect();
    let (days, refusal) = placed(writer, id, start)?;
    let shared = shared_days(writer, id, &days)?;
    let past_goal_text = goal
        .filter(|goal| days.iter().any(|day| day > goal))
        .map(|goal| format!("Runs past the goal, {}.", day_of_year(goal)));
    // Ticked, the Monday plays no part in the placing: it is carried for the way back.
    let goal_offer = end_on_goal_text
        .as_deref()
        .filter(|_| can_end_on_goal || wish.ends_on_goal)
        .map(|text| {
            let ask = Command::PreviewFollow {
                id,
                starts: wish.starts,
                ends_on_goal: !wish.ends_on_goal,
                from_week: None,
            };
            Offer::new(Action::Follow, text, ask)
        });
    let follow = Command::FollowPlan {
        id,
        starts: start.starts,
        from_week: start.from_week,
    };
    Ok(FollowDialog {
        plan: id,
        title_text: format!("Follow \"{}\"", plan.name),
        mondays: mondays
            .into_iter()
            .map(|monday| FollowMonday {
                starts_date: monday,
                label: monday_label(monday, today),
                is_chosen: monday == start.starts,
            })
            .collect(),
        weeks,
        starts_date: start.starts,
        from_week: start.from_week,
        ends_on_goal: wish.ends_on_goal,
        can_end_on_goal,
        end_on_goal_text,
        goal_offer,
        goal_passed_text,
        past_goal_text,
        left_out_text: left_out_text(start.from_week),
        places_text: places_text(&days),
        shared_days_text: shared_days_text(&shared),
        mirror_text: core
            .sync
            .mirrors()
            .then(|| "Its sessions still to come are sent to intervals.icu.".to_owned()),
        offer: Offer::new(
            Action::Follow,
            format!("Follow from {}", day(start.starts)),
            follow,
        )
        .unless(refusal),
    })
}

impl App {
    /// What following a plan would be. `starts`: the Monday of the first week that is
    /// placed, by default the next one. `ends_on_goal` takes its place: the last week is
    /// that of the goal, and `starts` is only carried along for when it is unticked. `from_week`: the first week of the plan that is placed, by default
    /// the one after where it was stopped, else 1.
    pub fn preview_follow(
        &self,
        id: Id<Plan>,
        starts: Option<Date>,
        ends_on_goal: bool,
        from_week: Option<u16>,
    ) -> Reply<FollowDialog> {
        let wish = Wish {
            starts,
            ends_on_goal,
            from_week,
        };
        self.submit(move |core| {
            core.store
                .rehearse(|writer| Ok(dialog(core, writer, id, wish)))?
        })
    }

    /// Puts a plan's sessions on the calendar from week `from_week`, which is that of the
    /// Monday `starts`. Days before today get none.
    pub fn follow_plan(&self, id: Id<Plan>, starts: Date, from_week: u16) -> Reply<()> {
        self.submit(move |core| {
            core.store
                .write(|writer| writer.follow(id, starts, from_week))?;
            Ok(())
        })
    }

    /// Takes what was not ridden of a followed plan off the calendar.
    pub fn stop_plan(&self, id: Id<Plan>) -> Reply<()> {
        self.submit(move |core| {
            write_sparing(core, |writer| writer.stop(id))?;
            Ok(())
        })
    }
}
