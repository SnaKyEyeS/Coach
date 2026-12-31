//! Proposals: made, decided on, carried out.

use std::collections::{BTreeMap, BTreeSet};

use coach_core::model::{
    Change, Decision, Draft, EntityLink, Fallen, Former, Id, LibraryWorkout, Plan, PlanSession,
    PlannedSession, ProfileEntry, Proposal, ProposalStatus, Record, Reversal, Ride, SessionStatus,
    Source, Standing,
};
use coach_core::problem::Validate as _;

use crate::entity::Entity;
use crate::error::WHOLE_PLAN;
use crate::writer::check_revision;
use crate::{Error, Reader, Writer};

/// A change the rider made by hand, and what it takes to take it back.
#[derive(Debug, Clone, PartialEq)]
pub struct HandChange {
    /// What it made.
    pub created: Vec<EntityLink>,
    reversal: Vec<Reversal>,
    at: jiff::Timestamp,
}

/// Has a reversal know what it changed under its new revision. Whether it was told of any.
fn retell(reversal: &mut [Reversal], restored: &Restored) -> bool {
    let mut is_told = false;
    for step in reversal {
        if let Reversal::Thing {
            kind, id, after, ..
        } = step
            && let Some((was, now)) = restored.get(&(kind.clone(), id.clone()))
            && *after == Some(*was)
        {
            *after = Some(*now);
            is_told = true;
        }
    }
    is_told
}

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
            let is_whole = takes_the_whole_plan(change);
            let with_workouts = takes_the_workouts(change);
            if let Some((link, revision)) = change.target_mut() {
                // Both fail if it does not exist.
                let current = self.revision_of(link)?;
                match link {
                    // What was read is looked at now; what is kept is for all of it.
                    EntityLink::Plan(id) if is_whole => {
                        check_revision::<Plan>(*revision, current)?;
                        *revision = Some(self.revision_with_all(id, with_workouts)?);
                    }
                    _ => {
                        revision.get_or_insert(current);
                    }
                }
            }
        }
        self.rehearse(|writer| writer.carry_out(source, &draft))?;
        self.create(source, draft.into())
    }

    /// Whether accepting a proposal would take an entry that is not done off the calendar,
    /// or move one to a day gone by. It is rehearsed to find out, so that no kind of change
    /// is judged by what it is called.
    ///
    /// # Errors
    /// As [`accept`](Self::accept).
    pub fn takes_from_the_calendar(&mut self, id: Id<Proposal>) -> Result<bool, Error> {
        let before = self.all::<PlannedSession>()?;
        let after = self.rehearse(|writer| {
            writer.accept(id, "")?;
            writer.all::<PlannedSession>()
        })?;
        let after: BTreeMap<_, _> = after.into_iter().map(|row| (row.id, row.data)).collect();
        let today = self.today();
        let open = before
            .iter()
            .filter(|row| row.data.status != SessionStatus::Done);
        Ok(open.into_iter().any(|row| {
            after
                .get(&row.id)
                .is_none_or(|new| new.date != row.data.date && new.date < today)
        }))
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

    /// Notes that the coach has been given what the rider said to a proposal he declined.
    /// Of one that was not declined, nothing is done.
    ///
    /// # Errors
    /// [`Error::NotFound`], or another [`Error`].
    pub fn answer_was_told(&mut self, id: Id<Proposal>) -> Result<(), Error> {
        let record = self.get(id)?;
        let mut proposal = record.data;
        let Some(decision) = proposal.decision.as_mut() else {
            return Ok(());
        };
        if proposal.status != ProposalStatus::Declined || decision.told {
            return Ok(());
        }
        decision.told = true;
        self.replace(record.id, proposal, Some(record.revision))?;
        Ok(())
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
        let restored = self.revert(record.source, &decision.reversal, decision.at)?;
        self.tell_earlier(Some(record.id), &restored)?;
        decision.undone_at = Some(self.now());
        let proposal = Proposal {
            draft,
            fallen,
            status,
            decision: Some(decision),
        };
        self.replace(record.id, proposal, Some(record.revision))
    }

    /// Takes back the steps of `reversal`, which were carried out at `decided` for
    /// `source`, all of them or nothing. Gives what is as it was before under another
    /// revision.
    fn revert(
        &mut self,
        source: Source,
        reversal: &[Reversal],
        decided: jiff::Timestamp,
    ) -> Result<Restored, Error> {
        if let Some(why) = self.plan_undo_obstacle(reversal, decided)? {
            return Err(Error::CannotUndo(why.to_owned()));
        }
        let calendar = self.calendar_before(reversal)?;
        let restored = self.restore_all(source, reversal)?;
        self.mend_calendar(&calendar)?;
        Ok(restored)
    }

    /// Makes a change and tells how to take it back with
    /// [`take_back_change`](Self::take_back_change): nothing to take back if it changed
    /// nothing.
    ///
    /// # Errors
    /// Whatever `change` gives.
    pub fn reversibly<R>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<R, Error>,
    ) -> Result<(R, Vec<Reversal>), Error> {
        let outer = self.reversal.replace(Vec::new());
        let done = change(self);
        let reversal = std::mem::replace(&mut self.reversal, outer).unwrap_or_default();
        if let Some(outer) = &mut self.reversal {
            outer.extend(reversal.iter().cloned());
        }
        Ok((done?, reversal))
    }

    /// Takes back a change that [`reversibly`](Self::reversibly) made, all of it or
    /// nothing. `by_hand` are the changes made by hand that are still to be taken back:
    /// they are told the revisions of what this has put back, as proposals are.
    ///
    /// # Errors
    /// [`Error::CannotUndo`] if something it made or changed has been changed or deleted
    /// since, or another [`Error`].
    pub fn take_back_change(
        &mut self,
        source: Source,
        reversal: &[Reversal],
        by_hand: &mut [HandChange],
    ) -> Result<(), Error> {
        let restored = self.restore_all(source, reversal)?;
        for one in by_hand {
            retell(&mut one.reversal, &restored);
        }
        self.tell_earlier(None, &restored)
    }

    /// Makes everything as it was before the steps, the last first.
    fn restore_all(&mut self, source: Source, reversal: &[Reversal]) -> Result<Restored, Error> {
        // What was changed several times is only compared with how it was left.
        let mut seen = BTreeSet::new();
        // What is as it was before under another revision, with the one it had.
        let mut restored: Restored = BTreeMap::new();
        for step in reversal.iter().rev() {
            match step {
                Reversal::Thing {
                    kind,
                    id,
                    before,
                    after,
                } => {
                    let thing = (kind.clone(), id.clone());
                    let is_last = seen.insert(thing.clone());
                    let now = self.take_back(kind, id, before.as_ref(), *after, is_last)?;
                    match (before, now) {
                        (Some(former), Some(now)) => {
                            restored.insert(thing, (former.revision, now));
                        }
                        _ => {
                            restored.remove(&thing);
                        }
                    }
                }
                Reversal::Setting { key, before, after } => {
                    let settings = self.settings()?;
                    let now = settings.iter().find(|state| state.spec.key == *key);
                    let setting = ("setting".to_owned(), key.clone());
                    if seen.insert(setting) && now.is_none_or(|now| now.value != *after) {
                        let label = now.map_or(key.as_str(), |now| now.spec.label);
                        let why = format!("the setting \"{label}\" has been changed since");
                        return Err(Error::CannotUndo(why));
                    }
                    match before {
                        Some(value) => self.set_setting(source, key, value)?,
                        None => self.reset_setting(key)?,
                    }
                }
            }
        }
        Ok(restored)
    }

    /// Makes changes the rider asked for by hand: the changes a proposal is made of,
    /// carried out the same way, with what it takes to take them back.
    ///
    /// # Errors
    /// Whatever carrying one of them out gives; none is then to be kept.
    pub fn change_by_hand(&mut self, changes: &[Change]) -> Result<HandChange, Error> {
        let outer = self.reversal.replace(Vec::new());
        let created: Result<Vec<_>, Error> =
            changes.iter().try_fold(Vec::new(), |mut all, change| {
                all.extend(self.apply(Source::User, change)?);
                Ok(all)
            });
        let reversal = std::mem::replace(&mut self.reversal, outer).unwrap_or_default();
        Ok(HandChange {
            created: created?,
            reversal,
            at: self.now(),
        })
    }

    /// Takes back a change made by hand. `earlier` are those still to be taken back,
    /// and `moved` another change that is (see [`reversibly`](Self::reversibly)): they
    /// are told the revisions of what this has put back, as proposals are.
    ///
    /// # Errors
    /// [`Error::CannotUndo`] if something it made or changed has been changed or
    /// deleted since; or another [`Error`].
    pub fn take_back_by_hand(
        &mut self,
        change: &HandChange,
        earlier: &mut [HandChange],
        moved: &mut [Reversal],
    ) -> Result<(), Error> {
        let restored = self.revert(Source::User, &change.reversal, change.at)?;
        for one in earlier {
            retell(&mut one.reversal, &restored);
        }
        retell(moved, &restored);
        self.tell_earlier(None, &restored)
    }

    /// What taking `reversal` back has to know of how things are now.
    fn calendar_before(&self, reversal: &[Reversal]) -> Result<CalendarBefore, Error> {
        let mut before = CalendarBefore::default();
        for step in reversal {
            let Reversal::Thing {
                kind,
                id,
                before: former,
                ..
            } = step
            else {
                continue;
            };
            match kind.as_str() {
                PlannedSession::TABLE => {
                    let former = former.as_ref().and_then(|former| former.data.get("slot"));
                    let former = former.and_then(|slot| slot.as_str()?.parse().ok());
                    let now = match id.parse::<Id<PlannedSession>>() {
                        Ok(id) => self.find(id)?.and_then(|row| row.data.slot),
                        Err(_) => None,
                    };
                    before.slots_of_rows.extend(former.into_iter().chain(now));
                }
                PlanSession::TABLE => {
                    if let Ok(id) = id.parse::<Id<PlanSession>>() {
                        let now = self.find(id)?.map(|record| record.data);
                        before.sessions.entry(id).or_insert(now);
                    }
                }
                _ => {}
            }
        }
        Ok(before)
    }

    /// The entries of the calendar are back as they were. What the plans have gained or
    /// lost since is another matter: the calendar is brought to it.
    fn mend_calendar(&mut self, before: &CalendarBefore) -> Result<(), Error> {
        for (id, was) in &before.sessions {
            // Where the reversal had entries of its own they say how it was.
            if !before.slots_of_rows.contains(id)
                && let Some(now) = self.find(*id)?
            {
                self.sync_rows(was.as_ref(), &now)?;
            }
        }
        Ok(())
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
            PlannedSession::TABLE => self.take_back_entry(&step),
            PlanSession::TABLE => self.restore::<PlanSession>(&step),
            LibraryWorkout::TABLE => self.restore::<LibraryWorkout>(&step),
            // Only that a link was refused: see `take_back_refusal`.
            Ride::TABLE => self.take_back_refusal(&step),
            Plan::TABLE => {
                // What the proposal made for it is gone by now: the plan came first.
                if before.is_none()
                    && let Ok(plan) = id.parse::<Id<Plan>>()
                    && !(self.sessions_of(plan)?.is_empty()
                        && self.plan_sessions_of(plan)?.is_empty()
                        && self.workouts_of(plan)?.is_empty())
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
        undone: Option<Id<Proposal>>,
        restored: &Restored,
    ) -> Result<(), Error> {
        for record in self.proposals(ProposalStatus::Accepted)? {
            let mut proposal = record.data;
            let Some(decision) = proposal.decision.as_mut() else {
                continue;
            };
            if Some(record.id) == undone || decision.undone_at.is_some() {
                continue;
            }
            let is_told = retell(&mut decision.reversal, restored);
            if is_told {
                self.replace(record.id, proposal, Some(record.revision))?;
            }
        }
        Ok(())
    }

    /// Makes an entry of the calendar as it was. Where that takes its ride from it, the
    /// rule of a session that has lost its ride holds here too.
    fn take_back_entry(&mut self, step: &Step<'_>) -> Result<Option<u32>, Error> {
        let id: Option<Id<PlannedSession>> = step.id.parse().ok();
        let was_held = match id {
            Some(id) => self.find(id)?.is_some_and(|now| now.data.held_by_plan),
            None => false,
        };
        let revision = self.restore::<PlannedSession>(step)?;
        if let (true, Some(id), Some(_)) = (was_held, id, revision)
            && self.without_its_ride(id, was_held)?
        {
            return Ok(None);
        }
        Ok(revision)
    }

    /// All that a change which can be taken back says of a ride is that it was no planned
    /// session. Only that is made as it was: what the rider has said of the ride since
    /// stays, and of a ride deleted since there is nothing left to say.
    fn take_back_refusal(&mut self, step: &Step<'_>) -> Result<Option<u32>, Error> {
        let (Ok(id), Some(former)) = (step.id.parse::<Id<Ride>>(), step.before) else {
            return Ok(None);
        };
        let former = crate::stored::read_value::<Ride>(former.data.clone()).map_err(|why| {
            Error::Unreadable {
                what: Ride::NAME,
                id: step.id.to_owned(),
                reason: why.to_string(),
            }
        })?;
        let Some(record) = self.find(id)? else {
            return Ok(None);
        };
        let ride = Ride {
            link_refused: former.link_refused,
            ..record.data
        };
        Ok(Some(self.replace(id, ride, None)?.revision))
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
            told: false,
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
            let is_whole = takes_the_whole_plan(change);
            let with_workouts = takes_the_workouts(change);
            if let Some((link, seen)) = change.target_mut() {
                let thing = (crate::entity::target(&link), is_whole, with_workouts);
                let revision = match current.get(&thing) {
                    Some(revision) => *revision,
                    None => match link {
                        EntityLink::Plan(id) if is_whole => {
                            self.revision_with_all(id, with_workouts)?
                        }
                        _ => self.revision_of(link)?,
                    },
                };
                current.insert(thing, revision);
                match link {
                    EntityLink::Session(_) => check_revision::<PlannedSession>(*seen, revision)?,
                    EntityLink::Workout(_) => check_revision::<LibraryWorkout>(*seen, revision)?,
                    EntityLink::PlanSession(_) => check_revision::<PlanSession>(*seen, revision)?,
                    _ if is_whole => check_whole_plan(*seen, revision)?,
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

    /// A number that is another one as soon as a plan, one of its sessions or an entry of
    /// the calendar that is of it is changed, added or gone: the revision of the plan with
    /// all it holds. It is worked out, not kept, so the plan's own revision stays what
    /// taking a proposal back compares.
    ///
    /// With `with_workouts`, the workouts that are the plan's own count too: those that a
    /// removal or a rewriting deletes. A stop leaves them, and the rest of the library is
    /// no part of the plan.
    fn revision_with_all(&self, id: Id<Plan>, with_workouts: bool) -> Result<u32, Error> {
        let mut held = vec![(id.to_string(), self.get(id)?.revision)];
        let sessions = self.plan_sessions_of(id)?.into_iter();
        held.extend(sessions.map(|s| (s.id.to_string(), s.revision)));
        let entries = self.sessions_of(id)?.into_iter();
        held.extend(entries.map(|e| (e.id.to_string(), e.revision)));
        if with_workouts {
            let workouts = self.workouts_of(id)?.into_iter();
            held.extend(workouts.map(|w| (w.id.to_string(), w.revision)));
        }
        held.sort();
        // FNV-1a: the same from every build of the app, which keeps it in proposals.
        let mut hash = 0x811c_9dc5_u32;
        for (id, revision) in held {
            for byte in id.bytes().chain(revision.to_le_bytes()) {
                hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
            }
        }
        Ok(hash)
    }

    /// The revision of something a [`Change`] can act on.
    fn revision_of(&self, link: EntityLink) -> Result<u32, Error> {
        match link {
            EntityLink::Workout(id) => Ok(self.get(id)?.revision),
            EntityLink::Plan(id) => Ok(self.get(id)?.revision),
            EntityLink::Session(id) => Ok(self.get(id)?.revision),
            EntityLink::PlanSession(id) => Ok(self.get(id)?.revision),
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
            Change::LinkRide { id, ride, .. } => {
                let session = self.get(*id)?.data;
                if session.status != SessionStatus::Planned {
                    return Err(Error::CannotLink);
                }
                self.fulfil_session(*id, *ride)?;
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
            Change::CreatePlan { plan, follow } => {
                let imported = self.import_plan(source, plan)?;
                if let Some(follow) = follow {
                    self.follow_as(imported.plan, follow)?;
                }
                return Ok(Some(EntityLink::Plan(imported.plan)));
            }
            Change::ReplacePlan { id, plan, .. } => {
                let standing = self.get(*id)?.data.standing;
                let plan = Plan {
                    standing,
                    ..plan.clone()
                };
                self.update(*id, plan, None)?;
            }
            Change::RewritePlan {
                id, plan, follow, ..
            } => {
                self.rewrite_plan(source, *id, plan)?;
                if let Some(follow) = follow {
                    self.follow_as(*id, follow)?;
                }
            }
            Change::RemovePlan { id, .. } => self.delete(*id)?,
            Change::FollowPlan { id, follow, .. } => {
                self.follow_as(*id, follow)?;
            }
            Change::StopPlan { id, .. } => {
                self.stop(*id)?;
            }
            Change::DuplicatePlan { id, name, .. } => {
                let copy = self.duplicate_plan(source, *id, name.clone())?;
                return Ok(Some(EntityLink::Plan(copy)));
            }
            Change::AddPlanSession(session) => {
                let session = self.add_plan_session(source, session.clone())?;
                return Ok(Some(EntityLink::PlanSession(session.id)));
            }
            Change::ChangePlanSession { id, session, .. } => {
                self.change_plan_session(*id, session.clone(), None)?;
            }
            Change::RemovePlanSession { id, .. } => self.remove_plan_session(*id)?,
        }
        Ok(None)
    }
}

impl Reader<'_> {
    /// What the calendar says against taking `reversal` back, which was carried out at
    /// `decided`: a following or a stopping that it would take back has been built on
    /// since. None if nothing does.
    ///
    /// # Errors
    /// [`Error`].
    pub fn plan_undo_obstacle(
        &self,
        reversal: &[Reversal],
        decided: jiff::Timestamp,
    ) -> Result<Option<&'static str>, Error> {
        let is_followed = |standing| matches!(standing, Standing::Followed { .. });
        let mut seen = BTreeSet::new();
        for step in reversal {
            let Reversal::Thing {
                kind, id, before, ..
            } = step
            else {
                continue;
            };
            // A session of a plan that was ridden since stays as it is.
            if kind == PlanSession::TABLE
                && let Ok(id) = id.parse::<Id<PlanSession>>()
                && self.is_ridden(id)?
            {
                return Ok(Some("a session of its plan has been ridden since"));
            }
            let Some(former) = before else {
                continue;
            };
            // Of what was changed several times, how it was at first counts.
            if kind != Plan::TABLE || !seen.insert(id) {
                continue;
            }
            let Ok(id) = id.parse::<Id<Plan>>() else {
                continue;
            };
            let Some(now) = self.find(id)? else {
                continue;
            };
            let then = former.data.get("standing");
            let then = then.and_then(|then| serde_json::from_value(then.clone()).ok());
            match (now.data.standing, then.unwrap_or(Standing::NotFollowed)) {
                // A following that is taken back: nothing may be left of it.
                (Standing::Followed { .. }, then) if !is_followed(then) => {
                    let present = self.entries_by_session(id)?;
                    let is_left = present.values().any(|row| row.created_at > decided);
                    if is_left {
                        return Ok(Some("its plan has put more on the calendar since"));
                    }
                }
                // A stopping that is taken back: the entries are as they were then.
                (now, Standing::Followed { .. }) if !is_followed(now) => {
                    let sessions = self.plan_sessions_of(id)?;
                    if sessions.iter().any(|session| session.updated_at > decided) {
                        return Ok(Some("its plan has been changed since"));
                    }
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

/// Whether a change takes a plan's sessions with it, so that it is made for the plan as a
/// whole: a change to any of it since makes the change one of an older state.
fn takes_the_whole_plan(change: &Change) -> bool {
    matches!(
        change,
        Change::RewritePlan { .. } | Change::RemovePlan { .. } | Change::StopPlan { .. }
    )
}

/// Whether carrying a change out deletes the workouts that are a plan's own.
fn takes_the_workouts(change: &Change) -> bool {
    matches!(
        change,
        Change::RewritePlan { .. } | Change::RemovePlan { .. }
    )
}

fn check_whole_plan(seen: Option<u32>, current: u32) -> Result<(), Error> {
    match seen {
        Some(seen) if seen != current => Err(Error::Stale {
            what: WHOLE_PLAN,
            seen,
            current,
        }),
        _ => Ok(()),
    }
}

/// What is as it was under another revision, by kind and identifier: the revision it had,
/// and the one it has.
type Restored = BTreeMap<(String, String), (u32, u32)>;

/// How plans and calendar stand before something is taken back.
#[derive(Default)]
struct CalendarBefore {
    /// The sessions of plans that are taken back, with their content now.
    sessions: BTreeMap<Id<PlanSession>, Option<PlanSession>>,
    /// The slots of the entries of the calendar that are taken back.
    slots_of_rows: BTreeSet<Id<PlanSession>>,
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
/// matter of planning and stays: whether it was done, and by which ride. So does where it
/// came from: a change on the calendar leaves the plan as it is written.
fn replan(current: &mut PlannedSession, proposed: &PlannedSession) {
    let mut session = PlannedSession {
        date: current.date,
        plan: current.plan,
        slot: current.slot,
        moved_from: current.moved_from,
        day_before_ride: current.day_before_ride,
        held_by_plan: current.held_by_plan,
        status: current.status,
        ride: current.ride,
        ..proposed.clone()
    };
    if proposed.date != current.date {
        session.move_to(proposed.date);
    }
    *current = session;
}
