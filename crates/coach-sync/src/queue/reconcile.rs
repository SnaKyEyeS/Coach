//! What to do when a planned session is not the same on both sides.
//!
//! The app is the truth (decision 82) and the platform its mirror. But the rider can
//! also change a session on the platform's own page. So whatever would undo something of
//! his there is a [`Difference`] that he settles; nothing of it happens by itself:
//!
//! | Here | There | What happens |
//! |---|---|---|
//! | as before | as before | nothing |
//! | changed or new | as before | ours is sent |
//! | as before | changed | [`Difference::ChangedThere`] |
//! | changed | changed | [`Difference::ChangedBoth`] |
//! | as before or changed | deleted | [`Difference::DeletedThere`] |
//! | deleted | as before | it is deleted (decision 297) |
//! | deleted | changed | [`Difference::DeletedHere`] |
//! | deleted | deleted | it is forgotten |
//!
//! Only the days from today on are compared. What lies before them is left as it is, on
//! both sides, with one exception: a session that was changed here, is now on an earlier
//! day, and is there still on a day to come. It was moved into the past, and goes by the
//! table like any other ([`Difference::MovedBack`] if ours is simply to be sent).
//!
//! He settles it with [`SyncQueue::take_theirs`] or [`SyncQueue::keep_ours`].
//!
//! What a comparison found is as old as its reading of the two sides.
//! [`SyncQueue::still_asked`] alone says what of it the rider is still to be asked: what
//! is held back, what is shown to him and what an answer of his may act on go by it.
//!
//! Taken over are the day, the name, the kind of entry and, of one without steps, the
//! length; or the deletion. The text, in which the steps
//! are, never is: it comes back in the platform's own way of writing and would lose what
//! it cannot hold. A text that was changed there is therefore a difference for as long as
//! the rider has not said whether ours replaces it or it stays, whatever became of the day
//! and the name. If it stays, the next change here asks again.
//!
//! Entries of the calendar there that the app did not make are left alone.

use std::collections::HashSet;
use std::sync::PoisonError;

use coach_core::model::{
    EntityLink, Id, PlannedSession, Record, SessionStatus, SyncOperation, SyncState,
};
use coach_store::{Reader, Writer};
use jiff::civil::Date;

use super::content::{Agreed, hash_of};
use super::{SyncQueue, as_told, enqueue, told_sessions};
use crate::platform::{PlatformError, RemoteSession, SessionSource};

/// A planned session that is not the same on both sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    /// It was changed there and not here.
    ChangedThere {
        /// Which.
        session: Id<PlannedSession>,
        /// As it is there.
        theirs: RemoteSession,
        /// Its text was changed, which cannot be taken over.
        is_text_changed: bool,
    },
    /// It was deleted there. Whether it is still here, for the rider to be asked about,
    /// is judged when this is noted.
    DeletedThere {
        /// Which.
        session: Id<PlannedSession>,
        /// What the platform called the entry that is gone, if that is known: one that
        /// is sent again and deleted again is another question.
        remote_id: Option<String>,
    },
    /// It was deleted here, and cannot simply be deleted there.
    DeletedHere {
        /// Which it was.
        session: Id<PlannedSession>,
        /// As it is there.
        theirs: RemoteSession,
        /// It was changed there, or has steps there that the rider wanted left alone. If
        /// not, the platform refused to delete it.
        is_changed_there: bool,
    },
    /// It was changed on both sides.
    ChangedBoth {
        /// Which.
        session: Id<PlannedSession>,
        /// As it is there.
        theirs: RemoteSession,
        /// Its text was changed there, which cannot be taken over.
        is_text_changed: bool,
    },
    /// It was not here when it was looked, and what is there of it lies before the days
    /// compared. Never asked: it is forgotten, if it is still not here when noted.
    Over {
        /// Which it was.
        session: Id<PlannedSession>,
    },
    /// It was changed here and is on a day before those compared, while what is there of
    /// it, unchanged, is still among them: it was moved into the past. Never asked: ours
    /// is noted to be sent.
    MovedBack {
        /// Which.
        session: Id<PlannedSession>,
    },
}

impl Difference {
    /// Notes of what was found that the rider has taken over the kind of entry there.
    pub fn keep_their_kind(&mut self) {
        if let Self::ChangedThere { theirs, .. } | Self::ChangedBoth { theirs, .. } = self {
            theirs.is_kind_kept = theirs.category.is_some();
        }
    }

    /// The session it is about.
    #[must_use]
    pub fn session(&self) -> Id<PlannedSession> {
        match self {
            Self::ChangedThere { session, .. }
            | Self::DeletedThere { session, .. }
            | Self::DeletedHere { session, .. }
            | Self::ChangedBoth { session, .. }
            | Self::Over { session }
            | Self::MovedBack { session } => *session,
        }
    }
}

/// Why the two sides could not be compared.
#[derive(Debug, thiserror::Error)]
pub enum ReconcileError {
    /// The platform did not answer as hoped.
    #[error(transparent)]
    Platform(#[from] PlatformError),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] coach_store::Error),
}

/// A session of ours that is there, or may be.
pub(super) struct Known {
    id: Id<PlannedSession>,
    remote_id: String,
    agreed: Agreed,
    ours: PlannedSession,
}

impl Known {
    /// None if it is not known what is there of it, or what both sides had.
    fn of(id: Id<PlannedSession>, state: SyncState, ours: PlannedSession) -> Option<Self> {
        let agreed = state.content_hash.as_deref().and_then(Agreed::parse)?;
        let remote_id = state.remote_id?;
        Some(Self {
            id,
            remote_id,
            agreed,
            ours,
        })
    }
}

/// What is known there of a session that is not here any more.
struct Orphan {
    id: Id<PlannedSession>,
    state: Record<SyncState>,
}

impl SyncQueue {
    /// Compares the sessions still to do from one day to another with what the platform
    /// has, and notes what is to be sent: everything that is not among the differences,
    /// which are returned for the rider to settle.
    /// See [`send_calendar_telling`](Self::send_calendar_telling).
    ///
    /// # Errors
    /// [`ReconcileError`].
    pub fn reconcile(
        &self,
        source: &dyn SessionSource,
        first: Date,
        last: Date,
    ) -> Result<Vec<Difference>, ReconcileError> {
        let found = self.compare(source, first, last)?;
        let mut asked = Vec::new();
        self.send_calendar_telling(first, last, &found, |still| asked = still)?;
        Ok(asked)
    }

    /// What the rider is still to be asked of a difference that was found, with what is
    /// known now: the difference as it is by now (changed here since, it is changed on
    /// both sides), or none, if he has answered it or nothing is left of it. Theirs is
    /// as it was when it was found.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn still_asked(
        &self,
        reader: &Reader<'_>,
        found: &Difference,
    ) -> Result<Option<Difference>, coach_store::Error> {
        let id = found.session();
        let state = reader.sync_state(self.key(), EntityLink::Session(id))?;
        let Some(state) = state.map(|record| record.data) else {
            return Ok(None);
        };
        let theirs = match found {
            Difference::Over { .. } | Difference::MovedBack { .. } => return Ok(None),
            Difference::DeletedThere { .. } => None,
            Difference::ChangedThere { theirs, .. }
            | Difference::DeletedHere { theirs, .. }
            | Difference::ChangedBoth { theirs, .. } => Some(theirs.clone()),
        };
        let Some(record) = reader.find(id)? else {
            return Ok(theirs.and_then(|theirs| deleted_here(id, &state, theirs)));
        };
        if record.data.status != SessionStatus::Planned {
            return Ok(None);
        }
        let known = Known::of(id, state, as_told(reader, record.data)?);
        Ok(known.and_then(|known| difference(&known, theirs)))
    }

    /// Whether an answer to this difference still says something: it
    /// [is still asked](Self::still_asked), and about the same: a session that has come
    /// back, or one that is gone meanwhile, is another question.
    ///
    /// Once an answer has been sent, what both sides agree on is newer than the difference
    /// it answered, which cannot be told from here: whoever keeps differences drops each
    /// when it is answered.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn is_open(
        &self,
        reader: &Reader<'_>,
        shown: &Difference,
    ) -> Result<bool, coach_store::Error> {
        let question = |difference: &Difference| {
            (
                matches!(difference, Difference::DeletedThere { .. }),
                matches!(difference, Difference::DeletedHere { .. }),
            )
        };
        let now = self.still_asked(reader, shown)?;
        Ok(now.is_some_and(|now| question(&now) == question(shown)))
    }

    /// Compares the sessions still to do from one day to another with what the platform
    /// has, and those moved to before these days that are there within them. Nothing is changed, here or there, and nothing noted or forgotten: the two
    /// sides are read before the platform answers, and the rider may speak meanwhile.
    /// What is gone or over on both sides is among what is returned, and is forgotten by
    /// [`send_calendar_telling`](Self::send_calendar_telling), if it is so then.
    ///
    /// # Errors
    /// [`ReconcileError`].
    pub fn compare(
        &self,
        source: &dyn SessionSource,
        first: Date,
        last: Date,
    ) -> Result<Vec<Difference>, ReconcileError> {
        let (known, moved_back, orphans) = self.store.read(|reader| {
            let known = self.known(reader, first, last)?;
            Ok((
                known,
                self.changed_before(reader, first)?,
                self.orphans(reader)?,
            ))
        })?;
        let mut differences = Vec::new();
        let mut ahead = HashSet::new();
        if known.is_empty() && moved_back.is_empty() && orphans.is_empty() {
            self.saw_ahead(ahead);
            return Ok(differences);
        }
        let theirs = source.sessions(first, last)?;
        for known in known {
            let remote = match theirs.iter().find(|remote| remote.id == known.remote_id) {
                Some(remote) => Some(remote.clone()),
                // Not in these days: moved out of them, or gone.
                None => source.session(&known.remote_id)?,
            };
            if remote.as_ref().is_some_and(|remote| remote.date >= first) {
                ahead.insert(known.id);
            }
            differences.extend(difference(&known, remote));
        }
        // Only what is listed, so still there on a day to come: what is not is gone or in
        // the past there, and is not looked after.
        for known in moved_back {
            // A listing may hold a little more than the days asked for.
            let is_it =
                |remote: &&RemoteSession| remote.id == known.remote_id && remote.date >= first;
            let Some(remote) = theirs.iter().find(is_it) else {
                continue;
            };
            let session = known.id;
            ahead.insert(session);
            differences.push(
                difference(&known, Some(remote.clone()))
                    .unwrap_or(Difference::MovedBack { session }),
            );
        }
        for Orphan { id, state } in orphans {
            let external_id = super::external_id(EntityLink::Session(id));
            let is_it = |remote: &&RemoteSession| {
                state.data.remote_id.as_ref() == Some(&remote.id)
                    || remote.external_id.as_ref() == Some(&external_id)
            };
            let remote = match (theirs.iter().find(is_it), &state.data.remote_id) {
                (Some(remote), _) => Some(remote.clone()),
                (None, Some(remote_id)) => source.session(remote_id)?,
                (None, None) => None,
            };
            match remote {
                Some(theirs) if theirs.date >= first => {
                    ahead.insert(id);
                    differences.extend(deleted_here(id, &state.data, theirs));
                }
                Some(_) => differences.push(Difference::Over { session: id }),
                None => differences.push(Difference::DeletedThere {
                    session: id,
                    remote_id: state.data.remote_id.clone(),
                }),
            }
        }
        self.saw_ahead(ahead);
        Ok(differences)
    }

    fn saw_ahead(&self, sessions: HashSet<Id<PlannedSession>>) {
        *self.ahead.lock().unwrap_or_else(PoisonError::into_inner) = sessions;
    }

    fn known(
        &self,
        reader: &Reader<'_>,
        first: Date,
        last: Date,
    ) -> Result<Vec<Known>, coach_store::Error> {
        let mut known = Vec::new();
        for session in told_sessions(reader, first, last)? {
            let state = reader.sync_state(self.key(), EntityLink::Session(session.id))?;
            let Some(state) = state.map(|record| record.data) else {
                continue;
            };
            if session.data.status == SessionStatus::Planned {
                known.extend(Known::of(session.id, state, session.data));
            }
        }
        Ok(known)
    }

    /// The sessions still to do before `first` that are not as they were when both sides
    /// last agreed.
    pub(super) fn changed_before(
        &self,
        reader: &Reader<'_>,
        first: Date,
    ) -> Result<Vec<Known>, coach_store::Error> {
        let mut changed = Vec::new();
        for state in reader.all::<SyncState>()? {
            let EntityLink::Session(id) = state.data.entity else {
                continue;
            };
            if state.data.target != self.key() {
                continue;
            }
            let Some(record) = reader.find(id)? else {
                continue;
            };
            if record.data.date >= first || record.data.status != SessionStatus::Planned {
                continue;
            }
            let known = Known::of(id, state.data, as_told(reader, record.data)?);
            changed.extend(known.filter(|known| !known.agreed.is_current(&hash_of(&known.ours))));
        }
        Ok(changed)
    }

    /// Notes that the sessions which were deleted here are to be deleted there, too, but
    /// for those the rider has to say something about. Returns how many were noted.
    pub(super) fn delete_there(
        &self,
        writer: &mut Writer<'_>,
        is_held: impl Fn(Id<PlannedSession>) -> bool,
    ) -> Result<usize, coach_store::Error> {
        let mut count = 0;
        for Orphan { id, state } in self.orphans(writer)? {
            if !is_held(id) && !is_refused(&state.data) {
                enqueue(writer, state.data, SyncOperation::Remove)?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// How many sessions were deleted here and are not known to be deleted there. Some of
    /// them may be over by now, or gone.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn count_deleted(&self, reader: &Reader<'_>) -> Result<usize, coach_store::Error> {
        let orphans = self.orphans(reader)?;
        let is_there = |orphan: &&Orphan| orphan.state.data.remote_id.is_some();
        Ok(orphans.iter().filter(is_there).count())
    }

    fn orphans(&self, reader: &Reader<'_>) -> Result<Vec<Orphan>, coach_store::Error> {
        let mut orphans = Vec::new();
        for state in reader.all::<SyncState>()? {
            let EntityLink::Session(id) = state.data.entity else {
                continue;
            };
            let is_leaving = state
                .data
                .pending
                .as_ref()
                .is_some_and(|pending| pending.operation == SyncOperation::Remove);
            if state.data.target == self.key()
                && !is_leaving
                && !reader.exists(&state.data.entity)?
            {
                orphans.push(Orphan { id, state });
            }
        }
        Ok(orphans)
    }

    /// Takes over what is there: the day and the name, or that it was deleted. One that
    /// was deleted here stays there, and is forgotten here. A text that was changed there
    /// stays a difference; if it is the only one, it is left there as it is.
    ///
    /// False if it is not [open](Self::is_open) any more: then nothing is done.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn take_theirs(&self, difference: &Difference) -> Result<bool, coach_store::Error> {
        self.store
            .write(|writer| self.take_theirs_in(writer, difference))
    }

    /// [`take_theirs`](Self::take_theirs) as part of a write of the caller's.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn take_theirs_in(
        &self,
        writer: &mut Writer<'_>,
        difference: &Difference,
    ) -> Result<bool, coach_store::Error> {
        if !self.is_open(writer, difference)? {
            return Ok(false);
        }
        match difference {
            Difference::Over { .. } | Difference::MovedBack { .. } => return Ok(false),
            Difference::DeletedThere { session, .. } => {
                self.forget(writer, *session)?;
                writer.delete(*session)?;
            }
            Difference::DeletedHere { session, .. } => self.forget(writer, *session)?,
            Difference::ChangedThere {
                session, theirs, ..
            }
            | Difference::ChangedBoth {
                session, theirs, ..
            } => self.adopt(writer, *session, theirs)?,
        }
        Ok(true)
    }

    /// Has it there as it is here: ours is sent again, or deleted there if it was
    /// deleted here. Only what the rider was told of is replaced: if theirs changes once
    /// more before ours arrives, that is another difference.
    ///
    /// False if it is not [open](Self::is_open) any more: then nothing is done.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn keep_ours(&self, difference: &Difference) -> Result<bool, coach_store::Error> {
        self.store
            .write(|writer| self.keep_ours_in(writer, difference))
    }

    /// [`keep_ours`](Self::keep_ours) as part of a write of the caller's.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn keep_ours_in(
        &self,
        writer: &mut Writer<'_>,
        difference: &Difference,
    ) -> Result<bool, coach_store::Error> {
        if !self.is_open(writer, difference)? {
            return Ok(false);
        }
        let link = EntityLink::Session(difference.session());
        let mut state = self.state(writer, link)?;
        match difference {
            Difference::Over { .. } | Difference::MovedBack { .. } => return Ok(false),
            Difference::DeletedHere { theirs, .. } => {
                state.remote_id = Some(theirs.id.clone());
                // Read as it was agreed on; with nothing agreed, as it is.
                let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
                let now = agreed.map_or_else(
                    || Agreed::of_unknown(theirs),
                    |agreed| agreed.reading(theirs),
                );
                state.content_hash = Some(now.to_string());
                enqueue(writer, state, SyncOperation::Remove)?;
                return Ok(true);
            }
            Difference::DeletedThere { .. } => {
                state.remote_id = None;
                state.content_hash = None;
            }
            Difference::ChangedThere { theirs, .. } | Difference::ChangedBoth { theirs, .. } => {
                let ours = writer.get(difference.session())?.data;
                let mut agreed = Agreed::of_theirs(theirs, &ours);
                // A kind that he took over before is no part of this question.
                if theirs.is_kind_kept {
                    agreed = agreed.keeping_their_kind(theirs);
                }
                state.content_hash = Some(agreed.to_string());
            }
        }
        enqueue(writer, state, SyncOperation::Push)?;
        Ok(true)
    }

    /// Notes what goes with what the caller has taken over of a session, in the write in
    /// which it did: the kind of entry there; and of a replacement that was refused, that
    /// ours is not to be sent after all. Nothing else is noted: taken back here, it is
    /// asked again.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn took_over_in(
        &self,
        writer: &mut Writer<'_>,
        difference: &Difference,
    ) -> Result<(), coach_store::Error> {
        let (Difference::ChangedThere { theirs, .. } | Difference::ChangedBoth { theirs, .. }) =
            difference
        else {
            return Ok(());
        };
        let link = EntityLink::Session(difference.session());
        let mut state = self.state(writer, link)?;
        let Some(mut agreed) = state.content_hash.as_deref().and_then(Agreed::parse) else {
            return Ok(());
        };
        if theirs.is_replacement_refused {
            let ours = writer.get(difference.session())?.data;
            let ours = hash_of(&as_told(writer, ours)?);
            agreed = agreed.having_taken(theirs, ours);
            state.last_error = None;
        } else if theirs.category.is_none() {
            return Ok(());
        }
        if theirs.category.is_some() {
            agreed = agreed.keeping_their_kind(theirs);
        }
        state.content_hash = Some(agreed.to_string());
        writer.set_sync_state(state)?;
        Ok(())
    }

    /// Whether a session is no longer what it was when both sides last agreed, so that
    /// the rider has to say what becomes of it. Asked right before it is replaced by ours
    /// or, without one, deleted.
    pub(super) fn is_different_there(
        &self,
        state: &SyncState,
        ours: Option<&PlannedSession>,
        remote: Option<RemoteSession>,
    ) -> bool {
        let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
        let EntityLink::Session(id) = state.entity else {
            return false;
        };
        match (ours, remote, agreed) {
            // Never there, as far as is known: there is nothing to be different from.
            (_, None, _) if state.remote_id.is_none() => false,
            (Some(ours), remote, Some(agreed)) => {
                let known = Known {
                    id,
                    remote_id: String::new(),
                    agreed,
                    ours: ours.clone(),
                };
                difference(&known, remote).is_some()
            }
            (None, Some(theirs), Some(_)) => is_changed_there(state, &theirs),
            // Nobody knows what it was: whatever is there is not ours to replace.
            (_, Some(_), None) => true,
            // It is gone already.
            (_, None, _) => false,
        }
    }

    pub(super) fn forget(
        &self,
        writer: &mut Writer<'_>,
        session: Id<PlannedSession>,
    ) -> Result<(), coach_store::Error> {
        match writer.sync_state(self.key(), EntityLink::Session(session))? {
            Some(state) => writer.delete::<SyncState>(state.id),
            None => Ok(()),
        }
    }

    fn adopt(
        &self,
        writer: &mut Writer<'_>,
        session: Id<PlannedSession>,
        theirs: &RemoteSession,
    ) -> Result<(), coach_store::Error> {
        let mut state = self.state(writer, EntityLink::Session(session))?;
        let ours = as_told(writer, writer.get(session)?.data)?;
        let now = Agreed::of_theirs(theirs, &ours).keeping_their_kind(theirs);
        let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
        let agreed = agreed.unwrap_or_else(|| now.clone());
        let is_changed_here = hash_of(&ours) != agreed.ours;
        let is_other_length = theirs.is_other_length(&ours);
        state.pending = None;
        state.last_error = None;
        state.last_sync = Some(writer.now());
        if theirs.is_named_as(&ours) {
            // Nothing but the text: it stays there, and ours stays here.
            let agreed = now.with_ours(hash_of(&ours)).with_text_theirs();
            state.content_hash = Some(agreed.to_string());
            writer.set_sync_state(state)?;
            return Ok(());
        }
        let title = theirs.title.trim();
        let ours = writer.edit(session, |session| {
            session.move_to(theirs.date);
            // A name may be missing there and never here.
            if !title.is_empty() {
                session.title = title.chars().take(200).collect();
            }
            if is_other_length {
                session.duration_s = theirs.duration_s;
            }
        })?;
        let mut agreed = agreed.with_head_of(theirs, &ours.data);
        if !is_changed_here {
            agreed = agreed.with_ours(hash_of(&as_told(writer, ours.data)?));
        }
        state.content_hash = Some(agreed.to_string());
        // What else was changed here is still to be sent, unless the text is in question.
        if is_changed_here && !agreed.is_text_changed(&now) {
            return enqueue(writer, state, SyncOperation::Push);
        }
        writer.set_sync_state(state)?;
        Ok(())
    }
}

/// Whether what is there of a session is not what it was when both sides last agreed, or
/// is not known to be, or was left to the rider.
fn is_changed_there(state: &SyncState, theirs: &RemoteSession) -> bool {
    let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
    agreed.is_none_or(|agreed| {
        let agreed = agreed.seeing(theirs);
        let now = agreed.reading(theirs);
        agreed.is_text_theirs() || agreed.is_changed_there(&now)
    })
}

/// Whether the platform did not do the last thing it was asked.
fn is_refused(state: &SyncState) -> bool {
    state.pending.is_none() && state.last_error.is_some()
}

/// What the rider should settle about a session that is not here any more and still
/// there: none if it can simply be deleted there, or is noted to be.
fn deleted_here(
    session: Id<PlannedSession>,
    state: &SyncState,
    theirs: RemoteSession,
) -> Option<Difference> {
    let is_leaving = state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.operation == SyncOperation::Remove);
    let is_changed_there = is_changed_there(state, &theirs);
    let is_asked = !is_leaving && (is_changed_there || is_refused(state));
    is_asked.then_some(Difference::DeletedHere {
        session,
        theirs,
        is_changed_there,
    })
}

/// What the rider should settle about a session that is here.
fn difference(known: &Known, remote: Option<RemoteSession>) -> Option<Difference> {
    let session = known.id;
    let Some(mut theirs) = remote else {
        return Some(Difference::DeletedThere {
            session,
            remote_id: Some(known.remote_id.clone()),
        });
    };
    let agreed = &known.agreed.seeing(&theirs);
    let now = agreed.reading(&theirs);
    theirs.is_kind_kept = agreed.is_kept_kind(theirs.category.as_deref());
    // What was to replace it was refused: he is told, and says what becomes of it.
    let refused = agreed.refused_text(&hash_of(&known.ours), &now);
    theirs.is_replacement_refused = false;
    if let Some(is_text_changed) = refused
        && (is_text_changed || !theirs.is_named_as(&known.ours))
    {
        theirs.is_replacement_refused = true;
        return Some(Difference::ChangedBoth {
            session,
            theirs,
            is_text_changed,
        });
    }
    let is_changed_here = hash_of(&known.ours) != agreed.ours;
    // A text that was left to him is in question again when ours is to be sent.
    let is_text_changed =
        agreed.is_text_changed(&now) || (is_changed_here && agreed.is_text_theirs());
    // Day and name that ours was given meanwhile are no difference any more. The text is,
    // whatever became of those.
    let is_head_changed = agreed.is_head_changed(&now) && !theirs.is_named_as(&known.ours);
    if !is_head_changed && !is_text_changed {
        return None;
    }
    Some(if is_changed_here {
        Difference::ChangedBoth {
            session,
            theirs,
            is_text_changed,
        }
    } else {
        Difference::ChangedThere {
            session,
            theirs,
            is_text_changed,
        }
    })
}
