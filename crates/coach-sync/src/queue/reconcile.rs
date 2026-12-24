//! What to do when a planned session is not the same on both sides.
//!
//! The app is the truth (decision 82) and the platform its mirror. But the rider can
//! also move a session on the platform's own page, and that must not vanish without a
//! word. So:
//!
//! | Changed here | Changed there | What happens |
//! |---|---|---|
//! | no | no | nothing |
//! | yes | no | ours is sent |
//! | no | yes | nothing by itself: [`Difference::ChangedThere`]. The rider takes it over ([`SyncQueue::take_theirs`]) or sends ours again ([`SyncQueue::send_session`]) |
//! | yes | yes | ours is sent and replaces theirs, which is reported: [`Difference::Overruled`] |
//! | no | deleted | nothing by itself: [`Difference::DeletedThere`], with the same choice |
//! | yes | deleted | ours is sent, which makes it anew |
//!
//! Taken over are the day and the name, or the deletion. The steps are not: they come
//! back in the platform's own way of writing and would lose what it cannot hold. If they
//! were changed there, ours are sent again, and the difference says so beforehand.
//!
//! Entries of the calendar there that the app did not make are left alone.

use coach_core::model::{EntityLink, Id, PlannedSession, SessionStatus, SyncOperation, SyncState};
use coach_store::Writer;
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
    /// It was deleted there and not changed here.
    DeletedThere {
        /// Which.
        session: Id<PlannedSession>,
    },
    /// It was changed on both sides. Ours is on its way.
    Overruled {
        /// Which.
        session: Id<PlannedSession>,
        /// As it was there.
        theirs: RemoteSession,
    },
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

impl SyncQueue {
    /// Compares the sessions still to do from one day to another with what the platform
    /// has, notes what is to be sent, and returns what the rider should know or decide.
    /// Nothing here is changed.
    ///
    /// # Errors
    /// [`ReconcileError`].
    pub fn reconcile(
        &self,
        source: &dyn SessionSource,
        first: Date,
        last: Date,
    ) -> Result<Vec<Difference>, ReconcileError> {
        let name = self.name();
        let known: Vec<(Id<PlannedSession>, String, Agreed, PlannedSession)> =
            self.store.read(|reader| {
                let mut known = Vec::new();
                for session in reader.sessions_between(first, last)? {
                    let state = reader.sync_state(name, EntityLink::Session(session.id))?;
                    let Some(state) = state.map(|record| record.data) else {
                        continue;
                    };
                    let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
                    if session.data.status == SessionStatus::Planned
                        && state.pending.is_none()
                        && let (Some(id), Some(agreed)) = (state.remote_id, agreed)
                    {
                        known.push((session.id, id, agreed, session.data));
                    }
                }
                Ok(known)
            })?;
        let mut differences = Vec::new();
        if !known.is_empty() {
            let theirs = source.sessions(first, last)?;
            for (session, id, agreed, ours) in known {
                let remote = match theirs.iter().find(|remote| remote.id == id) {
                    Some(remote) => Some(remote.clone()),
                    // Not in these days: moved out of them, or gone.
                    None => source.session(&id)?,
                };
                let is_changed_here = hash_of(&ours) != agreed.ours;
                let Some(theirs) = remote else {
                    if !is_changed_here {
                        differences.push(Difference::DeletedThere { session });
                    }
                    continue;
                };
                let now = Agreed::new(&ours, &theirs);
                match (is_changed_here, agreed.is_changed_there(&now)) {
                    (false, true) => differences.push(Difference::ChangedThere {
                        session,
                        theirs,
                        is_text_changed: agreed.is_text_changed(&now),
                    }),
                    (true, true) => differences.push(Difference::Overruled { session, theirs }),
                    _ => {}
                }
            }
        }
        // Everything changed here, also what was changed there.
        self.send_calendar(first, last)?;
        Ok(differences)
    }

    /// Takes over what was changed there: the day and the name, or that it was deleted.
    /// Of a difference that was overruled, too, for a rider who thinks better of it.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn take_theirs(&self, difference: &Difference) -> Result<(), coach_store::Error> {
        self.store.write(|writer| match difference {
            Difference::DeletedThere { session } => {
                let state = writer.sync_state(self.name(), EntityLink::Session(*session))?;
                if let Some(state) = state {
                    writer.delete::<SyncState>(state.id)?;
                }
                writer.delete(*session)
            }
            Difference::ChangedThere {
                session,
                theirs,
                is_text_changed,
            } => self.adopt(writer, *session, theirs, *is_text_changed),
            // Ours is on its way or there already, so theirs has to be sent.
            Difference::Overruled { session, theirs } => self.adopt(writer, *session, theirs, true),
        })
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
