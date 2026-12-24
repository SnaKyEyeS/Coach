//! Proposals: made, decided on, carried out.

use std::collections::{BTreeMap, BTreeSet};

use coach_core::model::{
    Change, Decision, Draft, EntityLink, Fallen, Former, Id, LibraryWorkout, Plan, PlannedSession,
    ProfileEntry, Proposal, ProposalStatus, Record, Reversal, Source,
};
use coach_core::problem::Validate as _;

use crate::entity::Entity;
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

    /// Carries a proposal out and marks it accepted: the rider has said yes. What it
    /// changes counts as made by whoever proposed it.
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
        let decision = Decision {
            note: note.into(),
            ..self.decision()
        };
        self.settle(id, decision)
    }

    /// As [`accept`](Self::accept), without the rider having been asked: whoever made it
    /// has his leave for such changes. That is noted.
    ///
    /// # Errors
    /// As [`accept`](Self::accept).
    pub fn accept_without_asking(&mut self, id: Id<Proposal>) -> Result<Record<Proposal>, Error> {
        let decision = Decision {
            without_asking: true,
            ..self.decision()
        };
        self.settle(id, decision)
    }

    /// Carries it out, with how that came about.
    fn settle(&mut self, id: Id<Proposal>, decision: Decision) -> Result<Record<Proposal>, Error> {
        let record = self.pending(id)?;
        let outer = self.reversal.replace(Vec::new());
        let created = self.carry_out(record.source, &record.data.draft);
        let reversal = std::mem::replace(&mut self.reversal, outer).unwrap_or_default();
        let decision = Decision {
            created: created?,
            reversal,
            ..decision
        };
        self.decide(record, ProposalStatus::Accepted, decision)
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
        let decision = Decision {
            note: note.into(),
            ..self.decision()
        };
        self.decide(record, ProposalStatus::Declined, decision)
    }

    /// Takes changes out of a proposal that nobody has decided on, by their places in its
    /// draft: something else has decided them. The rest stays open. They are kept beside it.
    ///
    /// # Errors
    /// [`Error::NotPending`]; whatever accepting the rest would give, also if there is none;
    /// or another [`Error`]. The proposal is then as it was.
    pub fn give_way(
        &mut self,
        id: Id<Proposal>,
        places: &[usize],
        because: &str,
    ) -> Result<Record<Proposal>, Error> {
        let record = self.pending(id)?;
        let mut proposal = record.data;
        let count = proposal.draft.changes.len() + proposal.fallen.len();
        let has_fallen = |place: &u32| proposal.fallen.iter().any(|one| one.place == *place);
        // Those that are left keep the places they had at first.
        let first: Vec<u32> = (0..count as u32).filter(|p| !has_fallen(p)).collect();
        let changes = std::mem::take(&mut proposal.draft.changes);
        for (at, (place, change)) in first.into_iter().zip(changes).enumerate() {
            if places.contains(&at) {
                proposal.fallen.push(Fallen {
                    place,
                    change,
                    because: because.to_owned(),
                });
            } else {
                proposal.draft.changes.push(change);
            }
        }
        proposal.fallen.sort_by_key(|fallen| fallen.place);
        proposal
            .draft
            .validate()
            .map_err(|problems| Error::Invalid {
                what: "proposal",
                problems,
            })?;
        let draft = &proposal.draft;
        self.rehearse(|writer| writer.carry_out(record.source, draft))?;
        self.replace(record.id, proposal, Some(record.revision))
    }

    /// Closes a proposal that nobody has decided on, because it makes no sense any more.
    /// It counts as expired, not as declined: the rider has said nothing.
    ///
    /// # Errors
    /// [`Error::NotPending`], or another [`Error`].
    pub fn close_proposal(
        &mut self,
        id: Id<Proposal>,
        because: impl Into<String>,
    ) -> Result<Record<Proposal>, Error> {
        let record = self.pending(id)?;
        let decision = Decision {
            closed_because: because.into(),
            ..self.decision()
        };
        self.decide(record, ProposalStatus::Expired, decision)
    }

    /// Takes back what accepting a proposal has changed, all of it or nothing, and
    /// notes when. The proposal still counts as accepted.
    ///
    /// # Errors
    /// [`Error::CannotUndo`] if it was not carried out, or if something it made or
    /// changed has been changed or deleted since: undoing would destroy that. Or
    /// another [`Error`].
    pub fn undo(&mut self, id: Id<Proposal>) -> Result<Record<Proposal>, Error> {
        let record = self.get(id)?;
        let cannot = |why: &str| Error::CannotUndo(why.to_owned());
        let Proposal {
            draft,
            fallen,
            status,
            decision,
        } = record.data.clone();
        if status != ProposalStatus::Accepted {
            return Err(cannot("it was never carried out"));
        }
        if decision.as_ref().is_some_and(|d| d.undone_at.is_some()) {
            return Err(cannot("it has been already"));
        }
        let decision = decision.filter(|decision| !decision.reversal.is_empty());
        let mut decision = decision
            .ok_or_else(|| cannot("it was carried out before the app kept what that takes"))?;
        // What was changed several times is only compared with how it was left.
        let mut seen = BTreeSet::new();
        // What is as it was before under another revision, with the one it had.
        let mut restored: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for step in decision.reversal.iter().rev() {
            match step {
                Reversal::Thing {
                    kind,
                    id,
                    before,
                    after,
                } => {
                    let is_last = seen.insert(id.clone());
                    let now = self.take_back(kind, id, before.as_ref(), *after, is_last)?;
                    match (before, now) {
                        (Some(former), Some(now)) => {
                            restored.insert(id.clone(), (former.revision, now));
                        }
                        _ => {
                            restored.remove(id);
                        }
                    }
                }
                Reversal::Setting { key, before, after } => {
                    let settings = self.settings()?;
                    let now = settings.iter().find(|state| state.spec.key == *key);
                    if seen.insert(key.clone()) && now.is_none_or(|now| now.value != *after) {
                        let label = now.map_or(key.as_str(), |now| now.spec.label);
                        let why = format!("the setting \"{label}\" has been changed since");
                        return Err(Error::CannotUndo(why));
                    }
                    match before {
                        Some(value) => self.set_setting(record.source, key, value)?,
                        None => self.reset_setting(key)?,
                    }
                }
            }
        }
        self.tell_earlier(record.id, &restored)?;
        decision.undone_at = Some(self.now());
        let proposal = Proposal {
            draft,
            fallen,
            status,
            decision: Some(decision),
        };
        self.replace(record.id, proposal, Some(record.revision))
    }

    fn take_back(
        &mut self,
        kind: &str,
        id: &str,
        before: Option<&Former>,
        after: Option<u32>,
        is_last: bool,
    ) -> Result<Option<u32>, Error> {
        let step = Step {
            id,
            before,
            after: after.map(|revision| is_last.then_some(revision)),
        };
        match kind {
            ProfileEntry::TABLE => self.restore::<ProfileEntry>(&step),
            PlannedSession::TABLE => self.restore::<PlannedSession>(&step),
            LibraryWorkout::TABLE => self.restore::<LibraryWorkout>(&step),
            Plan::TABLE => {
                // What the proposal made for it is gone by now: the plan came first.
                if before.is_none()
                    && let Ok(plan) = id.parse::<Id<Plan>>()
                    && !(self.sessions_of(plan)?.is_empty() && self.workouts_of(plan)?.is_empty())
                {
                    let why = "sessions or workouts have been added to its plan since";
                    return Err(Error::CannotUndo(why.to_owned()));
                }
                self.restore::<Plan>(&step)
            }
            _ => Err(Error::CannotUndo(format!("a {kind} cannot be restored"))),
        }
    }

    /// Has the proposals that were carried out before this one know what they have changed
    /// under its new revision: it is as they left it, and they can be taken back in their
    /// turn.
    fn tell_earlier(
        &mut self,
        undone: Id<Proposal>,
        restored: &BTreeMap<String, (u32, u32)>,
    ) -> Result<(), Error> {
        for record in self.proposals(ProposalStatus::Accepted)? {
            let mut proposal = record.data;
            let Some(decision) = proposal.decision.as_mut() else {
                continue;
            };
            if record.id == undone || decision.undone_at.is_some() {
                continue;
            }
            let mut is_told = false;
            for step in &mut decision.reversal {
                if let Reversal::Thing { id, after, .. } = step
                    && let Some((was, now)) = restored.get(id)
                    && *after == Some(*was)
                {
                    *after = Some(*now);
                    is_told = true;
                }
            }
            if is_told {
                self.replace(record.id, proposal, Some(record.revision))?;
            }
        }
        Ok(())
    }

    /// Makes one thing as it was. Gives its revision now; none if it is not there.
    fn restore<T: Entity>(&mut self, step: &Step<'_>) -> Result<Option<u32>, Error> {
        let unreadable = |reason: String| Error::Unreadable {
            what: T::NAME,
            id: step.id.to_owned(),
            reason,
        };
        let id: Id<T> = step
            .id
            .parse()
            .map_err(|e: uuid::Error| unreadable(e.to_string()))?;
        let data = step
            .before
            .map(|former| crate::stored::read_value::<T>(former.data.clone()))
            .transpose()
            .map_err(|error| unreadable(error.to_string()))?;
        let current = self.find(id)?;
        let is_as_left = match (&current, step.after) {
            (Some(current), Some(revision)) => {
                revision.is_none_or(|revision| current.revision == revision)
            }
            (None, None) => true,
            _ => false,
        };
        if !is_as_left {
            let title = current
                .as_ref()
                .map(|record| title(&record.data))
                .or_else(|| data.as_ref().map(title))
                .flatten();
            let what = title.map_or_else(|| T::NAME.to_owned(), |t| format!("\"{t}\""));
            let fate = if current.is_some() {
                "changed"
            } else {
                "deleted"
            };
            return Err(Error::CannotUndo(format!("{what} has been {fate} since")));
        }
        match (current, step.before, data) {
            (Some(_), _, Some(data)) => {
                return Ok(Some(self.replace(id, data, None)?.revision));
            }
            (Some(_), _, None) => self.remove(id)?,
            (None, Some(former), Some(data)) => {
                self.put(Record {
                    id,
                    source: former.source,
                    created_at: former.created_at,
                    updated_at: self.now(),
                    // Another one than anybody has seen.
                    revision: former.revision + 1,
                    data,
                })?;
                return Ok(Some(former.revision + 1));
            }
            (None, ..) => {}
        }
        Ok(None)
    }

    /// Marks the proposals expired whose time has passed. Returns how many.
    ///
    /// # Errors
    /// [`Error`].
    pub fn expire_proposals(&mut self) -> Result<usize, Error> {
        let mut expired = 0;
        for record in self.proposals(ProposalStatus::Pending)? {
            if self.has_expired(&record) {
                self.decide(record, ProposalStatus::Expired, self.decision())?;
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

    fn decision(&self) -> Decision {
        Decision {
            at: self.now(),
            note: String::new(),
            closed_because: String::new(),
            without_asking: false,
            created: Vec::new(),
            reversal: Vec::new(),
            undone_at: None,
        }
    }

    fn decide(
        &mut self,
        record: Record<Proposal>,
        status: ProposalStatus,
        decision: Decision,
    ) -> Result<Record<Proposal>, Error> {
        let proposal = Proposal {
            status,
            decision: Some(decision),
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

/// One thing to restore.
struct Step<'a> {
    id: &'a str,
    before: Option<&'a Former>,
    /// The outer: whether it was left at all. The inner: the revision it must still
    /// have, unless that was looked at already.
    after: Option<Option<u32>>,
}

/// What the rider calls a thing, if it has a name: a session's title, the name of a
/// workout or a plan.
fn title<T: Entity>(data: &T) -> Option<String> {
    let value = serde_json::to_value(data).ok()?;
    let name = value
        .get("title")
        .or_else(|| value.get("name"))
        .or_else(|| value.get("workout")?.get("name"))?;
    name.as_str().map(str::to_owned)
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
