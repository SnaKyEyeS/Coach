//! What to do when a planned session is not the same on both sides.
//!
//! The app is the truth (decision 82) and the platform its mirror. But the rider can
//! also change a session on the platform's own page, and he may not want everything
//! that he does here to happen there. So whatever would undo something of his, on
//! either side, is a [`Difference`] that he settles; nothing of it happens by itself:
//!
//! | Here | There | What happens |
//! |---|---|---|
//! | as before | as before | nothing |
//! | changed or new | as before | ours is sent |
//! | as before | changed | [`Difference::ChangedThere`] |
//! | changed | changed | [`Difference::ChangedBoth`] |
//! | as before or changed | deleted | [`Difference::DeletedThere`] |
//! | deleted | there | [`Difference::DeletedHere`] |
//! | deleted | deleted | it is forgotten |
//!
//! He settles it with [`SyncQueue::take_theirs`] or [`SyncQueue::keep_ours`].
//!
//! Taken over are the day and the name, or the deletion. The steps are not: they come
//! back in the platform's own way of writing and would lose what it cannot hold. If they
//! were changed there, ours are sent again, and the difference says so beforehand.
//!
//! Entries of the calendar there that the app did not make are left alone.

use coach_core::model::{
    EntityLink, Id, PlannedSession, Record, SessionStatus, SyncOperation, SyncState,
};
use coach_store::{Reader, Writer};
use jiff::civil::Date;

use super::content::{Agreed, hash_of};
use super::{SyncQueue, enqueue};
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
    /// It was deleted there and is still here.
    DeletedThere {
        /// Which.
        session: Id<PlannedSession>,
    },
    /// It was deleted here and is still there.
    DeletedHere {
        /// Which it was.
        session: Id<PlannedSession>,
        /// As it is there.
        theirs: RemoteSession,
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
}

impl Difference {
    /// The session it is about.
    #[must_use]
    pub fn session(&self) -> Id<PlannedSession> {
        match self {
            Self::ChangedThere { session, .. }
            | Self::DeletedThere { session }
            | Self::DeletedHere { session, .. }
            | Self::ChangedBoth { session, .. } => *session,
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
struct Known {
    id: Id<PlannedSession>,
    remote_id: String,
    agreed: Agreed,
    ours: PlannedSession,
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
    ///
    /// # Errors
    /// [`ReconcileError`].
    pub fn reconcile(
        &self,
        source: &dyn SessionSource,
        first: Date,
        last: Date,
    ) -> Result<Vec<Difference>, ReconcileError> {
        let differences = self.compare(source, first, last)?;
        self.send_calendar_but(first, last, &differences)?;
        Ok(differences)
    }

    /// Compares the sessions still to do from one day to another with what the platform
    /// has. Nothing is changed, here or there, and nothing noted to be sent; what is gone
    /// or over on both sides is forgotten.
    ///
    /// # Errors
    /// [`ReconcileError`].
    pub fn compare(
        &self,
        source: &dyn SessionSource,
        first: Date,
        last: Date,
    ) -> Result<Vec<Difference>, ReconcileError> {
        let (known, orphans) = self
            .store
            .read(|reader| Ok((self.known(reader, first, last)?, self.orphans(reader)?)))?;
        let mut differences = Vec::new();
        if known.is_empty() && orphans.is_empty() {
            return Ok(differences);
        }
        let theirs = source.sessions(first, last)?;
        for known in known {
            let remote = match theirs.iter().find(|remote| remote.id == known.remote_id) {
                Some(remote) => Some(remote.clone()),
                // Not in these days: moved out of them, or gone.
                None => source.session(&known.remote_id)?,
            };
            differences.extend(difference(&known, remote));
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
            match remote.filter(|remote| remote.date >= first) {
                Some(theirs) => differences.push(Difference::DeletedHere {
                    session: id,
                    theirs,
                }),
                None => self
                    .store
                    .write(|writer| writer.delete::<SyncState>(state.id))?,
            }
        }
        Ok(differences)
    }

    fn known(
        &self,
        reader: &Reader<'_>,
        first: Date,
        last: Date,
    ) -> Result<Vec<Known>, coach_store::Error> {
        let mut known = Vec::new();
        for session in reader.sessions_between(first, last)? {
            let state = reader.sync_state(self.key(), EntityLink::Session(session.id))?;
            let Some(state) = state.map(|record| record.data) else {
                continue;
            };
            let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
            if session.data.status == SessionStatus::Planned
                && let (Some(remote_id), Some(agreed)) = (state.remote_id, agreed)
            {
                known.push(Known {
                    id: session.id,
                    remote_id,
                    agreed,
                    ours: session.data,
                });
            }
        }
        Ok(known)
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
    /// was deleted here stays there, and is forgotten here.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn take_theirs(&self, difference: &Difference) -> Result<(), coach_store::Error> {
        self.store.write(|writer| match difference {
            Difference::DeletedThere { session } => {
                self.forget(writer, *session)?;
                writer.delete(*session)
            }
            Difference::DeletedHere { session, .. } => self.forget(writer, *session),
            Difference::ChangedThere {
                session,
                theirs,
                is_text_changed,
            } => self.adopt(writer, *session, theirs, *is_text_changed),
            // Our text has to be sent, whatever theirs is.
            Difference::ChangedBoth {
                session, theirs, ..
            } => self.adopt(writer, *session, theirs, true),
        })
    }

    /// Has it there as it is here: ours is sent again, or deleted there if it was
    /// deleted here. Only what the rider was told of is replaced: if theirs changes once
    /// more before ours arrives, that is another difference.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn keep_ours(&self, difference: &Difference) -> Result<(), coach_store::Error> {
        self.store.write(|writer| {
            let link = EntityLink::Session(difference.session());
            let mut state = self.state(writer, link)?;
            match difference {
                Difference::DeletedHere { theirs, .. } => {
                    state.remote_id = Some(theirs.id.clone());
                    state.content_hash = Some(Agreed::of_theirs(theirs).to_string());
                    return enqueue(writer, state, SyncOperation::Remove);
                }
                Difference::DeletedThere { .. } => {
                    state.remote_id = None;
                    state.content_hash = None;
                }
                Difference::ChangedThere { theirs, .. }
                | Difference::ChangedBoth { theirs, .. } => {
                    state.content_hash = Some(Agreed::of_theirs(theirs).to_string());
                }
            }
            enqueue(writer, state, SyncOperation::Push)
        })
    }

    /// Whether a session is no longer what it was when both sides last agreed, so that
    /// the rider has to say what becomes of it. Asked right before it is replaced by ours
    /// or, without one, deleted.
    pub(super) fn is_different_there(
        &self,
        state: &SyncState,
        ours: Option<&PlannedSession>,
    ) -> Result<bool, PlatformError> {
        let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
        let (Some(source), Some(remote_id), Some(agreed)) =
            (self.target.session_source(), &state.remote_id, agreed)
        else {
            return Ok(false);
        };
        let remote = source.session(remote_id)?;
        let EntityLink::Session(id) = state.entity else {
            return Ok(false);
        };
        Ok(match (ours, remote) {
            (Some(ours), remote) => {
                let known = Known {
                    id,
                    remote_id: remote_id.clone(),
                    agreed,
                    ours: ours.clone(),
                };
                difference(&known, remote).is_some()
            }
            (None, Some(theirs)) => agreed.is_changed_there(&Agreed::of_theirs(&theirs)),
            // It is gone already.
            (None, None) => false,
        })
    }

    fn forget(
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
        must_send: bool,
    ) -> Result<(), coach_store::Error> {
        let title = theirs.title.trim();
        let ours = writer.edit(session, |session| {
            session.move_to(theirs.date);
            // A name may be missing there and never here.
            if !title.is_empty() {
                session.title = title.chars().take(200).collect();
            }
        })?;
        let mut state = self.state(writer, EntityLink::Session(session))?;
        state.content_hash = Some(Agreed::new(&ours.data, theirs).to_string());
        if must_send || state.pending.is_some() {
            enqueue(writer, state, SyncOperation::Push)
        } else {
            state.last_sync = Some(writer.now());
            state.last_error = None;
            writer.set_sync_state(state)?;
            Ok(())
        }
    }
}

/// What the rider should settle about a session that is here.
fn difference(known: &Known, remote: Option<RemoteSession>) -> Option<Difference> {
    let session = known.id;
    let Some(theirs) = remote else {
        return Some(Difference::DeletedThere { session });
    };
    let now = Agreed::new(&known.ours, &theirs);
    if !known.agreed.is_changed_there(&now) {
        return None;
    }
    let is_text_changed = known.agreed.is_text_changed(&now);
    if hash_of(&known.ours) == known.agreed.ours {
        return Some(Difference::ChangedThere {
            session,
            theirs,
            is_text_changed,
        });
    }
    // Not if ours was given the day and the name that theirs has: then theirs was taken
    // over.
    let is_taken_over = known.agreed.is_taken_over(&now, &known.ours, &theirs);
    (!is_taken_over).then_some(Difference::ChangedBoth {
        session,
        theirs,
        is_text_changed,
    })
}
