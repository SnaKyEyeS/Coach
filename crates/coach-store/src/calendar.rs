//! Plans in and out as files, and what happens to entries of the calendar. What a plan
//! does to the calendar is in `following.rs`.

use coach_core::model::{
    FileSession, Id, LibraryWorkout, Plan, PlanFile, PlanSession, PlanWorkout, PlannedSession,
    PlannedTest, PlannedWorkout, Record, Ride, RideOrigin, Source, WorkoutRef,
};
use coach_core::problem::Validate as _;
use jiff::civil::Date;

use crate::{Error, Reader, Writer};

/// What came of importing a plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportedPlan {
    /// The new plan.
    pub plan: Id<Plan>,
    /// How many workouts it has.
    pub workouts: usize,
    /// How many sessions it has.
    pub sessions: usize,
}

impl Reader<'_> {
    /// A plan as a file: what is planned, without what became of it.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn export_plan(&self, id: Id<Plan>) -> Result<PlanFile, Error> {
        let plan = self.get(id)?.data;
        let workouts: Vec<PlanWorkout> = self
            .workouts_of(id)?
            .into_iter()
            .map(|record| PlanWorkout {
                // A plan's workout always has one: see its checks.
                code: record.data.code.unwrap_or_default(),
                workout: record.data.workout,
            })
            .collect();
        let sessions = self
            .plan_sessions_of(id)?
            .into_iter()
            .map(|record| export_session(record.data, &workouts))
            .collect();
        Ok(PlanFile {
            name: plan.name,
            goal: plan.goal,
            weeks: plan.weeks,
            phases: plan.phases,
            notes: plan.notes,
            workouts,
            sessions,
            ..PlanFile::default()
        })
    }
}

fn export_session(session: PlanSession, library: &[PlanWorkout]) -> FileSession {
    let workout = session.workout.map(|planned| planned.workout);
    FileSession {
        week: session.week,
        day: session.day,
        // Left out where it is what the reader would call it anyway.
        title: Some(session.title).filter(|title| {
            let name = workout.as_ref().map(|workout| &*workout.name);
            name.or(session.test.map(PlannedTest::name)) != Some(title)
        }),
        workout: workout.map(|workout| {
            // By code only if the session's copy is still the same.
            library
                .iter()
                .find(|known| known.workout == workout)
                .map_or(WorkoutRef::Inline(workout), |known| {
                    WorkoutRef::Code(known.code.clone())
                })
        }),
        test: session.test,
        duration_s: session.duration_s,
        notes: session.notes,
    }
}

impl Writer<'_> {
    /// The plan here that says just what the file says, if there is one. Both are compared
    /// as they would be exported, the file's after being taken in on trial: so how a file
    /// is written plays no part, and a plan that was changed since is another one. Whether
    /// it is followed, and what became of it in the calendar, play no part either.
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn plan_saying(&mut self, file: &PlanFile) -> Result<Option<Record<Plan>>, Error> {
        let wanted = self.rehearse(|writer| {
            let made = writer.import_plan(Source::Import, file)?;
            writer.export_plan(made.plan)
        })?;
        for plan in self.all::<Plan>()? {
            if self.export_plan(plan.id)? == wanted {
                return Ok(Some(plan));
            }
        }
        Ok(None)
    }

    /// Adds a plan with its workouts and sessions, not followed: nothing of it is on the
    /// calendar. Adding a file twice gives two plans: see [`plan_saying`](Self::plan_saying).
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn import_plan(&mut self, source: Source, file: &PlanFile) -> Result<ImportedPlan, Error> {
        file.validate().map_err(|problems| Error::Invalid {
            what: "plan",
            problems,
        })?;
        let plan = self.insert(source, file.plan())?.id;
        for session in self.add_plan_workouts(source, plan, file)? {
            // The plan is new and not followed: nothing goes on the calendar.
            self.add_plan_session(source, session)?;
        }
        Ok(ImportedPlan {
            plan,
            workouts: file.workouts.len(),
            sessions: file.sessions.len(),
        })
    }

    /// Adds the workouts of a file to a plan and gives the sessions it has, with their
    /// workouts and titles, not yet stored.
    pub(crate) fn add_plan_workouts(
        &mut self,
        source: Source,
        plan: Id<Plan>,
        file: &PlanFile,
    ) -> Result<Vec<PlanSession>, Error> {
        let mut library: Vec<Record<LibraryWorkout>> = Vec::new();
        for PlanWorkout { code, workout } in &file.workouts {
            let workout = LibraryWorkout {
                code: Some(code.clone()),
                plan: Some(plan),
                workout: workout.clone(),
            };
            library.push(self.insert(source, workout)?);
        }
        let session = |session: &FileSession| {
            let workout = match &session.workout {
                None => None,
                Some(WorkoutRef::Inline(workout)) => Some(PlannedWorkout::from(workout.clone())),
                Some(WorkoutRef::Code(code)) => library
                    .iter()
                    .find(|known| {
                        let known = known.data.code.as_deref();
                        known.is_some_and(|known| known.eq_ignore_ascii_case(code))
                    })
                    .map(PlannedWorkout::from),
            };
            let title = session
                .title
                .clone()
                .or_else(|| Some(workout.as_ref()?.workout.name.clone()))
                .or_else(|| Some(session.test?.name().to_owned()));
            PlanSession {
                plan,
                week: session.week,
                day: session.day,
                title: title.unwrap_or_default(),
                workout,
                test: session.test,
                duration_s: session.duration_s,
                notes: session.notes.clone(),
            }
        };
        Ok(file.sessions.iter().map(session).collect())
    }

    /// Puts a session on another day.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn move_session(
        &mut self,
        id: Id<PlannedSession>,
        to: Date,
    ) -> Result<Record<PlannedSession>, Error> {
        self.edit(id, |session| session.move_to(to))
    }

    /// Says that a ride fulfilled a session, which moves to the day of the ride
    /// ([`PlannedSession::fulfil`]).
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Duplicate`] if the ride fulfilled another
    /// session already; or another [`Error`].
    pub fn fulfil_session(
        &mut self,
        id: Id<PlannedSession>,
        ride: Id<Ride>,
    ) -> Result<Record<PlannedSession>, Error> {
        // One that is not there is told by the link.
        let known = self.find(ride)?.map(|ride| ride.data);
        let on = known.as_ref().map(|ride| ride.facts.date);
        let from_file = known.is_some_and(|ride| ride.origin == RideOrigin::Import);
        // What a plan holds it for is noted with a link that may be taken back.
        let held_by_plan = match self.find(id)? {
            Some(session) => from_file && self.is_held(&session.data)?,
            None => false,
        };
        self.edit(id, |session| {
            session.fulfil(ride, on, from_file);
            session.held_by_plan = held_by_plan;
        })
    }
}
