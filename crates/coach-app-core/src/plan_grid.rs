//! A plan as a grid, in which it is edited and made by hand: its weeks as rows, the seven
//! days of each, their sessions, and what may be done where. What the hand does is carried
//! out by the same changes of the store as a proposal of the coach, and each can be taken
//! back, until the app is closed.

use std::sync::Arc;

use coach_core::model::{
    Change, GoalEvent, Id, LibraryWorkout, Phase, Plan, PlanDay, PlanFile, PlanSession,
    PlannedTest, PlannedWorkout, SessionStatus, Standing, date_of,
};
use coach_core::problem::{Problems, Validate as _};
use coach_store::{HandChange, Reader};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::open_plan::{self, OpenedPlan, day_name, with_workout};
use crate::plain;
use crate::plan;
use crate::reply::{Reply, Watch};
use crate::ride::write_sparing;
use crate::view::format::{count, length};
use crate::view::strip::Block;
use crate::wire::Span;

/// How many changes can be taken back.
const MOST_KEPT: usize = 100;

/// The plan that is being edited.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanGridState {
    /// It; none if none is.
    pub grid: Option<Arc<PlanGrid>>,
}

/// A plan as a grid of its weeks and their days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanGrid {
    /// Which.
    pub id: Id<Plan>,
    /// Its name.
    pub name: String,
    /// What stands beside it, as on the opened plan.
    pub facts_text: String,
    /// It is on the calendar.
    pub is_followed: bool,
    /// What can be done with the plan as a whole.
    pub offers: Vec<Offer>,
    /// What to call its file when it is exported.
    pub file_name: String,
    /// The highest load of a week, planned or done: where its bar reaches the top.
    pub highest_load: f64,
    /// Its weeks, from week 1.
    pub weeks: Vec<GridWeek>,
    /// Adds a week after the last.
    pub add_week: Offer,
    /// Takes the last week away, with its sessions.
    pub remove_week: Offer,
    /// The last change made here, if it can be taken back.
    pub last_change: Option<LastChange>,
}

/// The last change made by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastChange {
    /// What it was: "Removed Endurance".
    pub text: String,
    /// Takes it back.
    pub offer: Offer,
}

/// A week of the grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridWeek {
    /// Which, from 1.
    pub week: u16,
    /// "Week 3".
    pub label: String,
    /// The load planned in it.
    pub load: f64,
    /// That in words: "250".
    pub load_text: String,
    /// The load ridden in its days.
    pub done_load: f64,
    /// The time of its sessions: "5 h 45". None without any.
    pub hours_text: Option<String>,
    /// It is the week it is.
    pub is_current: bool,
    /// The phase it is in.
    pub phase: Option<GridPhase>,
    /// Its seven days, Monday first.
    pub days: Vec<GridDay>,
}

/// A phase, as each of its weeks has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridPhase {
    /// Its name.
    pub name: String,
    /// What it is for.
    pub notes: String,
    /// Its first week, from 1.
    pub first_week: u16,
    /// Its last.
    pub last_week: u16,
    /// How many weeks it has.
    pub weeks: u16,
    /// That in words: "4 weeks".
    pub weeks_text: String,
    /// Its place among the phases, from 0.
    pub index: usize,
}

/// A day of the grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridDay {
    /// Which.
    pub weekday: PlanDay,
    /// "Friday".
    pub weekday_text: String,
    /// "Friday, week 5".
    pub place_text: String,
    /// Sessions can be put on it: not a day that is gone of a followed plan.
    pub accepts: bool,
    /// "Add to Friday, week 5".
    pub add_text: String,
    /// "Move to Friday, week 5".
    pub move_text: String,
    /// The plan's sessions of this day.
    pub sessions: Vec<GridSession>,
}

/// A session in the grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridSession {
    /// Which.
    pub id: Id<PlanSession>,
    /// Its name.
    pub title: String,
    /// Its length.
    pub length: Option<Span>,
    /// The strip of its workout; empty without steps.
    pub blocks: Arc<[Block]>,
    /// It is an FTP test.
    pub is_test: bool,
    /// It was ridden: it stays as it is.
    pub is_ridden: bool,
    /// Why it cannot be moved or changed, if it cannot.
    pub refused_text: Option<String>,
    /// Takes it out of the plan; it asks where entries leave the calendar.
    pub remove: Offer,
}

/// A session to put into a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum NewSession {
    /// Ridden by a workout of the library.
    Workout(Id<LibraryWorkout>),
    /// An FTP test.
    Test(PlannedTest),
    /// A ride with no steps.
    Plain {
        /// What the calendar shows.
        title: String,
        /// How long it is to take, as typed: "2 h 30", "2:30", "45 min" or minutes.
        length: String,
    },
}

/// One thing the hand did to a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanEdit {
    /// Puts a session on a day.
    Add {
        /// The week, from 1.
        week: u16,
        /// The day.
        weekday: PlanDay,
        /// What.
        session: NewSession,
    },
    /// Puts a session on another day.
    Move {
        /// Which.
        session: Id<PlanSession>,
        /// The week, from 1.
        week: u16,
        /// The day.
        weekday: PlanDay,
    },
    /// Gives a session another workout.
    SetWorkout {
        /// Which.
        session: Id<PlanSession>,
        /// The workout of the library.
        workout: Id<LibraryWorkout>,
    },
    /// Takes a session out.
    Remove(Id<PlanSession>),
    /// Adds a week after the last.
    AddWeek,
    /// Takes the last week away, with its sessions.
    RemoveLastWeek,
    /// Gives a run of weeks a phase of its own; without a name they are in none.
    NamePhase {
        /// The first week.
        first_week: u16,
        /// The last.
        last_week: u16,
        /// The phase's name.
        name: String,
        /// What it is for.
        notes: String,
    },
    /// Gives the plan another name.
    Rename(String),
}

/// What is kept to take a change back.
#[derive(Debug, Clone)]
pub(crate) struct Kept {
    plan: Id<Plan>,
    text: String,
    change: HandChange,
}

/// The changes made by hand that can still be taken back, the oldest first.
pub(crate) fn held(core: &Core) -> Vec<HandChange> {
    let kept = lock(&core.hand_edits);
    kept.iter().map(|kept| kept.change.clone()).collect()
}

/// Puts back what [`held`] gave, told of what has been put back since.
pub(crate) fn hold(core: &Core, told: Vec<HandChange>) {
    for (kept, change) in lock(&core.hand_edits).iter_mut().zip(told) {
        kept.change = change;
    }
}

/// The length that was typed, in seconds.
fn typed_length(text: &str) -> Option<u32> {
    let text = text.trim().to_lowercase().replace(' ', "");
    let text = text.strip_suffix("min").unwrap_or(&text);
    let number = |part: &str| part.parse::<u32>().ok();
    let seconds = match text.split_once(['h', ':']) {
        Some((hours, "")) => number(hours)?.checked_mul(3600)?,
        Some((hours, minutes)) => {
            let minutes = number(minutes).filter(|minutes| *minutes < 60)?;
            number(hours)?
                .checked_mul(3600)?
                .checked_add(minutes * 60)?
        }
        None => number(text)?.checked_mul(60)?,
    };
    (seconds > 0).then_some(seconds)
}

/// The day that was typed: "2027-04-03", "3 Apr 2027" or "3 April 2027".
fn typed_date(text: &str) -> Option<Date> {
    let text = text.trim();
    text.parse().ok().or_else(|| {
        ["%d %b %Y", "%d %B %Y"]
            .into_iter()
            .find_map(|format| Date::strptime(format, text).ok())
    })
}

/// "Friday, week 5".
fn place(week: u16, day: PlanDay) -> String {
    format!("{}, week {week}", day_name(day))
}

/// Whether a session can be put on this day of the plan: a followed one takes none on a
/// day that is gone, nor before the week it was followed from, where it would reach no
/// calendar.
fn accepts(plan: &Plan, week: u16, day: PlanDay, today: Date) -> bool {
    match plan.standing {
        Standing::Followed { starts, from_week } => {
            date_of(starts, from_week, week, day).is_some_and(|date| date >= today)
        }
        Standing::NotFollowed | Standing::Stopped { .. } => true,
    }
}

fn undo_offer(id: Id<Plan>) -> Offer {
    Offer::new(Action::Undo, "Undo", Command::UndoPlanEdit { id })
}

fn week_offers(
    core: &Core,
    reader: &Reader<'_>,
    id: Id<Plan>,
    plan: &Plan,
) -> Result<(Offer, Offer)> {
    let edit = |change| Command::EditPlan { id, change };
    let add = Offer::new(Action::Add, "Add a week", edit(PlanEdit::AddWeek));
    let last = plan.weeks;
    let sessions = reader.plan_sessions_of(id)?;
    let in_it: Vec<_> = sessions.iter().filter(|s| s.data.week == last).collect();
    let mut ridden = false;
    for session in &in_it {
        ridden |= reader.is_ridden(session.id)?;
    }
    let refused = match plan.standing {
        _ if last <= 1 => Some("A plan has at least one week."),
        Standing::Followed { from_week, .. } if from_week >= last => {
            Some("The plan is followed from this week.")
        }
        _ if ridden => Some("A session of it was ridden."),
        _ => None,
    };
    let entries = reader.entries_by_session(id)?;
    let going = in_it
        .iter()
        .filter(|s| {
            entries
                .get(&s.id)
                .is_some_and(|row| row.data.status != SessionStatus::Done)
        })
        .count();
    let remove = Offer::new(
        Action::Remove,
        format!("Remove week {last}"),
        edit(PlanEdit::RemoveLastWeek),
    )
    .unless(refused);
    let remove = match in_it.len() {
        0 => remove,
        sessions => {
            let what = count(sessions, "session", "sessions");
            let question = format!("Remove week {last} and its {what}?");
            remove.asking(plan::asked(core, going, question))
        }
    };
    Ok((add, remove))
}

fn grid(core: &Core, reader: &Reader<'_>, id: Id<Plan>) -> Result<Option<PlanGrid>> {
    let Some(record) = reader.find(id)? else {
        return Ok(None);
    };
    let plan = &record.data;
    let opened: OpenedPlan = open_plan::opened(core, reader, &record, None)?;
    let rider = core.rider(reader)?;
    let entries = reader.entries_by_session(id)?;
    let sessions = reader.plan_sessions_of(id)?;
    let mut items = Vec::with_capacity(sessions.len());
    for session in &sessions {
        let entry = entries.get(&session.id);
        items.push(open_plan::item(core, reader, &rider, plan, session, entry)?);
    }
    let weeks = opened
        .weeks
        .iter()
        .map(|week| {
            let number = week.week;
            let phase = plan
                .phases
                .iter()
                .enumerate()
                .find(|(_, phase)| (phase.first_week..=phase.last_week).contains(&number));
            let days = PlanDay::ALL
                .into_iter()
                .map(|day| {
                    let of_day = items
                        .iter()
                        .filter(|item| item.week == number && item.weekday == day);
                    let sessions = of_day
                        .map(|item| {
                            let refused_text = item
                                .offers
                                .iter()
                                .find_map(|offer| offer.refused_text.clone());
                            // A plan's session is refused for one reason: it was ridden.
                            let is_ridden = refused_text.is_some();
                            let going = entries
                                .get(&item.id)
                                .is_some_and(|row| row.data.status != SessionStatus::Done);
                            let remove = Offer::new(
                                Action::Remove,
                                "Remove",
                                Command::EditPlan {
                                    id,
                                    change: PlanEdit::Remove(item.id),
                                },
                            );
                            let remove = if going {
                                let question = format!(
                                    "Remove the session \"{}\" from the plan and the calendar?",
                                    item.title
                                );
                                remove.asking(plan::asked(core, 1, question))
                            } else {
                                remove
                            };
                            let record = sessions.iter().find(|record| record.id == item.id);
                            GridSession {
                                id: item.id,
                                title: item.title.clone(),
                                length: item.duration.clone(),
                                blocks: item
                                    .workout
                                    .as_ref()
                                    .map(|workout| Arc::clone(&workout.blocks))
                                    .unwrap_or_default(),
                                is_test: record.is_some_and(|r| r.data.test.is_some()),
                                is_ridden,
                                remove: remove.unless(refused_text.clone()),
                                refused_text,
                            }
                        })
                        .collect();
                    let place_text = place(number, day);
                    GridDay {
                        weekday: day,
                        weekday_text: day_name(day).to_owned(),
                        accepts: accepts(plan, number, day, rider.today),
                        add_text: format!("Add to {place_text}"),
                        move_text: format!("Move to {place_text}"),
                        place_text,
                        sessions,
                    }
                })
                .collect();
            GridWeek {
                week: number,
                label: week.label.clone(),
                load: week.planned_load,
                load_text: week.planned_load_text.clone(),
                done_load: week.done_load,
                hours_text: (week.planned_time.s > 0.0).then(|| length(week.planned_time.time())),
                is_current: week.is_current,
                phase: phase.map(|(index, phase)| GridPhase {
                    name: phase.name.clone(),
                    notes: phase.notes.clone(),
                    first_week: phase.first_week,
                    last_week: phase.last_week,
                    weeks: phase.last_week - phase.first_week + 1,
                    weeks_text: plan::weeks_text(phase.last_week - phase.first_week + 1),
                    index,
                }),
                days,
            }
        })
        .collect();
    let (add_week, remove_week) = week_offers(core, reader, id, plan)?;
    let last_change = lock(&core.hand_edits)
        .iter()
        .rev()
        .find(|kept| kept.plan == id)
        .map(|kept| LastChange {
            text: kept.text.clone(),
            offer: undo_offer(id),
        });
    Ok(Some(PlanGrid {
        id,
        name: opened.name,
        facts_text: opened.facts_text,
        is_followed: opened.is_followed,
        offers: opened
            .offers
            .into_iter()
            .filter(|offer| offer.action != Action::Edit)
            .collect(),
        file_name: opened.file_name,
        highest_load: opened.highest_load,
        weeks,
        add_week,
        remove_week,
        last_change,
    }))
}

/// Shows the edited plan as it is now; it is put away if it is not there any more.
pub(crate) fn refresh(core: &Core) {
    let open = core.states.plan_grid.latest();
    let Some(open) = &open.grid else { return };
    publish(core, open.id);
}

fn publish(core: &Core, id: Id<Plan>) {
    match core.store.read(|reader| Ok(grid(core, reader, id))) {
        Ok(Ok(grid)) => core.states.plan_grid.publish(PlanGridState {
            grid: grid.map(Arc::new),
        }),
        // What was shown stays.
        Ok(Err(error)) => core.notice(error.to_string()),
        Err(error) => core.notice(plain::store(&error)),
    }
}

/// The changes of the store that an edit amounts to, and what to call it.
fn changes(
    core: &Core,
    reader: &Reader<'_>,
    id: Id<Plan>,
    edit: &PlanEdit,
) -> Result<(Vec<Change>, String)> {
    let plan = reader.get(id)?.data;
    let today = core.rider(reader)?.today;
    let session = |of: Id<PlanSession>| -> Result<PlanSession> {
        let found = reader.get(of)?.data;
        if found.plan == id {
            Ok(found)
        } else {
            Err(AppError::Conflict(
                "That session is of another plan.".to_owned(),
            ))
        }
    };
    let allowed = |week: u16, day: PlanDay| -> Result<()> {
        if !(1..=plan.weeks).contains(&week) {
            return Err(AppError::Conflict(
                "That is not a week of the plan.".to_owned(),
            ));
        }
        if accepts(&plan, week, day, today) {
            Ok(())
        } else {
            Err(AppError::NotNow("That day is past."))
        }
    };
    let change = |of: Id<PlanSession>, session: PlanSession| Change::ChangePlanSession {
        id: of,
        revision: None,
        session,
    };
    let of_plan = |plan: Plan| Change::ReplacePlan {
        id,
        revision: None,
        plan,
    };
    Ok(match edit {
        PlanEdit::Add {
            week,
            weekday,
            session: new,
        } => {
            allowed(*week, *weekday)?;
            let (title, workout, test, duration_s) = match new {
                NewSession::Workout(workout) => {
                    let known = reader.get(*workout)?;
                    let title = known.data.workout.name.clone();
                    (title, Some(PlannedWorkout::from(&known)), None, None)
                }
                NewSession::Test(test) => (test.name().to_owned(), None, Some(*test), None),
                NewSession::Plain { title, length } => {
                    let seconds = typed_length(length).ok_or_else(|| {
                        AppError::Invalid("Give a length, such as 2 h 30 or 45 min.".to_owned())
                    })?;
                    (title.trim().to_owned(), None, None, Some(seconds))
                }
            };
            let text = format!("Added {title} to {}", place(*week, *weekday));
            let session = PlanSession {
                plan: id,
                week: *week,
                day: *weekday,
                title,
                workout,
                test,
                duration_s,
                notes: String::new(),
            };
            (vec![Change::AddPlanSession(session)], text)
        }
        PlanEdit::Move {
            session: of,
            week,
            weekday,
        } => {
            let was = session(*of)?;
            if (was.week, was.day) == (*week, *weekday) {
                return Ok((Vec::new(), String::new()));
            }
            allowed(*week, *weekday)?;
            let text = format!("Moved {} to {}", was.title, place(*week, *weekday));
            let new = PlanSession {
                week: *week,
                day: *weekday,
                ..was
            };
            (vec![change(*of, new)], text)
        }
        PlanEdit::SetWorkout {
            session: of,
            workout,
        } => {
            let was = session(*of)?;
            let new = with_workout(was.clone(), &reader.get(*workout)?);
            if new == was {
                return Ok((Vec::new(), String::new()));
            }
            let text = format!("Changed the workout of {}", place(was.week, was.day));
            (vec![change(*of, new)], text)
        }
        PlanEdit::Remove(of) => {
            let was = session(*of)?;
            let removal = Change::RemovePlanSession {
                id: *of,
                revision: None,
            };
            (vec![removal], format!("Removed {}", was.title))
        }
        PlanEdit::AddWeek => {
            let weeks = plan.weeks.saturating_add(1);
            let text = format!("Added week {weeks}");
            (vec![of_plan(Plan { weeks, ..plan })], text)
        }
        PlanEdit::RemoveLastWeek => {
            let last = plan.weeks;
            if matches!(plan.standing, Standing::Followed { from_week, .. } if from_week >= last) {
                return Err(AppError::NotNow("The plan is followed from this week."));
            }
            let mut steps: Vec<Change> = reader
                .plan_sessions_of(id)?
                .into_iter()
                .filter(|session| session.data.week == last)
                .map(|session| Change::RemovePlanSession {
                    id: session.id,
                    revision: None,
                })
                .collect();
            let weeks = last - 1;
            let mut phases = plan.phases.clone();
            phases.retain(|phase| phase.first_week <= weeks);
            for phase in &mut phases {
                phase.last_week = phase.last_week.min(weeks);
            }
            steps.push(of_plan(Plan {
                weeks,
                phases,
                ..plan
            }));
            (steps, format!("Removed week {last}"))
        }
        PlanEdit::NamePhase {
            first_week,
            last_week,
            name,
            notes,
        } => {
            let (first, last) = (*first_week, *last_week);
            if first < 1 || first > last || last > plan.weeks {
                return Err(AppError::Conflict(
                    "Those are not weeks of the plan.".to_owned(),
                ));
            }
            let name = name.trim();
            let mut phases = Vec::new();
            for phase in &plan.phases {
                // What of it is before the weeks, and what after.
                if phase.first_week < first {
                    phases.push(Phase {
                        last_week: phase.last_week.min(first - 1),
                        ..phase.clone()
                    });
                }
                if phase.last_week > last {
                    phases.push(Phase {
                        first_week: phase.first_week.max(last + 1),
                        ..phase.clone()
                    });
                }
            }
            if !name.is_empty() {
                phases.push(Phase {
                    name: name.to_owned(),
                    first_week: first,
                    last_week: last,
                    notes: notes.trim().to_owned(),
                });
            }
            phases.sort_by_key(|phase| phase.first_week);
            if phases == plan.phases {
                return Ok((Vec::new(), String::new()));
            }
            let weeks = if first == last {
                format!("week {first}")
            } else {
                format!("weeks {first} to {last}")
            };
            let text = if name.is_empty() {
                format!("Took the name off {weeks}")
            } else {
                format!("Named {weeks} {name}")
            };
            (vec![of_plan(Plan { phases, ..plan })], text)
        }
        PlanEdit::Rename(name) => {
            let name = name.trim().to_owned();
            if name == plan.name {
                return Ok((Vec::new(), String::new()));
            }
            (
                vec![of_plan(Plan { name, ..plan })],
                "Renamed the plan".to_owned(),
            )
        }
    })
}

/// What is asked of a new plan.
fn new_plan(name: &str, weeks: u16, goal: &str, goal_date: &str) -> Result<PlanFile> {
    let (name, goal, day) = (name.trim(), goal.trim(), goal_date.trim());
    if name.is_empty() {
        return Err(AppError::Invalid("Give the plan a name.".to_owned()));
    }
    let date = match day {
        "" => None,
        day => Some(typed_date(day).ok_or_else(|| {
            AppError::Invalid("Give the date as 3 Apr 2027 or 2027-04-03.".to_owned())
        })?),
    };
    if goal.is_empty() && date.is_some() {
        return Err(AppError::Invalid("Name the goal of that date.".to_owned()));
    }
    let file = PlanFile {
        format: Default::default(),
        version: Default::default(),
        name: name.to_owned(),
        goal: (!goal.is_empty()).then(|| GoalEvent {
            name: goal.to_owned(),
            date,
            notes: String::new(),
        }),
        weeks,
        phases: Vec::new(),
        notes: String::new(),
        workouts: Vec::new(),
        sessions: Vec::new(),
    };
    file.validate()
        .map_err(|problems| AppError::Invalid(of_the_dialog(&problems)))?;
    Ok(file)
}

/// What is wrong with a new plan, in the words of the fields the rider filled.
fn of_the_dialog(problems: &Problems) -> String {
    let said = problems.all().iter().map(|problem| match &*problem.path {
        "name" => "The plan's name is too long.".to_owned(),
        "goal.name" => "The goal's name is too long.".to_owned(),
        "weeks" => "Choose how many weeks the plan has.".to_owned(),
        _ => plain::invalid("plan", &Problems::one(&problem.path, &problem.message)),
    });
    said.collect::<Vec<_>>().join(" ")
}

impl App {
    /// The plan that is being edited.
    #[must_use]
    pub fn plan_grid_state(&self) -> Watch<PlanGridState> {
        self.core().states.plan_grid.watch()
    }

    /// Opens a plan's grid, until [`close_plan_grid`](Self::close_plan_grid).
    pub fn open_plan_grid(&self, id: Id<Plan>) -> Reply<()> {
        self.submit(move |core| {
            let grid = core.store.read(|reader| Ok(grid(core, reader, id)))??;
            let grid = grid.ok_or_else(|| AppError::Conflict("The plan is gone.".to_owned()))?;
            core.states.plan_grid.publish(PlanGridState {
                grid: Some(Arc::new(grid)),
            });
            Ok(())
        })
    }

    /// Puts it away. What was changed stays.
    pub fn close_plan_grid(&self) -> Reply<()> {
        self.submit(|core| {
            core.states.plan_grid.publish(PlanGridState::default());
            Ok(())
        })
    }

    /// Makes a plan with no session in it, and says which it is.
    pub fn create_plan(
        &self,
        name: String,
        weeks: u16,
        goal: String,
        goal_date: String,
    ) -> Reply<Id<Plan>> {
        self.submit(move |core| {
            let file = new_plan(&name, weeks, &goal, &goal_date)?;
            let change = Change::CreatePlan {
                plan: file,
                follow: None,
            };
            let made = core
                .store
                .write(|writer| writer.change_by_hand(std::slice::from_ref(&change)))?;
            made.created
                .into_iter()
                .find_map(|link| match link {
                    coach_core::model::EntityLink::Plan(id) => Some(id),
                    _ => None,
                })
                .ok_or(AppError::Conflict("No plan was made.".to_owned()))
        })
    }

    /// Changes a plan by hand. It is kept at once and can be taken back.
    pub fn edit_plan(&self, id: Id<Plan>, edit: PlanEdit) -> Reply<()> {
        self.submit(move |core| {
            let (steps, text) = core
                .store
                .read(|reader| Ok(changes(core, reader, id, &edit)))??;
            if steps.is_empty() {
                return Ok(());
            }
            let change = write_sparing(core, |writer| writer.change_by_hand(&steps))?;
            {
                let mut kept = lock(&core.hand_edits);
                kept.push(Kept {
                    plan: id,
                    text,
                    change,
                });
                if kept.len() > MOST_KEPT {
                    kept.remove(0);
                }
            }
            Ok(())
        })
    }

    /// Takes back the last change that was made to this plan by hand.
    pub fn undo_plan_edit(&self, id: Id<Plan>) -> Reply<()> {
        self.submit(move |core| {
            let (last, earlier): (Kept, Vec<Kept>) = {
                let mut kept = lock(&core.hand_edits);
                let Some(at) = kept.iter().rposition(|kept| kept.plan == id) else {
                    return Err(AppError::NotNow("There is nothing to undo."));
                };
                let last = kept.remove(at);
                (last, kept.clone())
            };
            let moved = lock(&core.moved).clone();
            let taken = write_sparing(core, |writer| {
                let mut earlier: Vec<HandChange> =
                    earlier.iter().map(|kept| kept.change.clone()).collect();
                let mut moved = moved.clone();
                let reversal = moved.as_mut().map_or(&mut [][..], |moved| &mut moved.1[..]);
                writer.take_back_by_hand(&last.change, &mut earlier, reversal)?;
                Ok((earlier, moved))
            });
            let mut kept = lock(&core.hand_edits);
            match taken {
                Ok((told, moved)) => {
                    *lock(&core.moved) = moved;
                    for (kept, change) in kept.iter_mut().zip(told) {
                        kept.change = change;
                    }
                    Ok(())
                }
                // Changed by another since: nothing before it can be taken back either.
                Err(AppError::Store(error @ coach_store::Error::CannotUndo(_))) => {
                    kept.retain(|kept| kept.plan != id);
                    drop(kept);
                    publish(core, id);
                    Err(error.into())
                }
                Err(error) => {
                    kept.push(last);
                    Err(error)
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_length_is_read_as_it_is_typed() {
        for (typed, seconds) in [
            ("2 h 30", Some(9000)),
            ("2h30", Some(9000)),
            ("2:05", Some(7500)),
            ("3 h", Some(10800)),
            ("45 min", Some(2700)),
            ("90", Some(5400)),
            ("1 h 75", None),
            ("0", None),
            ("long", None),
            ("", None),
        ] {
            assert_eq!(typed_length(typed), seconds, "{typed}");
        }
    }

    #[test]
    fn a_day_is_read_as_it_is_typed() {
        for typed in ["2027-04-03", "3 Apr 2027", "3 April 2027"] {
            assert_eq!(typed_date(typed), Some(date(2027, 4, 3)), "{typed}");
        }
        assert_eq!(typed_date("in spring"), None);
    }
}
