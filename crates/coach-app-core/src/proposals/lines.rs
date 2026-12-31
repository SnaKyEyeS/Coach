//! What a proposal says: each change in words, and what it changes field by field, as
//! things are before it and after. Whoever accepts it has to see all of what he accepts.

use std::sync::Arc;

use coach_core::model::settings::{SettingKind, SettingValue, find};
use coach_core::model::{
    Change, EntityLink, Follow, GoalEvent, Id, LibraryWorkout, Phase, Plan, PlanDay, PlanFile,
    PlanSession, PlannedSession, Profile, ProfileEntry, ProfileValue, Reversal, Ride, RideOrigin,
    SessionStatus, SettingChange,
};
use coach_core::workout::Workout;
use coach_store::{Entity, Reader};
use jiff::civil::Date;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::app::{Core, Rider};
use crate::open_plan::day_name;
use crate::preview::WorkoutPreview;
use crate::rider::{field_name, value_text};
use crate::view::format::{count, day, length};

/// A change in words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeLine {
    /// The day of the calendar it is about, as it was before the change, also when the
    /// change has been made; none if it is about something else.
    pub date: Option<Date>,
    /// That in words: "Fri 25 Dec".
    pub day: Option<String>,
    /// The same.
    pub date_text: Option<String>,
    /// What changes: "Sweet spot 3 × 12 moves to Sat 26 Dec".
    pub text: String,
    /// Everything it changes, field by field; of what is added all there is, of what is
    /// removed all there was. The steps of a workout are in `workout`.
    pub fields: Vec<FieldChange>,
    /// The workout before and after, if it is another, or comes or goes with the change.
    pub workout: Option<WorkoutChange>,
}

/// A field that changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    /// Its name: "Notes".
    pub name: String,
    /// What it says now; none if nothing. Several lines for phases and notes.
    pub before: Option<String>,
    /// What it would say; none if nothing.
    pub after: Option<String>,
    /// All of it: "Title: Endurance → Rest".
    pub text: String,
}

/// A workout that changes, as it is shown elsewhere: with its strip and its steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkoutChange {
    /// As it is; none if there is none.
    pub before: Option<Arc<WorkoutPreview>>,
    /// As it would be; none if there would be none.
    pub after: Option<Arc<WorkoutPreview>>,
}

impl ChangeLine {
    fn new(date: Option<Date>, text: String) -> Self {
        Self {
            date,
            day: date.map(day),
            date_text: date.map(day),
            text,
            fields: Vec::new(),
            workout: None,
        }
    }

    /// Both in one line.
    pub fn whole(&self) -> String {
        match &self.day {
            Some(day) => format!("{day}: {}", self.text),
            None => self.text.clone(),
        }
    }
}

/// The value the figure had when the proposal was made for it. `reversal` is what the proposal
/// has changed, if it was carried out: a value of the same day is only there any more.
pub(super) fn before(
    profile: &Profile,
    entry: &ProfileEntry,
    reversal: &[Reversal],
) -> Option<ProfileValue> {
    let field = entry.value.field();
    let replaced = reversal.iter().find_map(|step| match step {
        Reversal::Thing { before, .. } => {
            let former = before.as_ref()?.data.clone();
            let former: ProfileEntry = serde_json::from_value(former).ok()?;
            let is_it = former.from == entry.from && former.value.field() == field;
            is_it.then_some(former.value)
        }
        Reversal::Setting { .. } => None,
    });
    if replaced.is_some() {
        return replaced;
    }
    let earlier = profile
        .series(field)
        .take_while(|known| known.from <= entry.from)
        // Once accepted, its own value is the last.
        .filter(|known| *known != entry)
        .last();
    earlier.map(|known| known.value.clone())
}

/// What is needed to describe a proposal: things as they were before it was carried out.
pub(super) struct Before<'a> {
    pub(super) core: &'a Core,
    pub(super) rider: &'a Rider,
    /// What it has changed, with what was there; nothing if it was not carried out.
    pub(super) reversal: &'a [Reversal],
    pub(super) reader: &'a Reader<'a>,
}

impl Before<'_> {
    /// `None` if it is gone and nobody has kept it.
    pub(super) fn find<T: Entity + DeserializeOwned>(&self, id: Id<T>) -> Option<T> {
        let key = id.to_string();
        let former = self.reversal.iter().find_map(|step| match step {
            // The first: a proposal may change the same thing twice.
            Reversal::Thing { id, before, .. } if *id == key => before.as_ref(),
            _ => None,
        });
        match former {
            Some(former) => serde_json::from_value(former.data.clone()).ok(),
            None => self.reader.find(id).ok().flatten().map(|found| found.data),
        }
    }

    fn setting(&self, key: &str) -> Option<SettingValue> {
        let former = self.reversal.iter().find_map(|step| match step {
            Reversal::Setting { key: k, before, .. } if k == key => Some(before.clone()),
            _ => None,
        });
        let unset = || find(key).map(|spec| spec.default_value());
        match former {
            Some(before) => before.or_else(unset),
            None => {
                let settings = self.reader.settings().ok()?;
                settings
                    .into_iter()
                    .find(|state| state.spec.key == key)
                    .map(|state| state.value)
            }
        }
    }

    fn preview(&self, workout: &Workout, date: Option<Date>) -> Arc<WorkoutPreview> {
        let today = self.rider.today;
        let judge = self
            .rider
            .judge_on(date.map_or(today, |date| date.min(today)));
        self.core.preview(workout, &judge)
    }

    /// The plans a proposal is about, each once, in the order of the changes. `created`
    /// is what accepting it has made.
    pub(super) fn plans(&self, changes: &[Change], created: &[EntityLink]) -> Vec<Id<Plan>> {
        let of_session = |id| self.find::<PlannedSession>(id)?.plan;
        let of_workout = |id| self.find::<LibraryWorkout>(id)?.plan;
        let mut plans = Vec::new();
        for change in changes {
            let of: [Option<Id<Plan>>; 2] = match change {
                Change::SetProfile(_) | Change::SetSetting(_) | Change::CreatePlan { .. } => {
                    [None, None]
                }
                Change::CreateSession(session) => [session.plan, None],
                Change::ReplaceSession { id, .. }
                | Change::MoveSession { id, .. }
                | Change::LinkRide { id, .. }
                | Change::RemoveSession { id, .. } => [of_session(*id), None],
                Change::CreateWorkout(workout) => [workout.plan, None],
                Change::ReplaceWorkout { id, workout, .. } => [of_workout(*id), workout.plan],
                Change::RemoveWorkout { id, .. } => [of_workout(*id), None],
                Change::ReplacePlan { id, .. }
                | Change::RewritePlan { id, .. }
                | Change::RemovePlan { id, .. }
                | Change::FollowPlan { id, .. }
                | Change::StopPlan { id, .. }
                | Change::DuplicatePlan { id, .. } => [Some(*id), None],
                Change::AddPlanSession(session) => [Some(session.plan), None],
                Change::ChangePlanSession { session, .. } => [Some(session.plan), None],
                Change::RemovePlanSession { id, .. } => {
                    [self.find::<PlanSession>(*id).map(|old| old.plan), None]
                }
            };
            plans.extend(of.into_iter().flatten());
        }
        plans.extend(created.iter().filter_map(|link| match link {
            EntityLink::Plan(id) => Some(*id),
            _ => None,
        }));
        let mut seen = Vec::new();
        plans.retain(|plan| {
            let is_new = !seen.contains(plan);
            seen.push(*plan);
            is_new
        });
        plans
    }

    fn plan_name(&self, id: Option<Id<Plan>>) -> Option<String> {
        self.find(id?).map(|plan| plan.name)
    }

    /// The workout before and after, unless it stays the same.
    fn workout(
        &self,
        before: Option<(&Workout, Option<Date>)>,
        after: Option<(&Workout, Option<Date>)>,
    ) -> Option<WorkoutChange> {
        let is_same = before.map(|(workout, _)| workout) == after.map(|(workout, _)| workout);
        let shown = |(workout, date): (&Workout, Option<Date>)| self.preview(workout, date);
        (!is_same).then(|| WorkoutChange {
            before: before.map(shown),
            after: after.map(shown),
        })
    }
}

/// The fields that are not the same before and after.
#[derive(Default)]
struct Fields(Vec<FieldChange>);

impl Fields {
    fn add(&mut self, name: &str, before: Option<String>, after: Option<String>) {
        let told = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        let (before, after) = (told(before), told(after));
        if before != after {
            let side = |text: &Option<String>| text.clone().unwrap_or_else(|| "nothing".to_owned());
            self.0.push(FieldChange {
                text: format!("{name}: {} → {}", side(&before), side(&after)),
                name: name.to_owned(),
                before,
                after,
            });
        }
    }

    /// The fields of a session. What became of it is told only if that changes, too.
    fn session(
        things: &Before<'_>,
        before: Option<&PlannedSession>,
        after: Option<&PlannedSession>,
    ) -> Self {
        let mut fields = Self::default();
        let both = |pick: &dyn Fn(&PlannedSession) -> Option<String>| {
            (before.and_then(pick), after.and_then(pick))
        };
        let mut add = |name, (before, after)| fields.add(name, before, after);
        add("Name", both(&|s| Some(s.title.clone())));
        add("Day", both(&|s| Some(day(s.date))));
        let protocol = things.rider.protocol;
        let test = |s: &PlannedSession| Some(format!("{}: {}", s.test?.name(), protocol.name()));
        add("Test", both(&test));
        add(
            "Length",
            both(&|s| Some(length(s.planned_duration(protocol)?))),
        );
        add("Notes", both(&|s| Some(s.notes.clone())));
        add("Plan", both(&|s| things.plan_name(s.plan)));
        if before.is_some() && after.is_some() {
            add("Stands", both(&|s| Some(status_label(s.status).to_owned())));
        }
        fields
    }

    /// The fields of a session of a plan.
    fn plan_session(
        things: &Before<'_>,
        before: Option<&PlanSession>,
        after: Option<&PlanSession>,
    ) -> Self {
        let mut fields = Self::default();
        let both = |pick: &dyn Fn(&PlanSession) -> Option<String>| {
            (before.and_then(pick), after.and_then(pick))
        };
        let mut add = |name, (before, after)| fields.add(name, before, after);
        add("Name", both(&|s| Some(s.title.clone())));
        add("Week", both(&|s| Some(s.week.to_string())));
        add("Weekday", both(&|s| Some(day_name(s.day).to_owned())));
        let protocol = things.rider.protocol;
        let test = |s: &PlanSession| Some(format!("{}: {}", s.test?.name(), protocol.name()));
        add("Test", both(&test));
        let planned = |s: &PlanSession| s.planned_on(Date::ZERO, None).planned_duration(protocol);
        add("Length", both(&|s| Some(length(planned(s)?))));
        add("Notes", both(&|s| Some(s.notes.clone())));
        fields
    }

    /// The fields of a workout, without its steps.
    fn workout(before: Option<&Workout>, after: Option<&Workout>) -> Self {
        let mut fields = Self::default();
        let both = |pick: &dyn Fn(&Workout) -> String| (before.map(pick), after.map(pick));
        let mut add = |name, (before, after)| fields.add(name, before, after);
        add("Workout", both(&|w| w.name.clone()));
        add("Description", both(&|w| w.description.clone()));
        add("Tags", both(&|w| w.tags.join(", ")));
        fields
    }

    fn library(
        things: &Before<'_>,
        before: Option<&LibraryWorkout>,
        after: Option<&LibraryWorkout>,
    ) -> Self {
        let mut fields = Self::workout(before.map(|w| &w.workout), after.map(|w| &w.workout));
        let code = |workout: &LibraryWorkout| workout.code.clone();
        fields.add("Code", before.and_then(code), after.and_then(code));
        let plan = |workout: &LibraryWorkout| things.plan_name(workout.plan);
        fields.add("Plan", before.and_then(plan), after.and_then(plan));
        fields
    }

    fn plan(before: Option<&PlanSide<'_>>, after: Option<&PlanSide<'_>>) -> Self {
        let mut fields = Self::default();
        let both = |pick: &dyn Fn(&PlanSide<'_>) -> Option<String>| {
            (before.and_then(pick), after.and_then(pick))
        };
        let mut add = |name, (before, after)| fields.add(name, before, after);
        add("Name", both(&|p| Some(p.name.to_owned())));
        add("Goal", both(&|p| Some(p.goal?.name.clone())));
        add("Day of the goal", both(&|p| Some(whole_day(p.goal?.date?))));
        add("Notes on the goal", both(&|p| Some(p.goal?.notes.clone())));
        add("Weeks", both(&|p| Some(p.weeks.to_string())));
        add("Phases", both(&|p| Some(phases_text(p.phases))));
        add("Notes", both(&|p| Some(p.notes.to_owned())));
        fields
    }
}

/// What of a plan can change, whether it is one of the store or one in a file.
struct PlanSide<'a> {
    name: &'a str,
    goal: Option<&'a GoalEvent>,
    weeks: u16,
    phases: &'a [Phase],
    notes: &'a str,
}

impl<'a> From<&'a Plan> for PlanSide<'a> {
    fn from(plan: &'a Plan) -> Self {
        Self {
            name: &plan.name,
            goal: plan.goal.as_ref(),
            weeks: plan.weeks,
            phases: &plan.phases,
            notes: &plan.notes,
        }
    }
}

impl<'a> From<&'a PlanFile> for PlanSide<'a> {
    fn from(file: &'a PlanFile) -> Self {
        Self {
            name: &file.name,
            goal: file.goal.as_ref(),
            weeks: file.weeks,
            phases: &file.phases,
            notes: &file.notes,
        }
    }
}

fn whole_day(date: Date) -> String {
    date.strftime("%a %-d %b %Y").to_string()
}

/// Each phase on a line of its own, with what it is for.
fn phases_text(phases: &[Phase]) -> String {
    let line = |phase: &Phase| {
        let weeks = if phase.first_week == phase.last_week {
            format!("week {}", phase.first_week)
        } else {
            format!("weeks {} to {}", phase.first_week, phase.last_week)
        };
        match phase.notes.trim() {
            "" => format!("{}: {weeks}", phase.name),
            notes => format!("{}: {weeks}. {notes}", phase.name),
        }
    };
    phases.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// How a plan would be followed: "followed from Mon 4 Jan, beginning with week 5".
fn following(follow: &Follow) -> String {
    let start = match follow.starts {
        Some(starts) => format!("followed from {}", day(starts)),
        None => "followed so that it ends on its goal".to_owned(),
    };
    match follow.from_week {
        Some(week) if week > 1 => format!("{start}, beginning with week {week}"),
        _ => start,
    }
}

/// Where a session of a plan stands: "week 3, Tuesday".
fn slot_text(week: u16, day: PlanDay) -> String {
    format!("week {week}, {}", day_name(day))
}

fn status_label(status: SessionStatus) -> &'static str {
    match status {
        SessionStatus::Planned => "to do",
        SessionStatus::Done => "done",
        SessionStatus::Skipped => "skipped",
    }
}

/// A value of a setting in the words of the settings page.
fn setting_text(key: &str, value: &SettingValue) -> String {
    let kind = find(key).map(|spec| spec.kind);
    match (kind, value) {
        (_, SettingValue::Bool(is_on)) => if *is_on { "on" } else { "off" }.to_owned(),
        (Some(SettingKind::Choice { options, .. }), SettingValue::Text(value)) => {
            let option = options.iter().find(|option| option.value == value);
            option.map_or_else(|| value.clone(), |option| option.label.to_owned())
        }
        (Some(SettingKind::Integer { unit, .. } | SettingKind::Number { unit, .. }), value) => {
            format!("{value} {unit}").trim_end().to_owned()
        }
        _ => value.to_string(),
    }
}

/// What changes, in a sentence's end: "its workout and its notes".
fn list_of(fields: &[FieldChange], workout: Option<&WorkoutChange>) -> String {
    let mut names: Vec<String> = Vec::new();
    names.extend(workout.map(|_| "its steps".to_owned()));
    for field in fields {
        names.push(match &*field.name {
            "Day of the goal" => "the day of its goal".to_owned(),
            "Notes on the goal" => "the notes on its goal".to_owned(),
            "Stands" => "where it stands".to_owned(),
            "Workout" => "the name of its workout".to_owned(),
            name => format!("its {}", name.to_lowercase()),
        });
    }
    match names.split_last() {
        None => "nothing".to_owned(),
        Some((last, [])) => last.clone(),
        Some((last, first)) => format!("{} and {last}", first.join(", ")),
    }
}

/// A change in words and field by field. What it acts on may be gone by now.
pub(super) fn describe(change: &Change, profile: &Profile, things: &Before<'_>) -> ChangeLine {
    match change {
        Change::SetProfile(entry) => figure(entry, profile, things.reversal),
        Change::SetSetting(change) => setting(change, things),
        Change::CreateSession(new) => {
            let text = format!("{} is added", new.title);
            session(things, None, Some(new), text)
        }
        Change::ReplaceSession {
            id, session: new, ..
        } => replaced_session(things, *id, new),
        Change::MoveSession { id, to, .. } => {
            let old = things.find(*id);
            let title = old.as_ref().map_or("A session", |old| &old.title);
            let text = format!("{title} moves to {}", day(*to));
            let new = old.clone().map(|mut session| {
                session.date = *to;
                session
            });
            session(things, old.as_ref(), new.as_ref(), text)
        }
        Change::LinkRide { id, ride, .. } => {
            let old: Option<PlannedSession> = things.find(*id);
            let ride_of: Option<Ride> = things.find(*ride);
            let title = old.as_ref().map_or("a session", |old| &old.title);
            let which = ride_of.as_ref().map_or_else(
                || "A ride".to_owned(),
                |ride| format!("The ride of {}", day(ride.facts.date)),
            );
            let text = format!("{which} is linked to {title}");
            let new = old.clone().map(|mut session| {
                let from_file = ride_of
                    .as_ref()
                    .is_some_and(|ride| ride.origin == RideOrigin::Import);
                session.fulfil(*ride, ride_of.map(|ride| ride.facts.date), from_file);
                session
            });
            session(things, old.as_ref(), new.as_ref(), text)
        }
        Change::RemoveSession { id, .. } => {
            let old = things.find(*id);
            let title = old.as_ref().map_or("A session", |old| &old.title);
            session(things, old.as_ref(), None, format!("{title} is removed"))
        }
        Change::CreateWorkout(new) => library(things, None, Some(new), &|_| {
            format!("New workout: {}", new.workout.name)
        }),
        Change::ReplaceWorkout { id, workout, .. } => {
            let old = things.find(*id);
            let name = old
                .as_ref()
                .map_or(&workout.workout.name, |old| &old.workout.name);
            library(things, old.as_ref(), Some(workout), &|what| {
                format!("The workout {name} changes: {what}")
            })
        }
        Change::RemoveWorkout { id, .. } => {
            let old = things.find(*id);
            let name = old.as_ref().map_or("a workout", |old| &old.workout.name);
            library(things, old.as_ref(), None, &|_| {
                format!("{name} is taken out of the library")
            })
        }
        Change::CreatePlan { plan: file, follow } => {
            let mut text = format!("New plan: {}, {}", file.name, content(file));
            if let Some(follow) = follow {
                text = format!("{text}, {}", following(follow));
            }
            plan(None, Some(&file.into()), &|_| text.clone())
        }
        Change::ReplacePlan { id, plan: new, .. } => {
            let old = things.find(*id);
            let name = old.as_ref().map_or(&new.name, |old: &Plan| &old.name);
            let old = old.as_ref().map(PlanSide::from);
            plan(old.as_ref(), Some(&new.into()), &|what| {
                format!("The plan {name} changes: {what}")
            })
        }
        Change::RewritePlan {
            id,
            plan: file,
            follow,
            ..
        } => {
            let old = things.find(*id);
            let name = old.as_ref().map_or(&file.name, |old: &Plan| &old.name);
            let mut text = format!("The plan {name} is replaced: {}", content(file));
            if let Some(follow) = follow {
                text = format!("{text}, {}", following(follow));
            }
            let old = old.as_ref().map(PlanSide::from);
            plan(old.as_ref(), Some(&file.into()), &|_| text.clone())
        }
        Change::RemovePlan { id, .. } => {
            let old = things.find(*id);
            let name = old.as_ref().map_or("a plan", |old: &Plan| &old.name);
            let old = old.as_ref().map(PlanSide::from);
            plan(old.as_ref(), None, &|_| {
                format!("Plan {name} removed, with its workouts and unridden sessions")
            })
        }
        Change::FollowPlan { id, follow, .. } => {
            let name = named(things, *id);
            ChangeLine::new(None, format!("The plan {name} is {}", following(follow)))
        }
        Change::StopPlan { id, .. } => {
            let name = named(things, *id);
            let text =
                format!("Plan {name} no longer followed: unridden sessions leave the calendar");
            ChangeLine::new(None, text)
        }
        Change::DuplicatePlan { id, name: copy, .. } => {
            let name = named(things, *id);
            let text = match copy {
                Some(copy) => format!("A copy of the plan {name} is made: {copy}"),
                None => format!("A copy of the plan {name} is made"),
            };
            ChangeLine::new(None, text)
        }
        Change::AddPlanSession(new) => {
            let text = format!(
                "{} is added to the plan {}, {}",
                new.title,
                named(things, new.plan),
                slot_text(new.week, new.day)
            );
            plan_session(things, None, Some(new), text)
        }
        Change::ChangePlanSession {
            id, session: new, ..
        } => changed_plan_session(things, *id, new),
        Change::RemovePlanSession { id, .. } => {
            let old: Option<PlanSession> = things.find(*id);
            let text = match &old {
                Some(old) => format!(
                    "{} is taken out of the plan {}, {}",
                    old.title,
                    named(things, old.plan),
                    slot_text(old.week, old.day)
                ),
                None => "A session is taken out of a plan".to_owned(),
            };
            plan_session(things, old.as_ref(), None, text)
        }
    }
}

/// What a plan file holds: "3 sessions and 1 workout".
fn content(file: &PlanFile) -> String {
    format!(
        "{} and {}",
        count(file.sessions.len(), "session", "sessions"),
        count(file.workouts.len(), "workout", "workouts")
    )
}

/// What a plan is called, also if it is gone.
fn named(things: &Before<'_>, id: Id<Plan>) -> String {
    things
        .plan_name(Some(id))
        .unwrap_or_else(|| "that is gone".to_owned())
}

fn plan_session(
    things: &Before<'_>,
    old: Option<&PlanSession>,
    new: Option<&PlanSession>,
    text: String,
) -> ChangeLine {
    fn steps(session: &PlanSession) -> Option<&Workout> {
        Some(&session.workout.as_ref()?.workout)
    }
    let mut fields = Fields::plan_session(things, old, new);
    let (before, after) = (old.and_then(steps), new.and_then(steps));
    if before != after {
        fields.0.extend(Fields::workout(before, after).0);
    }
    ChangeLine {
        workout: things.workout(
            before.map(|workout| (workout, None)),
            after.map(|workout| (workout, None)),
        ),
        fields: fields.0,
        ..ChangeLine::new(None, text)
    }
}

fn changed_plan_session(things: &Before<'_>, id: Id<PlanSession>, new: &PlanSession) -> ChangeLine {
    let old: Option<PlanSession> = things.find(id);
    let mut line = plan_session(things, old.as_ref(), Some(new), String::new());
    let title = old.as_ref().map_or("A session", |old| &old.title);
    let of = format!("{title} of the plan {}", named(things, new.plan));
    let is_moved = old
        .as_ref()
        .is_some_and(|old| (old.week, old.day) != (new.week, new.day));
    // Where it goes is said, the rest is named.
    let rest: Vec<_> = line
        .fields
        .iter()
        .filter(|field| !is_moved || !matches!(&*field.name, "Week" | "Weekday"))
        .cloned()
        .collect();
    let others = list_of(&rest, line.workout.as_ref());
    line.text = if !is_moved {
        format!("{of} changes: {others}")
    } else {
        let to = format!("{of} moves to {}", slot_text(new.week, new.day));
        if rest.is_empty() && line.workout.is_none() {
            to
        } else {
            format!("{to}; also: {others}")
        }
    };
    line
}

/// A figure: its text has both values already, so there are no fields to tell.
fn figure(entry: &ProfileEntry, profile: &Profile, reversal: &[Reversal]) -> ChangeLine {
    let name = field_name(entry.value.field());
    let (number, unit) = value_text(&entry.value);
    let old = before(profile, entry, reversal);
    let begin = old.map(|old| format!("{} → ", value_text(&old).0));
    let text = format!("{name} {}{number} {unit}", begin.unwrap_or_default());
    ChangeLine::new(None, text.trim_end().to_owned())
}

fn setting(change: &SettingChange, things: &Before<'_>) -> ChangeLine {
    let label = find(&change.key).map_or(&*change.key, |spec| spec.label);
    let after = setting_text(&change.key, &change.value);
    let before = things.setting(&change.key);
    let before = before.map(|before| setting_text(&change.key, &before));
    let mut fields = Fields::default();
    fields.add(label, before, Some(after.clone()));
    ChangeLine {
        fields: fields.0,
        ..ChangeLine::new(None, format!("Setting \"{label}\" becomes \"{after}\""))
    }
}

fn session(
    things: &Before<'_>,
    old: Option<&PlannedSession>,
    new: Option<&PlannedSession>,
    text: String,
) -> ChangeLine {
    fn steps(session: &PlannedSession) -> Option<&Workout> {
        Some(&session.workout.as_ref()?.workout)
    }
    let dated = |session: Option<&'_ PlannedSession>| session.map(|session| session.date);
    let mut fields = Fields::session(things, old, new);
    let (before, after) = (old.and_then(steps), new.and_then(steps));
    if before != after {
        fields.0.extend(Fields::workout(before, after).0);
    }
    ChangeLine {
        workout: things.workout(
            before.map(|workout| (workout, dated(old))),
            after.map(|workout| (workout, dated(new))),
        ),
        fields: fields.0,
        ..ChangeLine::new(dated(old.or(new)), text)
    }
}

fn replaced_session(
    things: &Before<'_>,
    id: Id<PlannedSession>,
    new: &PlannedSession,
) -> ChangeLine {
    let old = things.find(id);
    let mut line = session(things, old.as_ref(), Some(new), String::new());
    let title = old.as_ref().map_or("A session", |old| &old.title);
    // The name and the day are said, the rest is named.
    let (said, rest): (Vec<_>, Vec<_>) = line
        .fields
        .iter()
        .cloned()
        .partition(|field| matches!(&*field.name, "Name" | "Day"));
    let becomes = format!("{title} becomes {}, {}", new.title, day(new.date));
    line.text = match (said.is_empty(), rest.is_empty() && line.workout.is_none()) {
        (false, true) => becomes,
        (false, false) => format!("{becomes}; also: {}", list_of(&rest, line.workout.as_ref())),
        (true, _) => format!("{title} changes: {}", list_of(&rest, line.workout.as_ref())),
    };
    line
}

fn library(
    things: &Before<'_>,
    old: Option<&LibraryWorkout>,
    new: Option<&LibraryWorkout>,
    text: &dyn Fn(&str) -> String,
) -> ChangeLine {
    let fields = Fields::library(things, old, new).0;
    let workout = things.workout(
        old.map(|old| (&old.workout, None)),
        new.map(|new| (&new.workout, None)),
    );
    ChangeLine {
        workout: workout.clone(),
        fields: fields.clone(),
        ..ChangeLine::new(None, text(&list_of(&fields, workout.as_ref())))
    }
}

fn plan(
    old: Option<&PlanSide<'_>>,
    new: Option<&PlanSide<'_>>,
    text: &dyn Fn(&str) -> String,
) -> ChangeLine {
    let fields = Fields::plan(old, new).0;
    ChangeLine {
        fields: fields.clone(),
        ..ChangeLine::new(None, text(&list_of(&fields, None)))
    }
}
