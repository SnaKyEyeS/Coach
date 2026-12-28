//! What a proposal that waits would do to the calendar, so that the rider can
//! judge it before he answers: the weeks it touches with their time and load
//! before and after, the sessions themselves, and what stays as it is.
//!
//! It is worked out from the proposal and the calendar as they are now, not kept
//! with the proposal: the store carries it out and takes it back again.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use coach_core::model::{
    Change, Id, Phase, Plan, PlanDay, PlanFile, PlannedSession, Proposal, ProposalStatus, Record,
    SessionStatus, Standing, Start, date_of,
};
use coach_store::Reader;
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider};
use crate::calendar::{monday, session_numbers};
use crate::error::Result;
use crate::plan::leaves_intervals_text;
use crate::proposals::going_by;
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
    /// Its first day with a session; none if it would not be on the calendar.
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
    /// Its first day; none if the plan would not be on the calendar, or not this part.
    pub start: Option<Date>,
    /// Its last.
    pub end: Option<Date>,
    /// Both in words: "4 Jan to 31 Jan", or "Weeks 1 to 4" without days.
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

impl Touched {
    /// Whether the calendar shows something else afterwards. What it belongs to, and
    /// whether it was moved before, is not shown.
    fn shows_a_change(&self) -> bool {
        match (&self.before, &self.after) {
            (Some(before), Some(after)) => {
                let shown = |s: &PlannedSession| (s.date, s.title.clone(), s.duration_s, s.status);
                shown(before) != shown(after)
                    || before.workout != after.workout
                    || before.test != after.test
                    || before.notes != after.notes
            }
            (before, after) => before.is_some() || after.is_some(),
        }
    }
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
        if !touched.shows_a_change() {
            return None;
        }
        let (session, change) = match (&touched.before, &touched.after) {
            (None, Some(after)) => (after, SessionChange::Added),
            (Some(before), None) => (before, SessionChange::Removed),
            (_, Some(after)) => (after, SessionChange::Changed),
            (None, None) => return None,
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

/// The calendar as it is and as the store leaves it when the proposal is carried out,
/// which it does here and takes back. Nothing about it is worked out a second time.
struct Rehearsal {
    now: BTreeMap<Id<PlannedSession>, PlannedSession>,
    after: BTreeMap<Id<PlannedSession>, PlannedSession>,
    /// The plans before it.
    plans: BTreeMap<Id<Plan>, Plan>,
    /// Why it cannot be carried out as things are.
    refused: Option<String>,
}

impl Rehearsal {
    fn of(core: &Core, proposal: Id<Proposal>) -> Result<Self> {
        let entries = |reader: &Reader<'_>| {
            Ok::<BTreeMap<_, _>, coach_store::Error>(
                reader
                    .all::<PlannedSession>()?
                    .into_iter()
                    .map(|record| (record.id, record.data))
                    .collect(),
            )
        };
        Ok(core.store.rehearse(|writer| {
            let now = entries(writer)?;
            let plans = writer.all::<Plan>()?;
            let plans = plans
                .into_iter()
                .map(|record| (record.id, record.data))
                .collect();
            let (after, refused) = match writer.accept(proposal, "") {
                Ok(_) => (entries(writer)?, None),
                Err(error) => (now.clone(), Some(error.to_string())),
            };
            Ok(Self {
                now,
                after,
                plans,
                refused,
            })
        })?)
    }

    /// Every session before and after, the untouched ones included.
    fn touched(&self) -> Vec<Touched> {
        let known = self.now.iter().map(|(id, before)| Touched {
            before: Some(before.clone()),
            after: self.after.get(id).cloned(),
        });
        let added = self
            .after
            .iter()
            .filter(|(id, _)| !self.now.contains_key(id))
            .map(|(_, session)| Touched {
                before: None,
                after: Some(session.clone()),
            });
        known.chain(added).collect()
    }
}

/// The plan a proposal brings, a new one or in place of another, if it does, and where it
/// would be placed.
struct NewPlan<'a> {
    file: &'a PlanFile,
    start: Option<Start>,
    today: Date,
}

impl<'a> NewPlan<'a> {
    fn of(changes: &'a [Change], plans: &BTreeMap<Id<Plan>, Plan>, today: Date) -> Option<Self> {
        changes.iter().find_map(|change| {
            let (file, follow, standing) = match change {
                Change::CreatePlan { plan, follow } => (plan, follow, None),
                Change::RewritePlan {
                    id, plan, follow, ..
                } => (plan, follow, plans.get(id).map(|old| old.standing)),
                _ => return None,
            };
            let goal = file.goal.as_ref().and_then(|goal| goal.date);
            let start = match standing {
                // It stays followed as it is.
                Some(Standing::Followed { starts, from_week }) => Some(Start { starts, from_week }),
                _ => follow.and_then(|follow| follow.start(file.weeks, goal, today).ok()),
            };
            Some(Self { file, start, today })
        })
    }

    fn date(&self, week: u16, day: PlanDay) -> Option<Date> {
        let start = self.start?;
        date_of(start.starts, start.from_week, week, day)
    }

    /// Its first and last day with a session, if it is placed.
    fn period(&self) -> Option<(Date, Date)> {
        let dates: Vec<Date> = self
            .file
            .sessions
            .iter()
            .filter_map(|session| self.date(session.week, session.day))
            .collect();
        bounds(dates.into_iter())
    }

    fn phases(&self) -> Vec<PreviewPhase> {
        let phase = |phase: &Phase| {
            let end = self.date(phase.last_week, PlanDay::Sunday);
            // One that begins in a week that is left out begins with the placing.
            let start = end.and_then(|_| {
                let first = self.date(phase.first_week, PlanDay::Monday);
                first.or(self.start.map(|start| start.starts))
            });
            let dates_text = match start.zip(end) {
                Some((start, end)) => days(start, end),
                None if phase.first_week == phase.last_week => {
                    format!("Week {}", phase.first_week)
                }
                None => format!("Weeks {} to {}", phase.first_week, phase.last_week),
            };
            PreviewPhase {
                name: phase.name.clone(),
                start,
                end,
                dates_text,
            }
        };
        self.file.phases.iter().map(phase).collect()
    }

    fn outline(&self) -> PlanOutline {
        let file = self.file;
        let goal = file.goal.as_ref().map(|goal| match goal.date {
            Some(date) if date < self.today => format!("{}, was {}", goal.name, day(date)),
            Some(date) => format!("{}, {}", goal.name, day(date)),
            None => goal.name.clone(),
        });
        let period = self.period();
        let facts = [
            count(file.weeks.into(), "week", "weeks"),
            count(file.sessions.len(), "session", "sessions"),
        ];
        let parts: Vec<String> = goal.iter().cloned().chain(facts).collect();
        PlanOutline {
            goal_text: goal.clone(),
            dates_text: period.map(|(first, last)| days(first, last)),
            name: file.name.clone(),
            facts_text: parts.join(" · "),
            goal,
            phases: self.phases(),
            first: period.map(|(first, _)| first),
            last: period.map(|(_, last)| last),
            sessions: number(file.sessions.len()),
        }
    }
}

/// What the changes say beyond the sessions of the calendar, in sentences.
fn notes(rehearsal: &Rehearsal, changes: &[Change]) -> Vec<String> {
    let name = |id: &Id<Plan>| {
        let plan = rehearsal.plans.get(id);
        plan.map_or("that is gone", |plan| plan.name.as_str())
    };
    let mut notes: Vec<String> = Vec::new();
    for change in changes {
        let note = match change {
            Change::CreatePlan { follow: None, .. } => "The new plan is not put on the calendar: \
                 following it does that."
                .to_owned(),
            Change::DuplicatePlan { id, .. } => format!(
                "A copy of the plan {} is made. It is not put on the calendar.",
                name(id)
            ),
            Change::RewritePlan { id, follow, .. } => {
                let stands = rehearsal.plans.get(id).map(|plan| plan.standing);
                let what = if matches!(stands, Some(Standing::Followed { .. })) {
                    "stays followed: what was ridden stays, and its other sessions on the \
                     calendar give way to the new ones"
                } else if follow.is_some() {
                    "is followed"
                } else {
                    "is not put on the calendar"
                };
                format!("The plan {} is replaced. It {what}.", name(id))
            }
            Change::RemovePlan { id, .. } => format!(
                "The plan {} is removed with its workouts and the sessions that were not \
                 ridden.",
                name(id)
            ),
            Change::StopPlan { id, .. } => {
                format!("The plan {} is no longer followed.", name(id))
            }
            Change::FollowPlan { id, .. } => format!("The plan {} is followed.", name(id)),
            Change::ReplacePlan { .. } => {
                "The plan itself changes, as the proposal says. That moves no session.".to_owned()
            }
            Change::CreateWorkout(_)
            | Change::ReplaceWorkout { .. }
            | Change::RemoveWorkout { .. } => {
                "The library changes, as the proposal says. Sessions that are planned keep the \
                 steps they have."
                    .to_owned()
            }
            Change::SetProfile(_) | Change::SetSetting(_) => {
                "Figures or settings change, as the proposal says. That moves no session."
                    .to_owned()
            }
            Change::AddPlanSession(_)
            | Change::ChangePlanSession { .. }
            | Change::RemovePlanSession { .. }
                if rehearsal.now == rehearsal.after =>
            {
                "The plan changes and the calendar stays as it is.".to_owned()
            }
            _ => continue,
        };
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    notes
}

/// What goes and what stays, in sentences. `sessions` are those that are touched,
/// `period` the time a plan is put into, if one is.
fn summary(
    rehearsal: &Rehearsal,
    changes: &[Change],
    sessions: &[PreviewSession],
    period: Option<(Date, Date)>,
    today: Date,
) -> Vec<String> {
    if let Some(why) = &rehearsal.refused {
        return vec![format!("It cannot be applied as things are now: {why}.")];
    }
    let mut summary = notes(rehearsal, changes);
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
    let Some((first, last)) = period.or(touched) else {
        return summary;
    };
    if period.is_some() {
        let beside = rehearsal
            .now
            .iter()
            .filter(|(id, _)| rehearsal.after.contains_key(id))
            .filter(|(_, session)| session.status == SessionStatus::Planned)
            .filter(|(_, session)| (first.max(today)..=last).contains(&session.date))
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
    let done = rehearsal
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

/// The first and the last of some days.
fn bounds(days: impl Iterator<Item = Date> + Clone) -> Option<(Date, Date)> {
    days.clone().min().zip(days.max())
}

fn preview(core: &Core, proposal: &Record<Proposal>, rider: Rider) -> Result<ProposalPreview> {
    let calendar = Calendar { core, rider };
    let today = calendar.rider.today;
    let changes = &proposal.data.draft.changes;
    let rehearsal = Rehearsal::of(core, proposal.id)?;
    let new_plan = NewPlan::of(changes, &rehearsal.plans, today);
    let touched = rehearsal.touched();
    let mut sessions: Vec<PreviewSession> = touched
        .iter()
        .filter_map(|touched| calendar.line(touched))
        .collect();
    sessions.sort_by(|a, b| (a.date, &a.title).cmp(&(b.date, &b.title)));
    // The time a plan is put into, if one is.
    let is_placing = changes.iter().any(|change| {
        matches!(
            change,
            Change::CreatePlan {
                follow: Some(_),
                ..
            } | Change::RewritePlan {
                follow: Some(_),
                ..
            } | Change::FollowPlan { .. }
        )
    });
    let added = sessions
        .iter()
        .filter(|session| session.change == SessionChange::Added);
    let period = is_placing
        .then(|| bounds(added.map(|session| session.date)))
        .flatten();
    let mut summary = summary(&rehearsal, changes, &sessions, period, today);
    if rehearsal.refused.is_none() {
        let going = core
            .store
            .read(|reader| Ok(going_by(reader, changes)))??;
        summary.extend(leaves_intervals_text(core, going).map(str::to_owned));
    }

    let before = calendar.weeks(rehearsal.now.values());
    let after = calendar.weeks(rehearsal.after.values());
    // The weeks that are touched, and all of a plan that is put there.
    let mut mondays: BTreeSet<Date> = touched
        .iter()
        .filter(|touched| touched.shows_a_change())
        .flat_map(|touched| [&touched.before, &touched.after])
        .flatten()
        .map(|session| monday(session.date))
        .collect();
    if let Some((first, last)) = period {
        let mut week = monday(first);
        while week <= last && mondays.len() < MOST_WEEKS {
            mondays.insert(week);
            week = week.saturating_add(1.week());
        }
    }
    let phases = new_plan.as_ref().map(NewPlan::phases).unwrap_or_default();
    let weeks = mondays
        .into_iter()
        .take(MOST_WEEKS)
        .map(|week| {
            // The later one, if a week is in two.
            let phase = phases
                .iter()
                .filter(|phase| {
                    phase
                        .start
                        .is_some_and(|start| start <= week.saturating_add(6.days()))
                        && phase.end.is_some_and(|end| end >= week)
                })
                .map(|phase| phase.name.clone())
                .next_back();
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
    if let Some((first, _)) = period {
        let until = monday(first).saturating_add(FIRST_WEEKS.weeks());
        sessions.retain(|session| session.date < until);
    }
    sessions.truncate(MOST_SESSIONS);
    Ok(ProposalPreview {
        proposal: proposal.id,
        plan: new_plan.map(|plan| plan.outline()),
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
            let pending = core.store.read(|reader| {
                let proposal = reader.find(id)?;
                let pending =
                    proposal.filter(|proposal| proposal.data.status == ProposalStatus::Pending);
                Ok(match pending {
                    Some(proposal) => core.rider(reader).map(|rider| Some((proposal, rider))),
                    None => Ok(None),
                })
            })??;
            pending
                .map(|(proposal, rider)| preview(core, &proposal, rider))
                .transpose()
        })
    }
}
