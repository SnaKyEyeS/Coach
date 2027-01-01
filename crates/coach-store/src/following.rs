//! Plans and the calendar: the one place that says what following, stopping and changing
//! a plan do to it.
//!
//! The plan's sessions ([`PlanSession`]) are the truth about the plan. A followed plan has
//! entries in the calendar besides, each naming the session it stands for (its slot), and
//! every function here keeps the two together within the transaction of its writer. What is
//! done on the calendar (a session moved, skipped, removed, ridden) changes the calendar
//! only.
//!
//! - An entry *belongs to the present following* if it was first put on the day on which
//!   this following places its session ([`is_of_following`]). What was ridden before is
//!   history and is left alone.
//! - An entry that is done is never changed or taken off. A session of a followed plan
//!   whose entry is done has been *ridden*: it is not moved, changed or taken out.

use std::collections::BTreeMap;

use coach_core::model::{
    Follow, Id, LibraryWorkout, Plan, PlanFile, PlanSession, PlannedSession, Record, Ride,
    RideOrigin, SessionStatus, Source, Standing, date_of, place,
};
use coach_core::problem::{Problems, Validate as _};
use jiff::civil::Date;

use crate::{Error, Reader, Writer};

/// The day an entry of the calendar was first put on.
fn planned_for(session: &PlannedSession) -> Date {
    session.moved_from.unwrap_or(session.date)
}

/// Whether an entry of the calendar is of the present following of its plan: the plan is
/// followed, and the entry was first put on the day on which the following places
/// `session`, the one it stands for.
fn is_of_following(standing: Standing, session: &PlanSession, entry: &PlannedSession) -> bool {
    let Standing::Followed { starts, from_week } = standing else {
        return false;
    };
    date_of(starts, from_week, session.week, session.day) == Some(planned_for(entry))
}

fn is_done(row: &Record<PlannedSession>) -> bool {
    row.data.status == SessionStatus::Done
}

fn refused(what: &'static str, place: &str, why: impl Into<String>) -> Error {
    Error::Invalid {
        what,
        problems: Problems::one(place, why.into()),
    }
}

/// A name with "(copy)", which fits where the name did.
fn copy_of(name: &str) -> String {
    const SUFFIX: &str = " (copy)";
    let kept: String = name.chars().take(200 - SUFFIX.len()).collect();
    format!("{kept}{SUFFIX}")
}

impl Reader<'_> {
    /// Whether this entry would stay, to be done again, if its ride went: one that a
    /// plan held which has been stopped or deleted since goes with the ride.
    ///
    /// # Errors
    /// Another [`crate::Error`] if the plan cannot be read.
    pub fn stays_without_its_ride(&self, entry: &PlannedSession) -> Result<bool, Error> {
        let mut released = entry.clone();
        released.release_ride();
        Ok(!entry.held_by_plan || self.is_held(&released)?)
    }

    /// Whether a followed plan holds this entry: it is one of its present following.
    pub(crate) fn is_held(&self, entry: &PlannedSession) -> Result<bool, Error> {
        let Some(slot) = entry.slot else {
            return Ok(false);
        };
        let slot = self.get(slot)?.data;
        let standing = self.get(slot.plan)?.data.standing;
        Ok(is_of_following(standing, &slot, entry))
    }

    /// Whether a session of a plan was ridden in the following it is in: the plan is
    /// followed, and the session's entry of this following is done. False if there is no
    /// such session.
    ///
    /// # Errors
    /// [`Error`].
    pub fn is_ridden(&self, id: Id<PlanSession>) -> Result<bool, Error> {
        let Some(session) = self.find(id)? else {
            return Ok(false);
        };
        let Some(plan) = self.find(session.data.plan)? else {
            return Ok(false);
        };
        let rows = self.rows_of_slot(id)?;
        Ok(rows.iter().any(|row| {
            is_done(row) && is_of_following(plan.data.standing, &session.data, &row.data)
        }))
    }

    /// The entry of the calendar that stands for each session of a plan: of a followed one
    /// that of the present following, of another what was ridden, the later of two.
    ///
    /// # Errors
    /// [`Error`].
    pub fn entries_by_session(
        &self,
        id: Id<Plan>,
    ) -> Result<BTreeMap<Id<PlanSession>, Record<PlannedSession>>, Error> {
        let standing = self.get(id)?.data.standing;
        let sessions = self.sessions_by_id(id)?;
        let is_followed = matches!(standing, Standing::Followed { .. });
        Ok(self
            .sessions_of(id)?
            .into_iter()
            .filter_map(|row| {
                let slot = row.data.slot?;
                let session = sessions.get(&slot)?;
                (!is_followed || is_of_following(standing, session, &row.data))
                    .then_some((slot, row))
            })
            .collect())
    }

    fn sessions_by_id(
        &self,
        plan: Id<Plan>,
    ) -> Result<BTreeMap<Id<PlanSession>, PlanSession>, Error> {
        let sessions = self.plan_sessions_of(plan)?;
        Ok(sessions.into_iter().map(|s| (s.id, s.data)).collect())
    }
}

impl Writer<'_> {
    /// Follows a plan: its sessions are put on the calendar from week `from_week` on,
    /// which is that of the Monday `starts`. Days before today get none, and neither does a
    /// session that has an entry from `starts` on already, ridden above all. Other plans
    /// stay as they are.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Invalid`] if it is followed already, has no week
    /// `from_week` or `starts` is no Monday; [`Error::GoalNotAfterStart`] if its goal is
    /// still to come and its day is not after `starts` (one that has passed stands in
    /// nobody's way); or another [`Error`].
    pub fn follow(
        &mut self,
        id: Id<Plan>,
        starts: Date,
        from_week: u16,
    ) -> Result<Record<Plan>, Error> {
        self.follow_from(id, starts, from_week, self.today())
    }

    /// As [`follow`](Self::follow), placing the days from `not_before` on: for the data
    /// of a demonstration, which has followed its plan for a while.
    ///
    /// # Errors
    /// As [`follow`](Self::follow).
    pub fn follow_from(
        &mut self,
        id: Id<Plan>,
        starts: Date,
        from_week: u16,
        not_before: Date,
    ) -> Result<Record<Plan>, Error> {
        let plan = self.get(id)?.data;
        if matches!(plan.standing, Standing::Followed { .. }) {
            return Err(refused("plan", "standing", "is followed already"));
        }
        if !(1..=plan.weeks).contains(&from_week) {
            let why = format!("there is no week {from_week}: the plan has {}", plan.weeks);
            return Err(refused("plan", "from_week", why));
        }
        if let Some(goal) = plan.goal.as_ref().and_then(|goal| goal.date)
            && goal <= starts
            && goal >= self.today()
        {
            return Err(Error::GoalNotAfterStart { goal, starts });
        }
        // The plan first: its checks say whether `starts` will do.
        let standing = Standing::Followed { starts, from_week };
        let plan = self.replace(id, Plan { standing, ..plan }, None)?;
        let there = self.entries_by_session(id)?;
        let sessions = self.plan_sessions_of(id)?;
        for (date, slot) in place(&sessions, starts, from_week, not_before) {
            if !there.contains_key(&slot.id) {
                self.create(slot.source, slot.data.planned_on(date, Some(slot.id)))?;
            }
        }
        Ok(plan)
    }

    /// Follows a plan as it was proposed to be, seen today.
    ///
    /// # Errors
    /// [`Error::Invalid`] if the wish cannot be met; else as [`follow`](Self::follow).
    pub(crate) fn follow_as(&mut self, id: Id<Plan>, wish: &Follow) -> Result<Record<Plan>, Error> {
        let plan = self.get(id)?.data;
        let goal = plan.goal.and_then(|goal| goal.date);
        let start = wish
            .start(plan.weeks, goal, self.today())
            .map_err(|why| refused("plan", "follow", why))?;
        self.follow(id, start.starts, start.from_week)
    }

    /// Stops following a plan: every entry of it that is not done leaves the calendar, the
    /// missed and skipped ones too. The plan says after which week it stopped, the last in
    /// which a session of it was ridden; if none was, it is not followed.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Invalid`] if it is not followed; or another
    /// [`Error`].
    pub fn stop(&mut self, id: Id<Plan>) -> Result<Record<Plan>, Error> {
        let plan = self.get(id)?.data;
        if !matches!(plan.standing, Standing::Followed { .. }) {
            return Err(refused("plan", "standing", "is not followed"));
        }
        let rows = self.sessions_of(id)?;
        let after_week = self.last_ridden_week(&rows, plan.standing)?;
        for row in rows.iter().filter(|row| !is_done(row)) {
            self.remove(row.id)?;
        }
        let standing = after_week.map_or(Standing::NotFollowed, |after_week| Standing::Stopped {
            after_week,
        });
        self.replace(id, Plan { standing, ..plan }, None)
    }

    /// The furthest week of the present following in which a session was ridden; if none
    /// was, the week of the session ridden last before it.
    fn last_ridden_week(
        &self,
        rows: &[Record<PlannedSession>],
        standing: Standing,
    ) -> Result<Option<u16>, Error> {
        let mut ridden = Vec::new();
        for row in rows.iter().filter(|row| is_done(row)) {
            if let Some(slot) = row.data.slot {
                let session = self.get(slot)?.data;
                let is_present = is_of_following(standing, &session, &row.data);
                ridden.push((is_present, row.data.date, session.week));
            }
        }
        let present = ridden.iter().filter(|(is_present, ..)| *is_present);
        let furthest = present.map(|(.., week)| *week).max();
        Ok(furthest.or_else(|| {
            let latest = ridden.iter().max_by_key(|(_, date, week)| (date, week));
            latest.map(|(.., week)| *week)
        }))
    }

    /// Adds a session to a plan. If the plan is followed and the day is not past, it goes
    /// on the calendar too.
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn add_plan_session(
        &mut self,
        source: Source,
        session: PlanSession,
    ) -> Result<Record<PlanSession>, Error> {
        let record = self.create(source, session)?;
        self.sync_rows(None, &record)?;
        Ok(record)
    }

    /// Puts a session of a plan's content in place of what it is, also on another week or
    /// day. `seen` is the revision the change was made for, if it matters.
    ///
    /// The entry of the calendar that stands for it follows, unless it is done. It gets the
    /// new content; only if the week or the day changed does it get the new date, so that a
    /// move on the calendar outlasts a change of workout. One that was removed from the
    /// calendar stays removed unless the week or day changes.
    ///
    /// # Errors
    /// [`Error::NotFound`], [`Error::Stale`], [`Error::Invalid`], [`Error::Ridden`] if
    /// it was ridden and is to be another, or another [`Error`].
    pub fn change_plan_session(
        &mut self,
        id: Id<PlanSession>,
        session: PlanSession,
        seen: Option<u32>,
    ) -> Result<Record<PlanSession>, Error> {
        let old = self.get(id)?;
        if session.plan != old.data.plan {
            return Err(refused("plan session", "plan", "cannot be another"));
        }
        if session != old.data && self.is_ridden(id)? {
            return Err(Error::Ridden);
        }
        let record = self.replace(id, session, seen)?;
        if record.data != old.data {
            self.sync_rows(Some(&old.data), &record)?;
        }
        Ok(record)
    }

    /// Takes a session out of a plan, and off the calendar what of it is not done.
    ///
    /// # Errors
    /// [`Error::NotFound`], [`Error::Ridden`], or another [`Error`].
    pub fn remove_plan_session(&mut self, id: Id<PlanSession>) -> Result<(), Error> {
        if self.is_ridden(id)? {
            return Err(Error::Ridden);
        }
        self.remove(id)
    }

    /// Makes the calendar say of a session of a followed plan what the plan says. `old`
    /// is what it was; none for a new one.
    pub(crate) fn sync_rows(
        &mut self,
        old: Option<&PlanSession>,
        record: &Record<PlanSession>,
    ) -> Result<(), Error> {
        let session = &record.data;
        let standing = self.get(session.plan)?.data.standing;
        let Standing::Followed { starts, from_week } = standing else {
            return Ok(());
        };
        let is_moved = old.is_none_or(|old| (old.week, old.day) != (session.week, session.day));
        let mut rows = self.rows_of_slot(record.id)?;
        // The entries were put where the session was.
        rows.retain(|row| is_of_following(standing, old.unwrap_or(session), &row.data));
        if rows.iter().any(is_done) {
            return Ok(());
        }
        let date = date_of(starts, from_week, session.week, session.day);
        if rows.is_empty() {
            if is_moved && let Some(date) = date.filter(|date| *date >= self.today()) {
                self.create(record.source, session.planned_on(date, Some(record.id)))?;
            }
            return Ok(());
        }
        for row in rows {
            // Now in a week that is left out.
            let Some(date) = date else {
                self.remove(row.id)?;
                continue;
            };
            let mut new = session.planned_on(row.data.date, Some(record.id));
            if is_moved {
                new.date = date;
            } else {
                new.status = row.data.status;
                new.moved_from = row.data.moved_from;
            }
            self.replace(row.id, new, None)?;
        }
        Ok(())
    }

    /// Before a session of a plan is deleted: what of the present following is not done
    /// leaves the calendar, the rest stays without naming it.
    pub(crate) fn release_plan_session(&mut self, id: Id<PlanSession>) -> Result<(), Error> {
        let session = self.get(id)?.data;
        let standing = self.get(session.plan)?.data.standing;
        for row in self.rows_of_slot(id)? {
            let is_present = is_of_following(standing, &session, &row.data);
            if is_present && !is_done(&row) {
                self.remove(row.id)?;
            } else {
                let data = PlannedSession {
                    slot: None,
                    ..row.data
                };
                self.replace(row.id, data, None)?;
            }
        }
        Ok(())
    }

    /// Has a session to do again whose ride goes: parted from it, or the ride deleted.
    pub(crate) fn release_session(&mut self, id: Id<PlannedSession>) -> Result<(), Error> {
        let was_held = self.get(id)?.data.held_by_plan;
        self.edit(id, PlannedSession::release_ride)?;
        self.without_its_ride(id, was_held)?;
        Ok(())
    }

    /// What becomes of a session that has lost its ride, however it did: parted, deleted,
    /// or the link undone. `was_held` is whether a followed plan held it when the link was
    /// made. If so, and its plan has been stopped or deleted since, the entry would have
    /// gone then had there been no link: it goes now. Says whether it went.
    pub(crate) fn without_its_ride(
        &mut self,
        id: Id<PlannedSession>,
        was_held: bool,
    ) -> Result<bool, Error> {
        let entry = self.get(id)?.data;
        let goes = was_held && entry.ride.is_none() && !self.is_held(&entry)?;
        if goes {
            self.remove(id)?;
        }
        Ok(goes)
    }

    /// Says that a ride was not the session it was said to be, if it was: the session is
    /// to do again, on the day it was on before, and one that its plan has let go since
    /// leaves the calendar. That the ride was none is kept.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn unlink_ride(&mut self, ride: Id<Ride>) -> Result<(), Error> {
        // A ride the app recorded was the session it rode.
        let is_from_file = self.get(ride)?.data.origin == RideOrigin::Import;
        let Some(session) = self.session_of_ride(ride)?.filter(|_| is_from_file) else {
            return Ok(());
        };
        self.release_session(session.id)?;
        self.refuse_link(ride)?;
        Ok(())
    }

    /// Before a plan is deleted: what is done stays in the calendar, on its own; all else
    /// of it goes.
    pub(crate) fn release_plan(&mut self, id: Id<Plan>) -> Result<(), Error> {
        for row in self.sessions_of(id)? {
            if is_done(&row) {
                let data = PlannedSession {
                    plan: None,
                    slot: None,
                    ..row.data
                };
                self.replace(row.id, data, None)?;
            } else {
                self.remove(row.id)?;
            }
        }
        for session in self.plan_sessions_of(id)? {
            self.remove(session.id)?;
        }
        for workout in self.workouts_of(id)? {
            self.remove(workout.id)?;
        }
        Ok(())
    }

    /// Puts the content of a plan file in the place of a plan's: its name, goal, length,
    /// phases, notes, workouts and sessions. It stays the same plan, followed or not.
    ///
    /// The sessions that were ridden stay as they are, with their entries. A session of
    /// the file on the week and day of one is taken to be it and left out: the one of the
    /// same name if there is one, else the first. All other sessions give way to those of
    /// the file, which a followed plan puts on the calendar from today on, by its own
    /// start and first week.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Invalid`], also if the file is too short for what was
    /// ridden or for the week the plan is followed from; or another [`Error`].
    pub fn rewrite_plan(
        &mut self,
        source: Source,
        id: Id<Plan>,
        file: &PlanFile,
    ) -> Result<Record<Plan>, Error> {
        file.validate().map_err(|problems| Error::Invalid {
            what: "plan",
            problems,
        })?;
        let standing = self.get(id)?.data.standing;
        if let Standing::Followed { from_week, .. } = standing
            && from_week > file.weeks
        {
            let why = format!("the plan is followed from week {from_week}: it needs that week");
            return Err(refused("plan", "weeks", why));
        }
        let mut ridden = Vec::new();
        for old in self.plan_sessions_of(id)? {
            if self.is_ridden(old.id)? {
                ridden.push(old.data);
            } else {
                self.remove(old.id)?;
            }
        }
        for workout in self.workouts_of(id)? {
            self.remove(workout.id)?;
        }
        // After the sessions that give way, so that they do not hold its length up.
        let new = Plan {
            standing,
            ..file.plan()
        };
        let plan = self.replace(id, new, None)?;
        let mut sessions = self.add_plan_workouts(source, id, file)?;
        // Those of the same name first, so that another does not take their place.
        ridden.retain(|ridden| {
            let same = sessions.iter().position(|new| {
                (new.week, new.day, &new.title) == (ridden.week, ridden.day, &ridden.title)
            });
            same.map(|at| sessions.remove(at)).is_none()
        });
        for ridden in ridden {
            let there = sessions
                .iter()
                .position(|new| (new.week, new.day) == (ridden.week, ridden.day));
            if let Some(at) = there {
                sessions.remove(at);
            }
        }
        for session in sessions {
            self.add_plan_session(source, session)?;
        }
        Ok(plan)
    }

    /// Makes a copy of a plan with its workouts and sessions. It is not followed. `name`
    /// is what to call it; by default its name with "(copy)".
    ///
    /// # Errors
    /// [`Error::NotFound`], [`Error::Invalid`], or another [`Error`].
    pub fn duplicate_plan(
        &mut self,
        source: Source,
        id: Id<Plan>,
        name: Option<String>,
    ) -> Result<Id<Plan>, Error> {
        let plan = self.get(id)?.data;
        let name = name.unwrap_or_else(|| copy_of(&plan.name));
        let standing = Standing::NotFollowed;
        let copy = self.create(
            source,
            Plan {
                name,
                standing,
                ..plan
            },
        )?;
        // By the old one: the revision it had, and the new one.
        let mut workouts = BTreeMap::new();
        for old in self.workouts_of(id)? {
            let workout = LibraryWorkout {
                plan: Some(copy.id),
                ..old.data
            };
            let new = self.create(source, workout)?;
            workouts.insert(old.id, (old.revision, new.id));
        }
        for old in self.plan_sessions_of(id)? {
            let mut session = old.data;
            session.plan = copy.id;
            if let Some(planned) = &mut session.workout
                && let Some(origin) = &mut planned.origin
                && let Some((revision, new)) = workouts.get(&origin.id)
            {
                // Taken from an older one still: from before the copy was made.
                origin.revision = u32::from(origin.revision == *revision);
                origin.id = *new;
            }
            self.create(source, session)?;
        }
        Ok(copy.id)
    }
}
