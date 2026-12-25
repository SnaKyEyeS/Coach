//! What a proposal says: each change in words, and what it changes field by field, as
//! things are before it and after. Whoever accepts it has to see all of what he accepts.

use std::sync::Arc;

use coach_core::model::settings::{SettingKind, SettingValue, find};
use coach_core::model::{
    Change, GoalEvent, Id, LibraryWorkout, Phase, Plan, PlannedSession, Profile, ProfileEntry,
    ProfileValue, Reversal, SessionStatus, SettingChange,
};
use coach_core::workout::Workout;
use coach_store::{Entity, Reader};
use jiff::civil::Date;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::app::{Core, Rider};
use crate::preview::WorkoutPreview;
use crate::rider::{field_name, value_text};
use crate::view::format::{day, length};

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
    fn find<T: Entity + DeserializeOwned>(&self, id: Id<T>) -> Option<T> {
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
        add("Day of the goal", both(&|p| Some(whole_day(p.goal?.date))));
        add("Notes on the goal", both(&|p| Some(p.goal?.notes.clone())));
        add("Phases", both(&|p| Some(phases_text(p.phases))));
        add("Notes", both(&|p| Some(p.notes.to_owned())));
        add(
            "Put aside",
            both(&|p| p.is_archived.then(|| "yes".to_owned())),
        );
        fields
    }
}

/// What of a plan can change, whether it is one of the store or one in a file.
struct PlanSide<'a> {
    name: &'a str,
    goal: Option<&'a GoalEvent>,
    phases: &'a [Phase],
    notes: &'a str,
    is_archived: bool,
}

impl<'a> From<&'a Plan> for PlanSide<'a> {
    fn from(plan: &'a Plan) -> Self {
        Self {
            name: &plan.name,
            goal: plan.goal.as_ref(),
            phases: &plan.phases,
            notes: &plan.notes,
            is_archived: plan.is_archived,
        }
    }
}

fn whole_day(date: Date) -> String {
    date.strftime("%a %-d %b %Y").to_string()
}

/// Each phase on a line of its own, with what it is for.
fn phases_text(phases: &[Phase]) -> String {
    let line = |phase: &Phase| {
        let days = format!("{} to {}", whole_day(phase.start), whole_day(phase.end));
        match phase.notes.trim() {
            "" => format!("{}: {days}", phase.name),
            notes => format!("{}: {days}. {notes}", phase.name),
        }
    };
    phases.iter().map(line).collect::<Vec<_>>().join("\n")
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
        Change::CreatePlan(file) => {
            let text = format!(
                "New plan: {}, {} sessions and {} workouts",
                file.name,
                file.sessions.len(),
                file.workouts.len()
            );
            let side = PlanSide {
                name: &file.name,
                goal: file.goal.as_ref(),
                phases: &file.phases,
                notes: &file.notes,
                is_archived: false,
            };
            plan(None, Some(&side), &|_| text.clone())
        }
        Change::ReplacePlan { id, plan: new, .. } => {
            let old = things.find(*id);
            let name = old.as_ref().map_or(&new.name, |old: &Plan| &old.name);
            let old = old.as_ref().map(PlanSide::from);
            plan(old.as_ref(), Some(&new.into()), &|what| {
                format!("The plan {name} changes: {what}")
            })
        }
        Change::RemovePlan { id, .. } => {
            let old = things.find(*id);
            let name = old.as_ref().map_or("a plan", |old: &Plan| &old.name);
            let old = old.as_ref().map(PlanSide::from);
            plan(old.as_ref(), None, &|_| {
                format!(
                    "The plan {name} is removed, with its workouts and its sessions still to do"
                )
            })
        }
    }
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
