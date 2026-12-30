//! Which sessions still to come ride a workout of the library, and what becomes of them
//! when it is saved "in them too".
//!
//! A session holds its own copy of its workout ([`PlannedWorkout`]), which says where it
//! was taken from. Still to come, and so counted and changed, are:
//!
//! - of a plan that is followed, its sessions that are not ridden and whose day (the one
//!   in the calendar, else the plan's) is today or later;
//! - of any other plan, its sessions that the plan does not show as ridden: they have no
//!   day yet;
//! - in the calendar, what is not done and is today or later, whether a plan's or not.
//!
//! A session that is both a plan's and the calendar's counts once. A skipped one is not
//! ridden, so it counts. What is done, or past, is left as it is.
//!
//! A workout changed for one session is no longer the library's: whoever changes a
//! session's copy takes [`PlannedWorkout::origin`] away (or names another workout). So
//! such a session is not counted and not changed. If only its entry in the calendar was
//! changed so, its plan's session is left too.

use std::collections::{BTreeMap, BTreeSet};

use coach_core::model::{
    Id, LibraryWorkout, Plan, PlanSession, PlannedSession, PlannedWorkout, Record, SessionStatus,
    Standing,
};
use coach_store::{Error, Reader, Writer};
use jiff::civil::Date;

use crate::plan::date_in;
use crate::view::format::count;

/// The sessions to come that ride a workout.
#[derive(Debug, Default)]
pub(super) struct Uses {
    /// Sessions of plans; their entries of the calendar go with them.
    slots: Vec<Id<PlanSession>>,
    /// Entries of the calendar that stand alone, or differ from their session.
    entries: Vec<Id<PlannedSession>>,
    /// The plans that have any, by name.
    plans: BTreeMap<Id<Plan>, String>,
    /// Some are of no plan.
    has_loose: bool,
}

/// What is asked before such a workout is saved, in words.
#[derive(Debug, Clone)]
pub(super) struct Question {
    pub title_text: String,
    pub text: String,
    pub change_label: &'static str,
}

fn rides(workout: Option<&PlannedWorkout>, id: Id<LibraryWorkout>) -> bool {
    workout
        .and_then(|planned| planned.origin)
        .is_some_and(|origin| origin.id == id)
}

impl Uses {
    pub(super) fn of(
        reader: &Reader<'_>,
        id: Id<LibraryWorkout>,
        today: Date,
    ) -> Result<Self, Error> {
        let mut uses = Self::default();
        let mut seen = BTreeSet::new();
        for plan in reader.all::<Plan>()? {
            let entries = reader.entries_by_session(plan.id)?;
            let is_followed = matches!(plan.data.standing, Standing::Followed { .. });
            for session in reader.plan_sessions_of(plan.id)? {
                let entry = entries.get(&session.id);
                seen.extend(entry.map(|entry| entry.id));
                if entry.is_some_and(|entry| entry.data.status == SessionStatus::Done) {
                    continue;
                }
                let day = entry
                    .map(|entry| entry.data.date)
                    .or_else(|| date_in(&plan.data, &session.data));
                if is_followed && day.is_none_or(|day| day < today) {
                    continue;
                }
                // What is in the calendar is what will be ridden: an entry that was given
                // something else for itself takes its session out, plan and all.
                let planned = rides(session.data.workout.as_ref(), id);
                match entry {
                    Some(entry) if !rides(entry.data.workout.as_ref(), id) => continue,
                    _ if planned => uses.slots.push(session.id),
                    Some(entry) => uses.entries.push(entry.id),
                    None => continue,
                }
                uses.plans.insert(plan.id, plan.data.name.clone());
            }
        }
        for entry in reader.all::<PlannedSession>()? {
            let data = &entry.data;
            if seen.contains(&entry.id)
                || data.status == SessionStatus::Done
                || data.date < today
                || !rides(data.workout.as_ref(), id)
            {
                continue;
            }
            uses.entries.push(entry.id);
            match data.plan {
                Some(plan) => {
                    let name = reader.get(plan)?.data.name;
                    uses.plans.insert(plan, name);
                }
                None => uses.has_loose = true,
            }
        }
        Ok(uses)
    }

    fn count(&self) -> usize {
        self.slots.len() + self.entries.len()
    }

    /// What to ask; none if nothing to come rides it.
    pub(super) fn question(&self) -> Option<Question> {
        let number = self.count();
        if number == 0 {
            return None;
        }
        let sessions = count(number, "session", "sessions");
        let mut plans = self.plans.values();
        let title_text = match (plans.next(), self.plans.len(), self.has_loose) {
            (Some(name), 1, false) => format!("Used by {sessions} of {name}"),
            (_, plans @ 2.., false) => format!("Used by {sessions} of {plans} plans"),
            _ => format!("Used by {sessions}"),
        };
        let (text, change_label) = if number == 1 {
            (
                "Change it in the session still to come too, or keep that one as it is and \
                 save this as a new workout. Sessions already ridden do not change.",
                "Change it too",
            )
        } else {
            (
                "Change it in the sessions still to come too, or keep them as they are and \
                 save this as a new workout. Sessions already ridden do not change.",
                "Change them too",
            )
        };
        Some(Question {
            title_text,
            text: text.to_owned(),
            change_label,
        })
    }

    /// Puts the workout, as `record` has it now, in the place of the copies of these
    /// sessions. A title that was the workout's name follows it. Everything else of a
    /// session, and every other entry of the calendar, stays as it is.
    pub(super) fn renew(
        &self,
        writer: &mut Writer<'_>,
        record: &Record<LibraryWorkout>,
    ) -> Result<(), Error> {
        let calendar = writer.all::<PlannedSession>()?;
        for &slot in &self.slots {
            let mut session = writer.get(slot)?.data;
            renew(&mut session.title, &mut session.workout, record);
            writer.change_plan_session(slot, session, None)?;
            // The calendar follows the plan in all that the plan says; here only the
            // workout changes, and only in what is still to come.
            for before in calendar.iter().filter(|row| row.data.slot == Some(slot)) {
                let mut after = before.data.clone();
                if after.status != SessionStatus::Done
                    && after.date >= writer.today()
                    && rides(after.workout.as_ref(), record.id)
                {
                    renew(&mut after.title, &mut after.workout, record);
                }
                writer.update(before.id, after, None)?;
            }
        }
        for &entry in &self.entries {
            let mut data = writer.get(entry)?.data;
            renew(&mut data.title, &mut data.workout, record);
            writer.update(entry, data, None)?;
        }
        Ok(())
    }
}

/// Takes the workout anew into a session that rides it.
fn renew(
    title: &mut String,
    workout: &mut Option<PlannedWorkout>,
    record: &Record<LibraryWorkout>,
) {
    if let Some(old) = workout
        && old.workout.name == *title
    {
        title.clone_from(&record.data.workout.name);
    }
    *workout = Some(PlannedWorkout::from(record));
}
