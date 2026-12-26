//! What the rider says of a ride, told of the ride that is there: how it felt, the
//! exertion and the note.
//!
//! The ride goes first: what he says of it may be said long after. It is an operation of
//! its own, [`SyncOperation::Annotate`], noted when the rider says something
//! ([`SyncQueue::send_annotations`]) and when a ride with something said of it is sent or
//! found there. The upload of a ride and this never wait together: there is one operation
//! for a thing, this one is only noted of a ride that is there, and a ride that is there
//! is not uploaded again.
//!
//! **Nothing there is replaced.** Before anything is set the activity is read. A value is
//! set only where there is none, or exactly what the app itself set before. Another one
//! stays, is noted ([`AnnotationStatus::Kept`]), and is looked at again when the rider
//! next says something of the ride. What he clears here is not cleared there: that would
//! be a replacement nobody asked for.
//!
//! The note is the activity's description, and goes only of a ride that the app uploaded
//! itself ([`description_of`]); of one that was only found there, how it felt and the
//! exertion alone.

use coach_core::model::{
    EntityLink, Id, PendingOperation, Ride, RideAnnotations, SyncOperation, SyncState, Told,
    ToldAnnotations,
};
use coach_store::{Reader, Writer};

use super::{SyncQueue, enqueue};
use crate::platform::{Annotations, PlatformError};

/// Where what the rider says of a ride stands on a platform, for the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnnotationStatus {
    /// There is nothing to say of it.
    Nothing,
    /// It is still to be sent.
    Waiting {
        /// Why it has not been done yet, if it was tried.
        problem: Option<String>,
    },
    /// It is there as it is here.
    Told(Annotations),
    /// The platform has something else, which stays. What it has, where it differs.
    Kept(Annotations),
    /// It was given up.
    Refused {
        /// Why.
        reason: String,
    },
}

impl AnnotationStatus {
    /// What a state means for a ride of which the rider says this.
    #[must_use]
    pub fn of(state: Option<&SyncState>, annotations: &RideAnnotations) -> Self {
        let Some(state) = state.filter(|state| state.remote_id.is_some()) else {
            return Self::Nothing;
        };
        let said = said_of(state, annotations);
        if said == Annotations::default() {
            return Self::Nothing;
        }
        if is_annotating(state) {
            return Self::Waiting {
                problem: state.last_error.clone(),
            };
        }
        let Some(told) = &state.told else {
            return Self::Nothing;
        };
        if let Some(reason) = &told.refused {
            return Self::Refused {
                reason: reason.clone(),
            };
        }
        let kept = Annotations {
            feel: kept_from(&told.feel, said.feel.as_ref()),
            exertion: kept_from(&told.exertion, said.exertion.as_ref()),
            description: kept_from(&told.note, said.description.as_ref()),
        };
        if kept != Annotations::default() {
            return Self::Kept(kept);
        }
        let there = Annotations {
            feel: said
                .feel
                .filter(|_| is_there(&told.feel, said.feel.as_ref())),
            exertion: said
                .exertion
                .filter(|_| is_there(&told.exertion, said.exertion.as_ref())),
            description: said
                .description
                .clone()
                .filter(|_| is_there(&told.note, said.description.as_ref())),
        };
        if there == Annotations::default() {
            Self::Nothing
        } else {
            Self::Told(there)
        }
    }
}

/// The whole text that goes to a ride there as its description, for the upload as for
/// what is said later. None if there is no note.
pub(super) fn description_of(annotations: &RideAnnotations) -> Option<String> {
    let note = annotations.note.trim();
    (!note.is_empty()).then(|| note.to_owned())
}

/// What the rider says of a ride, as far as it goes there. The note goes only to a ride
/// that the app sent.
pub(super) fn said_of(state: &SyncState, annotations: &RideAnnotations) -> Annotations {
    Annotations {
        feel: annotations.feel,
        exertion: annotations.rpe,
        description: description_of(annotations).filter(|_| state.last_sync.is_some()),
    }
}

/// Whether what waits is to say something of a ride.
pub(super) fn is_annotating(state: &SyncState) -> bool {
    let operation = state.pending.as_ref().map(|pending| pending.operation);
    operation == Some(SyncOperation::Annotate)
}

/// Whether there is something to do about what he says now.
fn is_news<T: PartialEq>(told: &Told<T>, said: Option<&T>) -> bool {
    said.is_some() && (said != told.settled.as_ref() || told.theirs.is_some())
}

fn has_news(told: &ToldAnnotations, said: &Annotations) -> bool {
    is_news(&told.feel, said.feel.as_ref())
        || is_news(&told.exertion, said.exertion.as_ref())
        || is_news(&told.note, said.description.as_ref())
}

fn is_there<T: PartialEq>(told: &Told<T>, said: Option<&T>) -> bool {
    said.is_some() && said == told.settled.as_ref() && told.theirs.is_none()
}

fn kept_from<T: PartialEq + Clone>(told: &Told<T>, said: Option<&T>) -> Option<T> {
    told.theirs
        .clone()
        .filter(|_| said == told.settled.as_ref())
}

/// Settles what he says against what is there; returns what is to be set.
fn plan<T: PartialEq + Clone>(told: &mut Told<T>, said: Option<T>, there: Option<T>) -> Option<T> {
    // Nothing is said: nothing is cleared there.
    let said = said?;
    if told.sending.is_some() && there == told.sending {
        told.sent.clone_from(&told.sending);
    }
    told.sending = None;
    if there.as_ref() == Some(&said) {
        (told.settled, told.theirs) = (Some(said), None);
        None
    } else if there.is_none() || there == told.sent {
        told.sending = Some(said.clone());
        Some(said)
    } else {
        (told.settled, told.theirs) = (Some(said), there);
        None
    }
}

/// What was to be set has been.
fn arrived<T: Clone>(told: &mut Told<T>) {
    if let Some(value) = told.sending.take() {
        told.sent = Some(value.clone());
        told.settled = Some(value);
        told.theirs = None;
    }
}

/// Notes the description that goes with the upload of a ride, before it is sent: what is
/// found there later is then known as the app's.
pub(super) fn describing(state: &mut SyncState, description: Option<&str>) {
    if let Some(description) = description {
        let told = state.told.get_or_insert_default();
        told.note.sending = Some(description.to_owned());
    }
}

/// The upload has been taken: its description is there. Of a file that was there already
/// that is not known, and it is looked at.
pub(super) fn described(state: &mut SyncState, was_known: bool) {
    if let Some(told) = &mut state.told
        && !was_known
    {
        arrived(&mut told.note);
    }
}

impl SyncQueue {
    /// Notes that what the rider now says of a ride is to be said there. Nothing is
    /// noted of a ride that is not there (it follows the ride when that is sent or
    /// found), where there is nothing new to say, or for a platform that cannot be told.
    /// True if something waits now.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_annotations(&self, ride: Id<Ride>) -> Result<bool, coach_store::Error> {
        self.store.write(|writer| {
            let entity = EntityLink::Ride(ride);
            let Some(record) = writer.sync_state(self.key(), entity)? else {
                return Ok(false);
            };
            let mut state = record.data;
            if !self.has_annotations_to_send(writer, &state)? {
                return Ok(false);
            }
            if let Some(told) = &mut state.told {
                told.refused = None;
            }
            enqueue(writer, state, SyncOperation::Annotate)?;
            Ok(true)
        })
    }

    fn has_annotations_to_send(
        &self,
        reader: &Reader<'_>,
        state: &SyncState,
    ) -> Result<bool, coach_store::Error> {
        let (EntityLink::Ride(id), Some(_), Some(_)) = (
            state.entity,
            &state.remote_id,
            self.target.annotation_target(),
        ) else {
            return Ok(false);
        };
        let told = state.told.clone().unwrap_or_default();
        let ride = reader.find(id)?;
        Ok(ride.is_some_and(|ride| has_news(&told, &said_of(state, &ride.data.annotations))))
    }

    /// Puts the operation into the state of a ride that has just come to be there, if
    /// there is something to say of it. The caller stores the state.
    pub(super) fn note_annotations(
        &self,
        writer: &Writer<'_>,
        state: &mut SyncState,
    ) -> Result<(), coach_store::Error> {
        if self.has_annotations_to_send(writer, state)? {
            if let Some(told) = &mut state.told {
                told.refused = None;
            }
            state.pending = Some(PendingOperation {
                operation: SyncOperation::Annotate,
                since: writer.now(),
                attempts: 0,
                not_before: None,
            });
        }
        Ok(())
    }

    /// Reads what is there, sets what may be set, and returns what is known then.
    pub(super) fn annotate(
        &self,
        state: &SyncState,
        remote_id: &str,
        said: &Annotations,
    ) -> Result<ToldAnnotations, PlatformError> {
        let mut told = state.told.clone().unwrap_or_default();
        let Some(target) = self.target.annotation_target() else {
            return Ok(told);
        };
        if !has_news(&told, said) {
            return Ok(told);
        }
        let there = target.annotations(remote_id)?;
        let send = Annotations {
            feel: plan(&mut told.feel, said.feel, there.feel),
            exertion: plan(&mut told.exertion, said.exertion, there.exertion),
            description: plan(
                &mut told.note,
                said.description.clone(),
                there.description.map(|text| shortened(&text)),
            ),
        };
        if send != Annotations::default() {
            // Before it is sent, see `Told::sending`.
            let noted = self.store.write(|writer| {
                if let Some(record) = writer.sync_state(self.key(), state.entity)? {
                    let mut state = record.data;
                    state.told = Some(told.clone());
                    writer.set_sync_state(state)?;
                }
                Ok(())
            });
            noted.map_err(|error: coach_store::Error| {
                PlatformError::NotUnderstood(error.to_string())
            })?;
            target.annotate(remote_id, &send)?;
            arrived(&mut told.feel);
            arrived(&mut told.exertion);
            arrived(&mut told.note);
        }
        Ok(told)
    }
}

/// Whether what is said now differs from what was taken to be sent, and is news.
pub(super) fn has_news_since(
    told: &ToldAnnotations,
    sent: &Annotations,
    now: &Annotations,
) -> bool {
    now != sent && has_news(told, now)
}

/// A text from there, as long as a note here may be: longer, it is not ours anyway.
fn shortened(text: &str) -> String {
    text.chars().take(NOTE_KEPT).collect()
}

/// The longest note that can be stored.
const NOTE_KEPT: usize = 20_000;
