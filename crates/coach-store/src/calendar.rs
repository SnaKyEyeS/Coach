//! Plans and planned sessions.

use coach_core::model::{
    Id, LibraryWorkout, Plan, PlanFile, PlanSession, PlanWorkout, PlannedSession, PlannedTest,
    PlannedWorkout, Record, Ride, SessionStatus, Source, WorkoutRef,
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
            .sessions_of(id)?
            .into_iter()
            .map(|record| export_session(record.data, &workouts))
            .collect();
        Ok(PlanFile {
            name: plan.name,
            goal: plan.goal,
            phases: plan.phases,
            notes: plan.notes,
            workouts,
            sessions,
            ..PlanFile::default()
        })
    }
}

fn export_session(session: PlannedSession, library: &[PlanWorkout]) -> PlanSession {
    let workout = session.workout.map(|planned| planned.workout);
    PlanSession {
        date: session.date,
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
    /// Adds a plan with its workouts and sessions. Importing a file twice gives
    /// two plans.
    ///
    /// Deleting a plan takes its workouts along and the sessions still to do.
    /// Those done or skipped stay in the calendar, on their own.
    ///
    /// # Errors
    /// [`Error::Invalid`], or another [`Error`].
    pub fn import_plan(&mut self, source: Source, file: &PlanFile) -> Result<ImportedPlan, Error> {
        file.validate().map_err(|problems| Error::Invalid {
            what: "plan",
            problems,
        })?;
        let plan = self.insert(source, file.plan())?.id;
        let mut library: Vec<Record<LibraryWorkout>> = Vec::new();
        for PlanWorkout { code, workout } in &file.workouts {
            let workout = LibraryWorkout {
                code: Some(code.clone()),
                plan: Some(plan),
                workout: workout.clone(),
            };
            library.push(self.insert(source, workout)?);
        }
        for session in &file.sessions {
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
            let session = PlannedSession {
                plan: Some(plan),
                workout,
                test: session.test,
                duration_s: session.duration_s,
                notes: session.notes.clone(),
                ..PlannedSession::new(session.date, title.unwrap_or_default())
            };
            self.insert(source, session)?;
        }
        Ok(ImportedPlan {
            plan,
            workouts: file.workouts.len(),
            sessions: file.sessions.len(),
        })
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

    /// Says that a ride fulfilled a session.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Duplicate`] if the ride fulfilled another
    /// session already; or another [`Error`].
    pub fn fulfil_session(
        &mut self,
        id: Id<PlannedSession>,
        ride: Id<Ride>,
    ) -> Result<Record<PlannedSession>, Error> {
        self.edit(id, |session| {
            session.status = SessionStatus::Done;
            session.ride = Some(ride);
        })
    }

    /// See [`import_plan`](Self::import_plan).
    pub(crate) fn release_plan(&mut self, id: Id<Plan>) -> Result<(), Error> {
        for session in self.sessions_of(id)? {
            if session.data.status == SessionStatus::Planned {
                self.delete(session.id)?;
            } else {
                self.edit(session.id, |session| session.plan = None)?;
            }
        }
        for workout in self.workouts_of(id)? {
            self.delete(workout.id)?;
        }
        Ok(())
    }
}
