//! What a proposal that waits would do to the calendar, so that the rider can
//! judge it before he answers: the weeks it touches with their time and load
//! before and after, the sessions themselves, and what stays as it is.
//!
//! It is worked out from the proposal and the calendar as they are now, not kept
//! with the proposal.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use coach_core::model::{
    Change, Id, PlanFile, PlannedSession, PlannedWorkout, Proposal, ProposalStatus, Record,
    SessionStatus, WorkoutRef,
};
use coach_store::Reader;
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider};
use crate::calendar::{monday, session_numbers};
use crate::error::Result;
use crate::reply::Reply;
use crate::view::format::{count, day, days, whole};
use crate::wire::Span;

/// Weeks of a new plan whose sessions are listed.
const FIRST_WEEKS: i64 = 3;
/// Most sessions listed, and most weeks.
const MOST_SESSIONS: usize = 80;
const MOST_WEEKS: usize = 60;

/// A proposal as it would change the calendar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalPreview {
    /// Which proposal.
    pub proposal: Id<Proposal>,
    /// The plan it adds, if it adds one.
    pub plan: Option<PlanOutline>,
    /// What stays and what goes, in sentences.
    pub summary: Vec<String>,
    /// The weeks it touches, in order.
    pub weeks: Vec<PreviewWeek>,
    /// The sessions it adds, removes or changes, by day; of a new plan those of
    /// its first weeks.
    pub sessions: Vec<PreviewSession>,
    /// How many more sessions it adds, removes or changes.
    pub sessions_not_listed: u32,
    /// That in words: "And 40 more sessions." None if they are all listed.
    pub not_listed_text: Option<String>,
}

/// A plan that would be added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanOutline {
    /// Its name.
    pub name: String,
    /// The event it works towards, and its day.
    pub goal: Option<String>,
    /// Its phases.
    pub phases: Vec<PreviewPhase>,
    /// Its first day with a session.
    pub first: Option<Date>,
    /// Its last day with a session.
    pub last: Option<Date>,
    /// The event and its day in words: "Gran Fondo, Sat 3 Apr".
    pub goal_text: Option<String>,
    /// Its first and its last day in words: "4 Jan to 3 Apr". None without a session.
    pub dates_text: Option<String>,
    /// How many sessions it has.
    pub sessions: u32,
    /// The event and that in a line: "Gran Fondo, Sat 3 Apr · 81 sessions".
    pub facts_text: String,
}

/// A phase of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewPhase {
    /// Its name.
    pub name: String,
    /// Its first day.
    pub start: Date,
    /// Its last.
    pub end: Date,
    /// Both in words: "4 Jan to 31 Jan".
    pub dates_text: String,
}

/// What a week amounts to: its sessions, skipped ones left out. Time and load as
/// far as the sessions tell them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeekLoad {
    /// How many sessions.
    pub sessions: u32,
    /// Their time.
    pub duration: Span,
    /// Their load.
    pub load: f64,
    /// All of it in words: "3 sessions · 4 h 10 · load 210", or "nothing".
    pub text: String,
}

impl WeekLoad {
    /// With what it is in words.
    fn told(self) -> Self {
        let text = match self.sessions {
            0 => "nothing".to_owned(),
            sessions => format!(
                "{} · {} · load {:.0}",
                count(sessions as usize, "session", "sessions"),
                self.duration.text,
                self.load
            ),
        };
        Self { text, ..self }
    }
}

/// A week now and as it would be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewWeek {
    /// Its Monday.
    pub monday: Date,
    /// That in words: "Mon 28 Dec".
    pub label: String,
    /// The week in words: "Week of Mon 28 Dec".
    pub monday_text: String,
    /// The phase of the new plan it is in.
    pub phase: Option<String>,
    /// As it is now.
    pub before: WeekLoad,
    /// As it would be.
    pub after: WeekLoad,
    /// Which one it is, with its phase: "Week of Mon 28 Dec · Base".
    pub head_text: String,
    /// What becomes of it: "4 sessions · 5 h 10 · load 250, was nothing".
    pub change_text: String,
}

/// What happens to a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionChange {
    /// It is new.
    Added,
    /// It goes.
    Removed,
    /// It is another, or on another day.
    Changed,
}

/// A session that is touched, as it would be; a removed one as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewSession {
    /// Its day.
    pub date: Date,
    /// That in words.
    pub day: String,
    /// Its title.
    pub title: String,
    /// How long, if that is known.
    pub duration: Option<Span>,
    /// What load, if that is known.
    pub load: Option<f64>,
    /// What happens to it.
    pub change: SessionChange,
    /// That in a word: "new", "removed", "changed".
    pub change_text: String,
    /// The day it is on now, in words, if it moves.
    pub from_day: Option<String>,
    /// Its day in words: "Tue 5 Jan".
    pub date_text: String,
    /// The day it is on now, in words, if it moves.
    pub from_date_text: Option<String>,
    /// It in a line: "Thu 24 Dec · changed · was Tue 22 Dec · 1 h 05 · load 64".
    pub facts_text: String,
}

/// A session before and after.
struct Touched {
    before: Option<PlannedSession>,
    after: Option<PlannedSession>,
}

/// The sessions of a plan file, as they would stand in the calendar.
fn planned(file: &PlanFile) -> impl Iterator<Item = PlannedSession> + '_ {
    file.sessions.iter().map(|session| {
        let workout = match &session.workout {
            None => None,
            Some(WorkoutRef::Inline(workout)) => Some(workout.clone()),
            Some(WorkoutRef::Code(code)) => file.workout(code).cloned(),
        };
        let title = session
            .title
            .clone()
            .or_else(|| Some(workout.as_ref()?.name.clone()))
            .or_else(|| Some(session.test?.name().to_owned()));
        PlannedSession {
            workout: workout.map(PlannedWorkout::from),
            test: session.test,
            duration_s: session.duration_s,
            ..PlannedSession::new(session.date, title.unwrap_or_default())
        }
    })
}

fn number(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

struct Calendar<'a> {
    core: &'a Core,
    rider: Rider,
}

impl Calendar<'_> {
    fn weeks<'s>(
        &self,
        sessions: impl Iterator<Item = &'s PlannedSession>,
    ) -> BTreeMap<Date, WeekLoad> {
        let mut weeks: BTreeMap<Date, (WeekLoad, Duration)> = BTreeMap::new();
        for session in sessions {
            if session.status == SessionStatus::Skipped {
                continue;
            }
            let numbers = session_numbers(self.core, session, &self.rider);
            let (week, time) = weeks.entry(monday(session.date)).or_default();
            week.sessions += 1;
            week.load += numbers.load.unwrap_or(0.0);
            *time += numbers.duration.map_or(Duration::ZERO, |span| span.time());
        }
        weeks
            .into_iter()
            .map(|(monday, (mut week, time))| {
                week.duration = Span::length(time);
                week.load = week.load.round();
                (monday, week)
            })
            .collect()
    }

    fn line(&self, touched: &Touched) -> Option<PreviewSession> {
        let (session, change) = match (&touched.before, &touched.after) {
            (None, Some(after)) => (after, SessionChange::Added),
            (Some(before), None) => (before, SessionChange::Removed),
            (Some(before), Some(after)) if before != after => (after, SessionChange::Changed),
            _ => return None,
        };
        let numbers = session_numbers(self.core, session, &self.rider);
        let moved = touched.before.as_ref();
        let moved = moved.filter(|before| before.date != session.date);
        let from_day = moved.map(|before| day(before.date));
        let change_text = match change {
            SessionChange::Added => "new",
            SessionChange::Removed => "removed",
            SessionChange::Changed => "changed",
        };
        let facts = [
            Some(day(session.date)),
            Some(change_text.to_owned()),
            from_day.as_ref().map(|from| format!("was {from}")),
            numbers.duration.as_ref().map(|span| span.text.clone()),
            numbers.load.map(|load| format!("load {}", whole(load))),
        ];
        Some(PreviewSession {
            facts_text: facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
            date_text: day(session.date),
            from_date_text: from_day.clone(),
            date: session.date,
            day: day(session.date),
            title: session.title.clone(),
            duration: numbers.duration,
            load: numbers.load.map(f64::round),
            change,
            change_text: change_text.to_owned(),
            from_day,
        })
    }
}

/// The calendar with a proposal carried out.
struct Outlook<'a> {
    now: BTreeMap<Id<PlannedSession>, PlannedSession>,
    after: BTreeMap<Id<PlannedSession>, PlannedSession>,
    /// The sessions that are new.
    added: Vec<PlannedSession>,
    new_plan: Option<&'a PlanFile>,
    /// The names of the plans that go.
    removed_plans: Vec<String>,
    /// What it changes that no calendar shows.
    beside: Vec<&'static str>,
}

impl<'a> Outlook<'a> {
    fn of(reader: &Reader<'_>, changes: &'a [Change]) -> Result<Self> {
        let now: BTreeMap<_, _> = reader
            .all::<PlannedSession>()?
            .into_iter()
            .map(|record| (record.id, record.data))
            .collect();
        let mut outlook = Self {
            after: now.clone(),
            now,
            added: Vec::new(),
            new_plan: None,
            removed_plans: Vec::new(),
            beside: Vec::new(),
        };
        for change in changes {
            outlook.carry_out(reader, change)?;
        }
        Ok(outlook)
    }

    fn carry_out(&mut self, reader: &Reader<'_>, change: &'a Change) -> Result<()> {
        match change {
            Change::CreateSession(session) => self.added.push(session.clone()),
            Change::ReplaceSession { id, session, .. } => {
                self.after.insert(*id, session.clone());
            }
            Change::MoveSession { id, to, .. } => {
                if let Some(session) = self.after.get_mut(id) {
                    session.move_to(*to);
                }
            }
            Change::RemoveSession { id, .. } => {
                self.after.remove(id);
            }
            Change::CreatePlan(file) => {
                self.new_plan = Some(file);
                self.added.extend(planned(file));
            }
            Change::RemovePlan { id, .. } => {
                // As the store does it: what was done or skipped stays.
                self.after.retain(|_, session| {
                    session.plan != Some(*id) || session.status != SessionStatus::Planned
                });
                if let Some(plan) = reader.find(*id)? {
                    self.removed_plans.push(plan.data.name);
                }
            }
            Change::ReplacePlan { .. } => {
                self.note("The plan itself changes, as the proposal says. That moves no session.")
            }
            Change::CreateWorkout(_)
            | Change::ReplaceWorkout { .. }
            | Change::RemoveWorkout { .. } => self.note(
                "The library changes, as the proposal says. Sessions that are planned keep the \
                 steps they have.",
            ),
            Change::SetProfile(_) | Change::SetSetting(_) => self
                .note("Figures or settings change, as the proposal says. That moves no session."),
        }
        Ok(())
    }

    fn note(&mut self, what: &'static str) {
        if !self.beside.contains(&what) {
            self.beside.push(what);
        }
    }

    /// Every session before and after, the untouched ones included.
    fn touched(&self) -> Vec<Touched> {
        let known = self.now.iter().map(|(id, before)| Touched {
            before: Some(before.clone()),
            after: self.after.get(id).cloned(),
        });
        let added = self.added.iter().map(|session| Touched {
            before: None,
            after: Some(session.clone()),
        });
        known.chain(added).collect()
    }

    /// The first and last day of the new plan.
    fn period(&self) -> Option<(Date, Date)> {
        bounds(self.new_plan?.sessions.iter().map(|session| session.date))
    }

    /// The Mondays of the weeks to show: those that are touched and all of a new plan.
    fn mondays(&self, touched: &[Touched]) -> BTreeSet<Date> {
        let mut mondays: BTreeSet<Date> = touched
            .iter()
            .filter(|touched| touched.before != touched.after)
            .flat_map(|touched| [&touched.before, &touched.after])
            .flatten()
            .map(|session| monday(session.date))
            .collect();
        if let Some((first, last)) = self.period() {
            let mut week = monday(first);
            while week <= last && mondays.len() < MOST_WEEKS {
                mondays.insert(week);
                week = week.saturating_add(1.week());
            }
        }
        mondays
    }

    /// The phase of the new plan that a week is in: the later one, if it is in two.
    fn phase(&self, week: Date) -> Option<String> {
        let phases = self.new_plan?.phases.iter();
        phases
            .filter(|phase| phase.start <= week.saturating_add(6.days()) && phase.end >= week)
            .map(|phase| phase.name.clone())
            .next_back()
    }

    fn outline(&self) -> Option<PlanOutline> {
        let file = self.new_plan?;
        let goal = file.goal.as_ref();
        let period = self.period();
        let goal = goal.map(|goal| format!("{}, {}", goal.name, day(goal.date)));
        Some(PlanOutline {
            goal_text: goal.clone(),
            dates_text: period.map(|(first, last)| days(first, last)),
            name: file.name.clone(),
            facts_text: {
                let sessions = count(file.sessions.len(), "session", "sessions");
                let parts: Vec<String> = goal.iter().cloned().chain([sessions]).collect();
                parts.join(" · ")
            },
            goal,
            phases: file
                .phases
                .iter()
                .map(|phase| PreviewPhase {
                    name: phase.name.clone(),
                    start: phase.start,
                    end: phase.end,
                    dates_text: days(phase.start, phase.end),
                })
                .collect(),
            first: period.map(|(first, _)| first),
            last: period.map(|(_, last)| last),
            sessions: number(file.sessions.len()),
        })
    }

    /// What goes and what stays, in sentences. `sessions` are those that are touched.
    fn summary(&self, sessions: &[PreviewSession], today: Date) -> Vec<String> {
        let mut summary: Vec<String> = self
            .removed_plans
            .iter()
            .map(|name| {
                format!(
                    "The plan {name} is removed with its workouts and its sessions still to do."
                )
            })
            .chain(self.beside.iter().map(|what| (*what).to_owned()))
            .collect();
        let parts: Vec<String> = [
            (SessionChange::Added, "added"),
            (SessionChange::Changed, "changed"),
            (SessionChange::Removed, "removed"),
        ]
        .into_iter()
        .filter_map(|(change, what)| {
            let these = sessions.iter().filter(|session| session.change == change);
            let number = these.count();
            let count = count(number, "session is", "sessions are");
            (number > 0).then(|| format!("{count} {what}"))
        })
        .collect();
        if !parts.is_empty() {
            summary.push(format!("{}.", parts.join(", ")));
        }
        let touched = bounds(sessions.iter().map(|session| session.date));
        let Some((first, last)) = self.period().or(touched) else {
            return summary;
        };
        if self.new_plan.is_some() {
            let beside = self
                .after
                .values()
                .filter(|session| session.status == SessionStatus::Planned)
                .filter(|session| (first.max(today)..=last).contains(&session.date))
                .count();
            if beside > 0 {
                let beside = count(beside, "session stays", "sessions stay");
                summary.push(format!(
                    "{beside} already planned in that time: the new ones come on top."
                ));
            }
        }
        // In whole weeks, as they are shown.
        let weeks = monday(first)..=monday(last).saturating_add(6.days());
        let done = self
            .now
            .values()
            .filter(|session| session.status == SessionStatus::Done)
            .filter(|session| weeks.contains(&session.date))
            .count();
        if done > 0 {
            let done = count(done, "session is", "sessions are");
            summary.push(format!(
                "{done} done in that time: nothing that was ridden changes."
            ));
        }
        summary
    }
}

/// The first and the last of some days.
fn bounds(days: impl Iterator<Item = Date> + Clone) -> Option<(Date, Date)> {
    days.clone().min().zip(days.max())
}

fn preview(
    core: &Core,
    reader: &Reader<'_>,
    proposal: &Record<Proposal>,
) -> Result<ProposalPreview> {
    let calendar = Calendar {
        core,
        rider: core.rider(reader)?,
    };
    let outlook = Outlook::of(reader, &proposal.data.draft.changes)?;
    let touched = outlook.touched();
    let mut sessions: Vec<PreviewSession> = touched
        .iter()
        .filter_map(|touched| calendar.line(touched))
        .collect();
    sessions.sort_by(|a, b| (a.date, &a.title).cmp(&(b.date, &b.title)));
    let summary = outlook.summary(&sessions, calendar.rider.today);

    let before = calendar.weeks(outlook.now.values());
    let after = calendar.weeks(outlook.after.values().chain(&outlook.added));
    let weeks = outlook
        .mondays(&touched)
        .into_iter()
        .take(MOST_WEEKS)
        .map(|week| {
            let phase = outlook.phase(week);
            let monday_text = format!("Week of {}", day(week));
            let head: Vec<&str> = std::iter::once(&*monday_text)
                .chain(phase.as_deref())
                .collect();
            let before = before.get(&week).cloned().unwrap_or_default().told();
            let after = after.get(&week).cloned().unwrap_or_default().told();
            PreviewWeek {
                monday: week,
                label: day(week),
                head_text: head.join(" · "),
                change_text: format!("{}, was {}", after.text, before.text),
                monday_text,
                phase,
                before,
                after,
            }
        })
        .collect();

    let total = sessions.len();
    if let Some((first, _)) = outlook.period() {
        let until = monday(first).saturating_add(FIRST_WEEKS.weeks());
        sessions.retain(|session| session.date < until);
    }
    sessions.truncate(MOST_SESSIONS);
    Ok(ProposalPreview {
        proposal: proposal.id,
        plan: outlook.outline(),
        summary,
        weeks,
        sessions_not_listed: number(total - sessions.len()),
        not_listed_text: match total - sessions.len() {
            0 => None,
            more => Some(format!(
                "And {}.",
                count(more, "more session", "more sessions")
            )),
        },
        sessions,
    })
}

impl App {
    /// What a proposal that waits would do to the calendar; none if it has been
    /// decided on, for then the calendar tells.
    pub fn proposal_preview(&self, id: Id<Proposal>) -> Reply<Option<ProposalPreview>> {
        self.submit(move |core| {
            core.store.read(|reader| {
                let Some(proposal) = reader.find(id)? else {
                    return Ok(Ok(None));
                };
                if proposal.data.status != ProposalStatus::Pending {
                    return Ok(Ok(None));
                }
                Ok(preview(core, reader, &proposal).map(Some))
            })?
        })
    }
}
