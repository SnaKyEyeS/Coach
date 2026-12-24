//! Proposals: made, decided on, carried out.

use std::collections::BTreeMap;

use coach_core::model::{
    Change, Decision, Draft, EntityLink, Id, LibraryWorkout, Plan, PlannedSession, Proposal,
    ProposalStatus, Record, Source,
};
use coach_core::problem::Validate as _;

use crate::writer::check_revision;
use crate::{Error, Writer};

impl Writer<'_> {
    /// Puts a proposal to the rider. It is rehearsed first, so that whoever makes
    /// it is told at once if it cannot be carried out.
    ///
    /// # Errors
    /// [`Error::Invalid`], or whatever accepting it would give.
    pub fn propose(&mut self, source: Source, mut draft: Draft) -> Result<Record<Proposal>, Error> {
        draft.validate().map_err(|problems| Error::Invalid {
            what: "proposal",
            problems,
        })?;
        for change in &mut draft.changes {
            if let Some((link, revision)) = change.target_mut() {
                // Both fail if it does not exist.
                let current = self.revision_of(link)?;
                revision.get_or_insert(current);
            }
        }
        self.rehearse(|writer| writer.carry_out(source, &draft))?;
        self.create(source, draft.into())
    }

    /// Carries a proposal out and marks it accepted. What it changes counts as
    /// made by whoever proposed it.
    ///
    /// # Errors
    /// [`Error::NotPending`]; [`Error::Stale`] or [`Error::NotFound`] if what it
    /// acts on has changed or gone since; or another [`Error`]. The proposal is
    /// still pending then, unless its time has passed.
    pub fn accept(
        &mut self,
        id: Id<Proposal>,
        note: impl Into<String>,
    ) -> Result<Record<Proposal>, Error> {
        let record = self.pending(id)?;
        let created = self.carry_out(record.source, &record.data.draft)?;
        self.decide(record, ProposalStatus::Accepted, note.into(), created)
    }

    /// Marks a proposal declined.
    ///
    /// # Errors
    /// [`Error::NotPending`], or another [`Error`].
    pub fn decline(
        &mut self,
        id: Id<Proposal>,
        note: impl Into<String>,
    ) -> Result<Record<Proposal>, Error> {
        let record = self.pending(id)?;
        self.decide(record, ProposalStatus::Declined, note.into(), Vec::new())
    }

    /// Marks the proposals expired whose time has passed. Returns how many.
    ///
    /// # Errors
    /// [`Error`].
    pub fn expire_proposals(&mut self) -> Result<usize, Error> {
        let mut expired = 0;
        for record in self.proposals(ProposalStatus::Pending)? {
            if self.has_expired(&record) {
                self.decide(record, ProposalStatus::Expired, String::new(), Vec::new())?;
                expired += 1;
            }
        }
        Ok(expired)
    }

    fn has_expired(&self, record: &Record<Proposal>) -> bool {
        let expires_at = record.data.draft.expires_at;
        expires_at.is_some_and(|expires_at| expires_at <= self.now())
    }

    /// The proposal, if it can still be decided on.
    fn pending(&self, id: Id<Proposal>) -> Result<Record<Proposal>, Error> {
        let record = self.get(id)?;
        if record.data.status != ProposalStatus::Pending {
            return Err(Error::NotPending(record.data.status));
        }
        if self.has_expired(&record) {
            return Err(Error::NotPending(ProposalStatus::Expired));
        }
        Ok(record)
    }

    fn decide(
        &mut self,
        record: Record<Proposal>,
        status: ProposalStatus,
        note: String,
        created: Vec<EntityLink>,
    ) -> Result<Record<Proposal>, Error> {
        let proposal = Proposal {
            status,
            decision: Some(Decision {
                at: self.now(),
                note,
                created,
            }),
            ..record.data
        };
        self.replace(record.id, proposal, Some(record.revision))
    }

    /// Makes the changes of a draft, in order, and returns what they created.
    fn carry_out(&mut self, source: Source, draft: &Draft) -> Result<Vec<EntityLink>, Error> {
        // All before any: a draft may change the same thing twice.
        let mut current = BTreeMap::new();
        for change in &mut draft.changes.clone() {
            if let Some((link, seen)) = change.target_mut() {
                let (_, id) = crate::entity::target(&link);
                let revision = match current.get(&id) {
                    Some(revision) => *revision,
                    None => self.revision_of(link)?,
                };
                current.insert(id, revision);
                match link {
                    EntityLink::Session(_) => check_revision::<PlannedSession>(*seen, revision)?,
                    EntityLink::Workout(_) => check_revision::<LibraryWorkout>(*seen, revision)?,
                    _ => check_revision::<Plan>(*seen, revision)?,
                }
            }
        }
        let mut created = Vec::new();
        for change in &draft.changes {
            created.extend(self.apply(source, change)?);
        }
        Ok(created)
    }

    /// The revision of something a [`Change`] can act on.
    fn revision_of(&self, link: EntityLink) -> Result<u32, Error> {
        match link {
            EntityLink::Workout(id) => Ok(self.get(id)?.revision),
            EntityLink::Plan(id) => Ok(self.get(id)?.revision),
            EntityLink::Session(id) => Ok(self.get(id)?.revision),
            EntityLink::Ride(id) => Ok(self.get(id)?.revision),
            EntityLink::Course(id) => Ok(self.get(id)?.revision),
            EntityLink::Proposal(id) => Ok(self.get(id)?.revision),
            EntityLink::Conversation(id) => Ok(self.get(id)?.revision),
        }
    }

    /// Makes one change and returns what it created, if anything.
    fn apply(&mut self, source: Source, change: &Change) -> Result<Option<EntityLink>, Error> {
        match change {
            Change::SetProfile(entry) => {
                self.set_profile(source, entry.clone())?;
            }
            Change::SetSetting(setting) => {
                self.set_setting(source, &setting.key, &setting.value)?;
            }
            Change::CreateSession(session) => {
                let session = self.insert(source, session.clone())?;
                return Ok(Some(EntityLink::Session(session.id)));
            }
            Change::ReplaceSession { id, session, .. } => {
                self.edit(*id, |current| replan(current, session))?;
            }
            Change::MoveSession { id, to, .. } => {
                self.move_session(*id, *to)?;
            }
            Change::RemoveSession { id, .. } => self.delete(*id)?,
            Change::CreateWorkout(workout) => {
                let workout = self.insert(source, workout.clone())?;
                return Ok(Some(EntityLink::Workout(workout.id)));
            }
            Change::ReplaceWorkout { id, workout, .. } => {
                self.update(*id, workout.clone(), None)?;
            }
            Change::RemoveWorkout { id, .. } => self.delete(*id)?,
            Change::CreatePlan(file) => {
                let imported = self.import_plan(source, file)?;
                return Ok(Some(EntityLink::Plan(imported.plan)));
            }
            Change::ReplacePlan { id, plan, .. } => {
                self.update(*id, plan.clone(), None)?;
            }
            Change::RemovePlan { id, .. } => self.delete(*id)?,
        }
        Ok(None)
    }
}

/// Gives a session the content that was proposed. What became of it is not a
/// matter of planning and stays: whether it was done, and by which ride.
fn replan(current: &mut PlannedSession, proposed: &PlannedSession) {
    let mut session = PlannedSession {
        date: current.date,
        moved_from: current.moved_from,
        status: current.status,
        ride: current.ride,
        ..proposed.clone()
    };
    if proposed.date != current.date {
        session.move_to(proposed.date);
    }
    *current = session;
}
