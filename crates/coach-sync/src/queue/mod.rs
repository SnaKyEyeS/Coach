//! What is still to be sent, and sending it.
//!
//! The queue is no list of its own: it is the pending operation in the
//! [`SyncState`] of each thing, in the store. So it survives a restart, and there is
//! never more than one operation for a thing: sending it twice before the first has
//! left is sending it once, with what it is by then.
//!
//! # What happens to an operation
//!
//! | The platform | The operation |
//! |---|---|
//! | did it | is gone; the state says when |
//! | cannot be reached | waits for the next [`run`](SyncQueue::run); this one ends |
//! | does not accept the credentials | the same; the rider must act |
//! | was asked too much | waits as long as it says, or a quarter of an hour; the run ends |
//! | has a fault, gave no answer, or one that is not understood | waits, twice as long each time, from one minute to six hours; after twelve attempts it is given up |
//! | refuses | is given up at once, with the reason; the others go on |
//!
//! What was given up is sent again when it is asked for again.
//!
//! # Never twice
//!
//! The attempt is noted before anything is sent. If then the answer is lost, or the
//! app with it, the next attempt knows that the thing may be there and has the
//! platform look for it by the app's identifier
//! ([`SessionUpload::may_exist`]). A ride's file is known again by the platform itself,
//! and one that was sent is not sent again.
//!
//! # Both sides
//!
//! See [`reconcile`](SyncQueue::reconcile).

mod content;
mod reconcile;

use std::fs;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use coach_core::model::{
    EntityLink, Id, PendingOperation, PlannedSession, Record, Ride, SessionStatus, SyncOperation,
    SyncState,
};
use coach_record::store::{RideDir, Upload};
use coach_store::imports::ORIGINAL_FILE;
use coach_store::{Reader, Store, Writer};
use jiff::Timestamp;
use jiff::civil::Date;

use crate::platform::{
    PlatformError, RemoteSession, RideUpload, SentRide, SessionRef, SessionUpload, SyncTarget,
};
use content::{Agreed, hash_of};

pub use reconcile::{Difference, ReconcileError};

/// Attempts after which an operation is given up.
const MOST_ATTEMPTS: u32 = 12;
/// Failures in a row after which a run ends: the server is down.
const MOST_FAILURES: u32 = 3;
const FIRST_WAIT: Duration = Duration::from_secs(60);
const LONGEST_WAIT: Duration = Duration::from_secs(6 * 3600);
/// After too many requests, if the server does not say.
const RATE_LIMIT_WAIT: Duration = Duration::from_secs(15 * 60);

/// Where a thing stands on a platform, for the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStatus {
    /// It is not there and not meant to be.
    NotSent,
    /// It is there as it is here.
    Done {
        /// Since when.
        at: Timestamp,
    },
    /// Something is still to be done.
    Waiting {
        /// What.
        operation: SyncOperation,
        /// Since when.
        since: Timestamp,
        /// When it is tried again; `None`: as soon as possible.
        next_attempt: Option<Timestamp>,
        /// Why it has not been done yet, if it was tried.
        problem: Option<String>,
    },
    /// It was given up.
    Refused {
        /// Why.
        reason: String,
    },
}

impl SyncStatus {
    /// What a state means.
    #[must_use]
    pub fn of(state: Option<&SyncState>) -> Self {
        let Some(state) = state else {
            return Self::NotSent;
        };
        match (&state.pending, &state.last_error, state.last_sync) {
            (Some(pending), problem, _) => Self::Waiting {
                operation: pending.operation,
                since: pending.since,
                next_attempt: pending.not_before,
                problem: problem.clone(),
            },
            (None, Some(reason), _) => Self::Refused {
                reason: reason.clone(),
            },
            (None, None, Some(at)) => Self::Done { at },
            (None, None, None) => Self::NotSent,
        }
    }
}

/// Why a run ended with things still waiting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Halt {
    /// There is no connection.
    Offline,
    /// The credentials are not accepted: the rider must act.
    Unauthorised,
    /// Too many requests.
    RateLimited,
    /// Several failures in a row.
    ServerDown,
}

/// What a run has done.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunReport {
    /// Things now as they should be there.
    pub done: usize,
    /// Things given up, with the reason in their state.
    pub refused: usize,
    /// Sessions left alone, because they are different there: to be compared and put to
    /// the rider.
    pub held: usize,
    /// Things that failed and wait.
    pub failed: usize,
    /// Why it ended early.
    pub halt: Option<Halt>,
    /// When the next run is worth its while; `None` if nothing waits for a time.
    /// After [`Halt::Offline`], when there is a connection again.
    pub next: Option<Timestamp>,
}

/// The things that go to one platform. Cheap to clone. Make one for each platform and
/// clone that: runs of the same queue wait for each other, so that nothing is sent by
/// two at once.
#[derive(Clone)]
pub struct SyncQueue {
    store: Store,
    target: Arc<dyn SyncTarget>,
    /// See [`SyncQueue::key`].
    key: Arc<str>,
    running: Arc<Mutex<()>>,
}

impl std::fmt::Debug for SyncQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncQueue")
            .field("target", &self.key)
            .finish_non_exhaustive()
    }
}

/// An operation with everything that is needed to carry it out.
struct Job {
    state: SyncState,
    task: Task,
}

enum Task {
    Ride {
        name: String,
        note: String,
        dir: RideDir,
        session: Option<String>,
    },
    Session {
        session: PlannedSession,
        may_exist: bool,
    },
    Delete,
    /// There is nothing to be sent.
    Nothing,
}

enum Sent {
    Ride(SentRide),
    Session(Box<Agreed>, RemoteSession),
    Deleted,
    /// It is different there, and nothing was done.
    Held,
}

impl SyncQueue {
    /// The queue of `target`.
    #[must_use]
    pub fn new(store: Store, target: Arc<dyn SyncTarget>) -> Self {
        let key = match target.account() {
            Some(account) => format!("{}/{account}", target.name()),
            None => target.name().to_owned(),
        };
        Self {
            store,
            target,
            key: key.into(),
            running: Arc::default(),
        }
    }

    /// What its states are stored under ([`SyncState::target`]): the platform, and the
    /// account if it has several. So everything that waits, and every identifier the
    /// platform gave, belongs to the account it was for: with another one connected it
    /// is not seen and not sent, and it is still there when the first comes back.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Where something stands.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn status(&self, entity: EntityLink) -> Result<SyncStatus, coach_store::Error> {
        let state = self.store.read(|r| r.sync_state(self.key(), entity))?;
        Ok(SyncStatus::of(state.map(|record| record.data).as_ref()))
    }

    /// Notes that a ride is to be sent. One that is there already is not sent again.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_ride(&self, ride: Id<Ride>) -> Result<(), coach_store::Error> {
        self.store.write(|writer| {
            let dir = self.store.ride_dir(&writer.get(ride)?.data);
            let mut state = self.state(writer, EntityLink::Ride(ride))?;
            if state.last_sync.is_some() {
                return Ok(());
            }
            // Known from the ride's own files, if the database was made anew.
            if let Some(upload) = dir.state().uploads.remove(self.key()) {
                state.remote_id = upload.remote_id;
                state.last_sync = Some(upload.at);
                state.pending = None;
                state.last_error = None;
                writer.set_sync_state(state)?;
                return Ok(());
            }
            enqueue(writer, state, SyncOperation::Push)
        })
    }

    /// Notes that a ride came from the platform, where it is called so: it need not be
    /// sent there.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn came_from_there(
        &self,
        ride: Id<Ride>,
        remote_id: &str,
    ) -> Result<(), coach_store::Error> {
        self.store.write(|writer| {
            writer.get(ride)?;
            let mut state = self.state(writer, EntityLink::Ride(ride))?;
            state.remote_id = Some(remote_id.to_owned());
            state.last_sync = Some(writer.now());
            state.pending = None;
            state.last_error = None;
            writer.set_sync_state(state)?;
            Ok(())
        })
    }

    /// Notes that a planned session is to be sent, or sent as it is now. One that is
    /// different there is left alone: see [`keep_ours`](Self::keep_ours).
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_session(&self, session: Id<PlannedSession>) -> Result<(), coach_store::Error> {
        self.store.write(|writer| {
            writer.get(session)?;
            let state = self.state(writer, EntityLink::Session(session))?;
            enqueue(writer, state, SyncOperation::Push)
        })
    }

    /// Notes that something is not to be there. A session is deleted there, a ride is
    /// only not sent any more: what the rider has published he takes back himself.
    /// For a session that was deleted here, only when the rider wants that: see
    /// [`Difference::DeletedHere`].
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn withdraw(&self, entity: EntityLink) -> Result<(), coach_store::Error> {
        self.store.write(|writer| {
            let Some(record) = writer.sync_state(self.key(), entity)? else {
                return Ok(());
            };
            let mut state = record.data;
            let was_tried = state.pending.as_ref().is_some_and(|p| p.attempts > 0);
            let is_there = state.remote_id.is_some() || was_tried;
            if matches!(entity, EntityLink::Session(_)) && is_there {
                return enqueue(writer, state, SyncOperation::Remove);
            }
            if state.last_sync.is_none() {
                return writer.delete(record.id);
            }
            state.pending = None;
            state.last_error = None;
            writer.set_sync_state(state)?;
            Ok(())
        })
    }

    /// Notes everything that has to be sent for the calendar there to be as it is here,
    /// from one day to another: sessions that are new or have changed. Sessions done or
    /// skipped stay there as they are, and so do those that were deleted here. Returns
    /// how many were noted.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_calendar(&self, first: Date, last: Date) -> Result<usize, coach_store::Error> {
        self.send_calendar_but(first, last, &[])
    }

    /// As [`send_calendar`](Self::send_calendar), without the sessions that are
    /// different there: what waits of those is held back, too, until the rider has
    /// decided.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_calendar_but(
        &self,
        first: Date,
        last: Date,
        differences: &[Difference],
    ) -> Result<usize, coach_store::Error> {
        let is_held = |id| differences.iter().any(|d| d.session() == id);
        self.store.write(|writer| {
            let mut count = 0;
            for session in writer.sessions_between(first, last)? {
                if session.data.status != SessionStatus::Planned {
                    continue;
                }
                let mut state = self.state(writer, EntityLink::Session(session.id))?;
                if is_held(session.id) {
                    if state.pending.take().is_some() {
                        state.last_error = None;
                        writer.set_sync_state(state)?;
                    }
                    continue;
                }
                // What was refused is not tried again until it changes: its hash is
                // kept for that.
                let known = state
                    .content_hash
                    .as_deref()
                    .and_then(|hash| hash.split('.').next());
                if state.pending.is_none() && known != Some(&hash_of(&session.data)) {
                    enqueue(writer, state, SyncOperation::Push)?;
                    count += 1;
                }
            }
            Ok(count)
        })
    }

    /// Whether anything of the calendar waits.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn has_waiting_sessions(&self) -> Result<bool, coach_store::Error> {
        let waiting = self.store.read(|r| r.sync_waiting(self.key()))?;
        let is_session =
            |state: &Record<SyncState>| matches!(state.data.entity, EntityLink::Session(_));
        Ok(waiting.iter().any(is_session))
    }

    fn state(
        &self,
        reader: &Reader<'_>,
        entity: EntityLink,
    ) -> Result<SyncState, coach_store::Error> {
        let known = reader.sync_state(self.key(), entity)?;
        Ok(known.map_or_else(
            || SyncState {
                target: self.key().to_owned(),
                entity,
                remote_id: None,
                content_hash: None,
                last_sync: None,
                pending: None,
                last_error: None,
            },
            |record| record.data,
        ))
    }

    /// Carries out what waits and is due, longest waiting first. Blocks while it talks
    /// to the platform; the store is free meanwhile.
    ///
    /// # Errors
    /// [`coach_store::Error`]. What the platform says is no error of the run, but in the
    /// report and in the states.
    pub fn run(&self) -> Result<RunReport, coach_store::Error> {
        self.run_only(|_| true)
    }

    /// As [`run`](Self::run), but only for the things that are wanted; the others go on
    /// waiting. It is asked again before each, so that a rider who changes his mind, or
    /// his account, stops what is under way.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn run_only(
        &self,
        is_wanted: impl Fn(EntityLink) -> bool,
    ) -> Result<RunReport, coach_store::Error> {
        let _running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let mut report = RunReport::default();
        let mut failures = 0;
        let waiting = || -> Result<Vec<Record<SyncState>>, coach_store::Error> {
            let mut waiting = self.store.read(|r| r.sync_waiting(self.key()))?;
            waiting.retain(|state| is_wanted(state.data.entity));
            Ok(waiting)
        };
        for waiting in waiting()? {
            if !is_wanted(waiting.data.entity) {
                continue;
            }
            let Some(job) = self.begin(&waiting)? else {
                continue;
            };
            let result = self.carry_out(&job);
            let halt = match &result {
                Ok(_) => {
                    failures = 0;
                    None
                }
                Err(PlatformError::Offline(_)) => Some(Halt::Offline),
                Err(PlatformError::Unauthorised) => Some(Halt::Unauthorised),
                Err(PlatformError::RateLimited { .. }) => Some(Halt::RateLimited),
                Err(error) if is_passing(error) => {
                    failures += 1;
                    (failures >= MOST_FAILURES).then_some(Halt::ServerDown)
                }
                // A refusal is an answer: the server is well.
                Err(_) => {
                    failures = 0;
                    None
                }
            };
            match self.finish(&job, result)? {
                Outcome::Done => report.done += 1,
                Outcome::Refused => report.refused += 1,
                Outcome::Held => report.held += 1,
                Outcome::Failed => report.failed += 1,
            }
            if halt.is_some() {
                report.halt = halt;
                break;
            }
        }
        report.next = waiting()?
            .iter()
            .filter_map(|state| state.data.pending.as_ref()?.not_before)
            .min();
        Ok(report)
    }

    /// Notes the attempt and gathers what is to be sent; `None` if it is not due, or
    /// not wanted any more.
    fn begin(&self, waiting: &Record<SyncState>) -> Result<Option<Job>, coach_store::Error> {
        self.store.write(|writer| {
            let Some(record) = writer.find(waiting.id)? else {
                return Ok(None);
            };
            let mut state = record.data;
            let now = writer.now();
            let Some(pending) = &mut state.pending else {
                return Ok(None);
            };
            if pending.not_before.is_some_and(|time| time > now) {
                return Ok(None);
            }
            // A session deleted here since: whether it is to go there, too, is the
            // rider's to say.
            if pending.operation == SyncOperation::Push
                && matches!(state.entity, EntityLink::Session(_))
                && !writer.exists(&state.entity)?
            {
                if pending.attempts == 0 && state.remote_id.is_none() {
                    writer.delete(record.id)?;
                } else {
                    state.pending = None;
                    writer.set_sync_state(state)?;
                }
                return Ok(None);
            }
            let may_exist = pending.attempts > 0;
            let operation = pending.operation;
            pending.attempts += 1;
            pending.not_before = None;
            let task = self.task(writer, &state, operation, may_exist)?;
            let state = writer.set_sync_state(state)?.data;
            Ok(Some(Job { state, task }))
        })
    }

    fn task(
        &self,
        reader: &Reader<'_>,
        state: &SyncState,
        operation: SyncOperation,
        may_exist: bool,
    ) -> Result<Task, coach_store::Error> {
        Ok(match (state.entity, operation) {
            (EntityLink::Session(_), SyncOperation::Remove) => Task::Delete,
            (EntityLink::Session(id), SyncOperation::Push) => match reader.find(id)? {
                Some(record) => Task::Session {
                    session: record.data,
                    may_exist,
                },
                None => Task::Nothing,
            },
            (EntityLink::Ride(id), SyncOperation::Push) => match reader.find(id)? {
                Some(ride) => {
                    let session = reader.session_of_ride(id)?;
                    let session = match session {
                        Some(session) => {
                            let link = EntityLink::Session(session.id);
                            reader.sync_state(self.key(), link)?
                        }
                        None => None,
                    };
                    Task::Ride {
                        name: ride.data.title().to_owned(),
                        note: ride.data.annotations.note.clone(),
                        dir: self.store.ride_dir(&ride.data),
                        session: session.and_then(|state| state.data.remote_id),
                    }
                }
                None => Task::Nothing,
            },
            _ => Task::Nothing,
        })
    }

    fn carry_out(&self, job: &Job) -> Result<Sent, PlatformError> {
        let external_id = external_id(job.state.entity);
        let id = job.state.remote_id.as_deref();
        match &job.task {
            Task::Ride {
                name,
                note,
                dir,
                session,
            } => {
                let file = ride_file(dir)
                    .ok_or_else(|| PlatformError::Refused("the ride has no FIT file".to_owned()))?;
                let ride = RideUpload {
                    external_id: &external_id,
                    name,
                    description: note,
                    file: &file,
                    session: session.as_deref(),
                };
                self.target.push_ride(&ride).map(Sent::Ride)
            }
            Task::Session { session, may_exist } => {
                if self.is_different_there(&job.state, Some(session))? {
                    return Ok(Sent::Held);
                }
                let remote = self.target.upsert_session(&SessionUpload {
                    external_id: &external_id,
                    id,
                    may_exist: *may_exist,
                    session,
                })?;
                Ok(Sent::Session(
                    Box::new(Agreed::new(session, &remote)),
                    remote,
                ))
            }
            Task::Delete => {
                if self.is_different_there(&job.state, None)? {
                    return Ok(Sent::Held);
                }
                let session = SessionRef {
                    external_id: &external_id,
                    id,
                };
                self.target.delete_session(&session).map(|()| Sent::Deleted)
            }
            Task::Nothing => Ok(Sent::Deleted),
        }
    }

    /// Notes what came of it. The thing may have changed, or been withdrawn, while it was
    /// under way: then something is still to be done.
    fn finish(
        &self,
        job: &Job,
        result: Result<Sent, PlatformError>,
    ) -> Result<Outcome, coach_store::Error> {
        if let (Ok(Sent::Ride(sent)), Task::Ride { dir, .. }) = (&result, &job.task) {
            // For the day the database is lost. The state in the store is what counts.
            let upload = Upload {
                at: self.store.write(|writer| Ok(writer.now()))?,
                remote_id: sent.id.clone(),
            };
            let _ = dir.mark_uploaded(self.key(), upload);
        }
        self.store.write(|writer| {
            let Some(record) = writer.sync_state(self.key(), job.state.entity)? else {
                return Ok(Outcome::Done);
            };
            let mut state = record.data;
            let now = writer.now();
            let sent_operation = job.state.pending.as_ref().map(|pending| pending.operation);
            let is_changed_mind = state.pending.as_ref().map(|p| p.operation) != sent_operation;
            let outcome = match result {
                Ok(Sent::Held) => {
                    if !is_changed_mind {
                        state.pending = None;
                    }
                    Outcome::Held
                }
                Ok(Sent::Deleted) => {
                    if !is_changed_mind {
                        writer.delete(record.id)?;
                        return Ok(Outcome::Done);
                    }
                    // Wanted again meanwhile: from the beginning.
                    state.remote_id = None;
                    state.content_hash = None;
                    state.last_sync = None;
                    Outcome::Done
                }
                Ok(Sent::Ride(sent)) => {
                    state.remote_id = sent.id;
                    state.last_sync = Some(now);
                    state.pending = None;
                    Outcome::Done
                }
                Ok(Sent::Session(agreed, remote)) => {
                    let EntityLink::Session(id) = state.entity else {
                        return Ok(Outcome::Done);
                    };
                    let current = writer.find(id)?.map(|session| hash_of(&session.data));
                    if !is_changed_mind && current.as_ref() == Some(&agreed.ours) {
                        state.pending = None;
                    }
                    state.remote_id = Some(remote.id);
                    state.content_hash = Some(agreed.to_string());
                    state.last_sync = Some(now);
                    Outcome::Done
                }
                Err(error) => {
                    let outcome = fail(&mut state, &error, now);
                    if let (Outcome::Refused, Task::Session { session, .. }) = (outcome, &job.task)
                    {
                        // See `send_calendar`. What is known of theirs stays known.
                        let ours = hash_of(session);
                        let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
                        state.content_hash = Some(match agreed {
                            Some(agreed) => agreed.with_ours(ours).to_string(),
                            None => ours,
                        });
                    }
                    writer.set_sync_state(state)?;
                    return Ok(outcome);
                }
            };
            state.last_error = None;
            if let Some(pending) = &mut state.pending {
                pending.attempts = 0;
            }
            writer.set_sync_state(state)?;
            Ok(outcome)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Done,
    Held,
    Refused,
    Failed,
}

/// Whether trying again later makes sense.
fn is_passing(error: &PlatformError) -> bool {
    match error {
        PlatformError::Offline(_)
        | PlatformError::NoAnswer(_)
        | PlatformError::Unauthorised
        | PlatformError::RateLimited { .. }
        | PlatformError::ServerFault(_)
        | PlatformError::NotUnderstood(_) => true,
        PlatformError::NotFound | PlatformError::Refused(_) | PlatformError::NotSupported(_) => {
            false
        }
    }
}

fn fail(state: &mut SyncState, error: &PlatformError, now: Timestamp) -> Outcome {
    state.last_error = Some(error.to_string());
    let Some(pending) = &mut state.pending else {
        return Outcome::Failed;
    };
    if !is_passing(error) {
        state.pending = None;
        return Outcome::Refused;
    }
    let wait = match error {
        // Nothing was sent, so it does not count and cannot be there.
        PlatformError::Offline(_) | PlatformError::Unauthorised => {
            pending.attempts = pending.attempts.saturating_sub(1);
            return Outcome::Failed;
        }
        PlatformError::RateLimited { retry_after } => {
            pending.attempts = pending.attempts.saturating_sub(1);
            retry_after.unwrap_or(RATE_LIMIT_WAIT).min(LONGEST_WAIT)
        }
        _ if pending.attempts >= MOST_ATTEMPTS => {
            state.last_error = Some(format!("given up after {MOST_ATTEMPTS} attempts: {error}"));
            state.pending = None;
            return Outcome::Refused;
        }
        _ => FIRST_WAIT
            .saturating_mul(2_u32.saturating_pow(pending.attempts.saturating_sub(1)))
            .min(LONGEST_WAIT),
    };
    pending.not_before = now.checked_add(wait).ok();
    Outcome::Failed
}

/// Puts an operation in place of the one that waits, if any. It keeps its place in the
/// queue, and what is known of earlier attempts.
fn enqueue(
    writer: &mut Writer<'_>,
    mut state: SyncState,
    operation: SyncOperation,
) -> Result<(), coach_store::Error> {
    let old = state.pending.take();
    state.pending = Some(PendingOperation {
        operation,
        since: old.as_ref().map_or(writer.now(), |pending| pending.since),
        attempts: old.map_or(0, |pending| pending.attempts),
        not_before: None,
    });
    state.last_error = None;
    writer.set_sync_state(state)?;
    Ok(())
}

/// What the app calls a thing towards platforms.
fn external_id(entity: EntityLink) -> String {
    match entity {
        EntityLink::Session(id) => format!("coach-session-{id}"),
        EntityLink::Ride(id) => format!("coach-ride-{id}"),
        EntityLink::Workout(id) => format!("coach-workout-{id}"),
        EntityLink::Plan(id) => format!("coach-plan-{id}"),
        EntityLink::Course(id) => format!("coach-course-{id}"),
        EntityLink::Proposal(id) => format!("coach-proposal-{id}"),
        EntityLink::Conversation(id) => format!("coach-conversation-{id}"),
    }
}

/// The file to send: of an imported ride what was imported.
fn ride_file(dir: &RideDir) -> Option<Vec<u8>> {
    fs::read(dir.path().join(ORIGINAL_FILE))
        .or_else(|_| fs::read(dir.fit_path()))
        .ok()
}
