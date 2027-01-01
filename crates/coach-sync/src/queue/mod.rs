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
//! If this computer cannot read what is to be sent, the store or a ride's file, that is no
//! attempt, and it is tried again a minute later. Only a ride whose file does not exist is
//! given up.
//!
//! What was given up is sent again when it is asked for again.
//!
//! # Never twice
//!
//! The attempt is noted before anything is sent. If then the answer is lost, or the
//! app with it, the next attempt looks for the thing by the app's identifier. One that was
//! sent is not sent again. A ride may also have come there another way, so it is looked for by
//! its time as well, right before it is sent: see `rides`. If the platform does not list it
//! yet, it still knows the same file again by itself.
//!
//! # What the rider says of a ride
//!
//! It follows the ride as an operation of its own: see `annotations`.
//!
//! # Both sides
//!
//! See [`reconcile`](SyncQueue::reconcile).

mod annotations;
mod content;
pub mod external_id;
mod reconcile;
mod rides;

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use coach_core::ftp_test::FtpProtocol;
use coach_core::model::settings::FTP_TEST;
use coach_core::model::{
    EntityLink, Id, PendingOperation, PlannedSession, ProblemKind, Record, Ride, SessionStatus,
    SyncOperation, SyncProblem, SyncState, ToldAnnotations,
};
use coach_record::store::{RideDir, Upload};
use coach_store::imports::{ImportNote, ORIGINAL_FILE, name_in_session};
use coach_store::{Reader, Store, Writer};
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};

use crate::platform::{
    Annotations, PlatformError, Pushed, RemoteSession, RideUpload, SentRide, SessionRef,
    SessionUpload, SyncTarget,
};
use annotations::{described, describing, description_of, has_news_since, is_annotating, said_of};
use content::{Agreed, hash_of};

pub use annotations::AnnotationStatus;
pub use reconcile::{Difference, ReconcileError};
use rides::{Found, is_found};
pub use rides::{RideSpan, is_one_ride};

/// What is sent of a ride, for a platform that is to get something else than the ride's own
/// file, name and note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Composed {
    /// The app's identifier, as this platform is told it.
    pub external_id: String,
    /// Its name.
    pub name: String,
    /// What to say about it; may be empty.
    pub description: String,
    /// The FIT file.
    pub file: Vec<u8>,
    /// It was ridden in a virtual world.
    pub is_virtual: bool,
}

/// Puts together what is sent of a ride. It is asked right before the ride is sent, with
/// nothing locked.
pub trait Composer: Send + Sync {
    /// # Errors
    /// Why it cannot be sent.
    fn compose(&self, ride: Id<Ride>) -> Result<Composed, ComposeError>;
}

/// Why a ride cannot be put together to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposeError {
    /// It never will be: why, for the rider.
    Cannot(String),
    /// This computer's own data cannot be read for now: it is tried again. What lies under
    /// it, for a developer.
    Local(String),
}

/// The longest a ride that a platform is still working on is left before it is asked
/// about again.
const LONGEST_UNDERWAY_WAIT: Duration = Duration::from_secs(3600);
/// A file that a platform has been at work on for this long is given up, with
/// [`UNFINISHED`]. Asked for again, the same upload is asked about.
const LONGEST_UNDERWAY: Duration = Duration::from_secs(24 * 3600);
/// After a platform that takes nothing for now.
const SUSPENDED_WAIT: Duration = Duration::from_secs(3600);
/// Attempts after which an operation is given up.
const MOST_ATTEMPTS: u32 = 12;
/// Failures in a row after which a run ends: the server is down.
const MOST_FAILURES: u32 = 3;
const FIRST_WAIT: Duration = Duration::from_secs(60);
const LONGEST_WAIT: Duration = Duration::from_secs(6 * 3600);
/// After too many requests, if the server does not say.
const RATE_LIMIT_WAIT: Duration = Duration::from_secs(15 * 60);
/// Days between which every entry of a calendar lies.
const ALWAYS: (Date, Date) = (date(2000, 1, 1), date(2100, 1, 1));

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
    /// It is there, and the app has not sent it.
    Found,
    /// Something is still to be done.
    Waiting {
        /// What.
        operation: SyncOperation,
        /// Since when.
        since: Timestamp,
        /// When it is tried again; `None`: as soon as possible.
        next_attempt: Option<Timestamp>,
        /// Why it has not been done yet, if it was tried.
        problem: Option<SyncProblem>,
    },
    /// It was given up.
    Refused {
        /// Why.
        reason: SyncProblem,
    },
}

impl SyncStatus {
    /// What a state means.
    #[must_use]
    pub fn of(state: Option<&SyncState>) -> Self {
        let Some(state) = state else {
            return Self::NotSent;
        };
        // What is to be said of a ride does not move it: see `AnnotationStatus`.
        if is_annotating(state) {
            return match state.last_sync {
                Some(at) => Self::Done { at },
                None => Self::Found,
            };
        }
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
            (None, None, None) if is_found(state) => Self::Found,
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
    /// The platform takes nothing from the account for now.
    Suspended,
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
    /// Rides that are there, of which this could not be noted in their own files: what
    /// lies under it, for a log. It matters only if the database is lost.
    pub unnoted: Vec<String>,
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
    /// Where the rider is: platforms give the time of a ride by the clock on the wall.
    zone: TimeZone,
    running: Arc<Mutex<()>>,
    /// See [`SyncQueue::hindrance`].
    hindrance: Arc<Mutex<Option<SyncProblem>>>,
    /// The sessions whose entry the last comparison saw on a day from its first one on.
    ahead: Arc<Mutex<HashSet<Id<PlannedSession>>>>,
    composer: Option<Arc<dyn Composer>>,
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
        note: Option<String>,
        dir: RideDir,
        session: Option<String>,
        date: Date,
    },
    Session {
        session: PlannedSession,
    },
    Delete,
    /// What the rider says of a ride that is there.
    Annotate {
        remote_id: String,
        said: Annotations,
    },
    /// A ride the platform is still working on.
    Underway {
        upload: String,
        dir: RideDir,
    },
    /// There is nothing to be sent.
    Nothing,
}

/// Why a thing was not sent.
enum SendError {
    /// What the platform said, or did not.
    Platform(PlatformError),
    /// This computer's own data could not be read or written: nothing was asked of the
    /// platform that counts, and it is tried again.
    Local(String),
    /// There is nothing to hand over, and there never will be: why, for the rider. The
    /// platform is not asked.
    Unsendable(String),
}

impl From<PlatformError> for SendError {
    fn from(error: PlatformError) -> Self {
        Self::Platform(error)
    }
}

impl From<coach_store::Error> for SendError {
    fn from(error: coach_store::Error) -> Self {
        Self::Local(error.to_string())
    }
}

enum Sent {
    Ride(SentRide),
    /// The platform has the file and is at work on it.
    Underway(String),
    /// It was there already, and nothing was sent.
    Found(Found),
    /// The rider has thought better of it before it was sent.
    Unwanted,
    /// What is now known of what the platform was told of a ride.
    Annotated(ToldAnnotations),
    Session(Box<Agreed>, RemoteSession),
    Deleted,
    /// It is different there, and nothing was done. What it is called there.
    Held(Option<String>),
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
            zone: TimeZone::system(),
            running: Arc::default(),
            hindrance: Arc::default(),
            ahead: Arc::default(),
            composer: None,
        }
    }

    /// The same, which sends what `composer` puts together of a ride.
    #[must_use]
    pub fn composing(self, composer: Arc<dyn Composer>) -> Self {
        Self {
            composer: Some(composer),
            ..self
        }
    }

    /// The same for a rider who is somewhere else than this computer thinks.
    #[must_use]
    pub fn in_zone(self, zone: TimeZone) -> Self {
        Self { zone, ..self }
    }

    /// What its states are stored under ([`SyncState::target`]): the platform, and the
    /// account if it has several. So everything that waits, and every identifier the
    /// platform gave, belongs to the account it was for: with another one connected it
    /// is not seen and not sent, and it is still there when the first comes back.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Why nothing goes to the platform for now: what ended a run, which holds for everything
    /// that waits, also for what was not tried any more. None once the platform has answered
    /// again. A fact of the platform, which no state of a thing has; it is not stored.
    #[must_use]
    pub fn hindrance(&self) -> Option<SyncProblem> {
        let hindrance = self.hindrance.lock();
        hindrance.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Notes that something asked of the platform met this, which holds for all that waits.
    pub fn met(&self, error: &PlatformError) {
        self.set_hindrance(Some(error.into()));
    }

    /// Notes that the platform has answered as it should, or has said no to something: it
    /// is well.
    pub fn answered(&self) {
        self.set_hindrance(None);
    }

    fn set_hindrance(&self, now: Option<SyncProblem>) {
        let hindrance = self.hindrance.lock();
        *hindrance.unwrap_or_else(PoisonError::into_inner) = now;
    }

    /// Where something stands.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn status(&self, entity: EntityLink) -> Result<SyncStatus, coach_store::Error> {
        let state = self.store.read(|r| r.sync_state(self.key(), entity))?;
        Ok(SyncStatus::of(state.map(|record| record.data).as_ref()))
    }

    /// Whether a ride was imported from this very platform: it is there already, and never
    /// goes back.
    #[must_use]
    pub fn is_from_there(&self, dir: &RideDir) -> bool {
        ImportNote::of(dir).is_some_and(|note| note.is_from(self.target.name()))
    }

    /// Notes that a ride is to be sent. One that is there already is not sent again. False if
    /// it came from there: then nothing is noted.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_ride(&self, ride: Id<Ride>) -> Result<bool, coach_store::Error> {
        self.store.write(|writer| {
            let dir = self.store.ride_dir(&writer.get(ride)?.data);
            if self.is_from_there(&dir) {
                return Ok(false);
            }
            let mut state = self.state(writer, EntityLink::Ride(ride))?;
            if state.last_sync.is_some() || is_found(&state) {
                return Ok(true);
            }
            // Known from the ride's own files, if the database was made anew.
            if let Some(upload) = dir.state().uploads.remove(self.key()) {
                state.remote_id = upload.remote_id;
                state.last_sync = Some(upload.at);
                state.pending = None;
                state.upload = None;
                state.last_error = None;
                self.note_annotations(writer, &mut state)?;
                writer.set_sync_state(state)?;
                return Ok(true);
            }
            enqueue(writer, state, SyncOperation::Push)?;
            Ok(true)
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
            // One that is there under another name keeps it: this is a second copy.
            if state.last_sync.is_some() || is_found(&state) {
                return Ok(());
            }
            let found = Found {
                remote_id: remote_id.to_owned(),
                is_named: false,
            };
            self.is_there(writer, &mut state, found, false);
            self.note_annotations(writer, &mut state)?;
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

    /// Notes that something is not to be there. A session that was deleted here is deleted
    /// there (one that is back before that was done stays), a ride is only not sent any
    /// more: what the rider has published he takes back himself.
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
            if state.last_sync.is_none() && !is_found(&state) {
                return writer.delete(record.id);
            }
            state.pending = None;
            state.last_error = None;
            writer.set_sync_state(state)?;
            Ok(())
        })
    }

    /// Notes everything that has to be sent for the calendar there to be as it is here,
    /// from one day to another: sessions that are new or have changed, those that a
    /// comparison found moved to before these days (see [`compare`](Self::compare)), and
    /// those that were deleted here, on whatever day. Sessions done or skipped stay there as they are.
    /// Returns how many were noted.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_calendar(&self, first: Date, last: Date) -> Result<usize, coach_store::Error> {
        self.note_calendar(first, last, &[], false, |_| {})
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
        self.send_calendar_telling(first, last, differences, |_| {})
    }

    /// As [`send_calendar_but`](Self::send_calendar_but), for a comparison whose
    /// differences the rider is to see.
    ///
    /// They were found before the platform had answered, and he may have spoken since.
    /// So only what [is still asked](Self::still_asked) with what is known now holds
    /// anything back, and `tell` is given just that. It is called while the store is
    /// being written: a word of his falls before, and is known, or after `tell` has
    /// returned. It must not use the store.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn send_calendar_telling(
        &self,
        first: Date,
        last: Date,
        differences: &[Difference],
        tell: impl FnOnce(Vec<Difference>),
    ) -> Result<usize, coach_store::Error> {
        self.note_calendar(first, last, differences, true, tell)
    }

    /// Without a comparison (`is_compared` false) whatever was deleted here is noted.
    fn note_calendar(
        &self,
        first: Date,
        last: Date,
        differences: &[Difference],
        is_compared: bool,
        tell: impl FnOnce(Vec<Difference>),
    ) -> Result<usize, coach_store::Error> {
        self.store.write(|writer| {
            for record in writer.sync_waiting(self.key())? {
                if is_back(writer, &record.data)? {
                    drop_removal(writer, record.data)?;
                }
            }
            let mut asked = Vec::new();
            for found in differences {
                match self.still_asked(writer, found)? {
                    Some(now) => asked.push(now),
                    // Gone there, and deleted here since: there is nothing left to do.
                    None => {
                        let link = EntityLink::Session(found.session());
                        let is_to_forget = match found {
                            Difference::DeletedThere { .. } => true,
                            // The rider may have asked, meanwhile, for it to be deleted.
                            Difference::Over { .. } => {
                                let state = writer.sync_state(self.key(), link)?;
                                let pending = state.and_then(|state| state.data.pending);
                                pending.is_none_or(|due| due.operation != SyncOperation::Remove)
                            }
                            _ => false,
                        };
                        if is_to_forget && !writer.exists(&link)? {
                            self.forget(writer, found.session())?;
                        }
                    }
                }
            }
            let is_held = |id| asked.iter().any(|d| d.session() == id);
            let mut count = 0;
            let mut sessions = told_sessions(writer, first, last)?;
            // And, before these days, those moved back and those the rider is asked about.
            for found in differences {
                let id = found.session();
                if (matches!(found, Difference::MovedBack { .. }) || is_held(id))
                    && let Some(mut session) = writer.find(id)?
                    && session.data.date < first
                {
                    session.data = as_told(writer, session.data)?;
                    sessions.push(session);
                }
            }
            for session in sessions {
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
                if state.pending.is_none() && !is_as_sent(&state, &session.data) {
                    enqueue(writer, state, SyncOperation::Push)?;
                    count += 1;
                }
            }
            // What the comparison has not seen there on a day to come waits for the next
            // one: it may be of the past there.
            let is_left = |id| {
                let ahead = self.ahead.lock().unwrap_or_else(PoisonError::into_inner);
                is_held(id) || (is_compared && !ahead.contains(&id))
            };
            count += self.delete_there(writer, is_left)?;
            tell(asked);
            Ok(count)
        })
    }

    /// How many sessions [`send_calendar`](Self::send_calendar) would send, were it asked;
    /// for those it would delete see [`count_deleted`](Self::count_deleted).
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn count_calendar(
        &self,
        reader: &Reader<'_>,
        first: Date,
        last: Date,
    ) -> Result<usize, coach_store::Error> {
        let mut count = self.count_moved_back(reader, first)?;
        for session in told_sessions(reader, first, last)? {
            let state = self.state(reader, EntityLink::Session(session.id))?;
            if session.data.status == SessionStatus::Planned
                && (state.pending.is_some() || !is_as_sent(&state, &session.data))
            {
                count += 1;
            }
        }
        Ok(count)
    }

    /// How many of those that [`count_calendar`](Self::count_calendar) counts were changed
    /// here and are before `first`. They are sent if what is there of them is still on a
    /// day from `first` on, which only the platform knows.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn count_moved_back(
        &self,
        reader: &Reader<'_>,
        first: Date,
    ) -> Result<usize, coach_store::Error> {
        Ok(self.changed_before(reader, first)?.len())
    }

    /// Takes back whatever waits: nothing of it goes there any more unless it is asked for
    /// again. For an account that is left. What is there already stays known, so that
    /// nothing is sent a second time should the rider come back to it.
    ///
    /// # Errors
    /// [`coach_store::Error`].
    pub fn take_back_all(&self) -> Result<(), coach_store::Error> {
        self.store.write(|writer| {
            for record in writer.sync_waiting(self.key())? {
                let mut state = record.data;
                state.upload = None;
                if state.remote_id.is_none() && state.last_sync.is_none() {
                    writer.delete(record.id)?;
                    continue;
                }
                state.pending = None;
                state.last_error = None;
                writer.set_sync_state(state)?;
            }
            Ok(())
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
                told: None,
                pending: None,
                upload: None,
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
        // What of ours is there, read once if it is asked.
        let mut entries: Option<Vec<RemoteSession>> = None;
        let mut work: VecDeque<_> = waiting()?.into();
        while let Some(waiting) = work.pop_front() {
            if !is_wanted(waiting.data.entity) {
                continue;
            }
            let job = match self.begin(&waiting) {
                Ok(Some(job)) => job,
                Ok(None) => continue,
                // One thing that cannot be read holds up nothing but itself.
                Err(coach_store::Error::Unreadable { what, .. }) => {
                    self.hold_unreadable(&waiting, what)?;
                    report.failed += 1;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let result = self.carry_out(&job, &mut entries);
            let halt = match &result {
                Ok(_) => {
                    failures = 0;
                    None
                }
                Err(SendError::Platform(error)) => match error {
                    PlatformError::Offline(_) => Some(Halt::Offline),
                    PlatformError::Unauthorised => Some(Halt::Unauthorised),
                    PlatformError::RateLimited { .. } => Some(Halt::RateLimited),
                    PlatformError::Suspended => Some(Halt::Suspended),
                    error if is_passing(error) => {
                        failures += 1;
                        (failures >= MOST_FAILURES).then_some(Halt::ServerDown)
                    }
                    // A refusal is an answer: the server is well.
                    _ => {
                        failures = 0;
                        None
                    }
                },
                // Says nothing of the server.
                Err(SendError::Local(_) | SendError::Unsendable(_)) => None,
            };
            // Before the attempt is noted with the thing: at no moment does one say it alone.
            match &result {
                Err(SendError::Platform(error)) if halt.is_some() => self.met(error),
                Err(SendError::Platform(PlatformError::Refused(_) | PlatformError::NotFound)) => {
                    self.answered();
                }
                Ok(_) if !matches!(job.task, Task::Nothing) => self.answered(),
                _ => {}
            }
            // What has only just been handed over is asked about at once.
            let is_handed_over = matches!(
                (&job.task, &result),
                (Task::Ride { .. }, Ok(Sent::Underway(_)))
            );
            let outcome = self.finish(&job, result, &mut report)?;
            match outcome {
                Outcome::Done => report.done += 1,
                Outcome::Refused => report.refused += 1,
                Outcome::Held => report.held += 1,
                Outcome::Failed => report.failed += 1,
                Outcome::Underway => {}
            }
            if halt.is_some() {
                report.halt = halt;
                break;
            }
            // A ride that has just been found or sent may have how it felt to follow.
            let is_ride = matches!(job.task, Task::Ride { .. } | Task::Underway { .. });
            if is_handed_over || (outcome == Outcome::Done && is_ride) {
                let entity = job.state.entity;
                let state = self.store.read(|r| r.sync_state(self.key(), entity))?;
                if let Some(state) = state.filter(|state| state.data.pending.is_some()) {
                    work.push_front(state);
                }
            }
        }
        report.next = waiting()?
            .iter()
            .filter_map(|state| state.data.pending.as_ref()?.not_before)
            .min();
        Ok(report)
    }

    /// Leaves something waiting that cannot be read here, and says so. It is tried again
    /// now and then: another build of the app may read it.
    fn hold_unreadable(
        &self,
        waiting: &Record<SyncState>,
        what: &str,
    ) -> Result<(), coach_store::Error> {
        self.store.write(|writer| {
            let Some(record) = writer.find(waiting.id)? else {
                return Ok(());
            };
            let mut state = record.data;
            let later = writer.now().checked_add(LONGEST_WAIT).ok();
            if let Some(pending) = &mut state.pending {
                pending.not_before = later;
            }
            state.last_error = Some(SyncProblem::saying(ProblemKind::Unreadable, what));
            writer.set_sync_state(state)?;
            Ok(())
        })
    }

    /// Notes the attempt and gathers what is to be sent; `None` if it is not due, or
    /// not wanted any more.
    fn begin(&self, waiting: &Record<SyncState>) -> Result<Option<Job>, coach_store::Error> {
        self.store.write(|writer| {
            let Some(record) = writer.find(waiting.id)? else {
                return Ok(None);
            };
            let mut state = record.data;
            if is_back(writer, &state)? {
                drop_removal(writer, state)?;
                return Ok(None);
            }
            let now = writer.now();
            let Some(pending) = &mut state.pending else {
                return Ok(None);
            };
            if pending.not_before.is_some_and(|time| time > now) {
                return Ok(None);
            }
            // A session deleted here since: whether it can go there, too, is seen when
            // both sides are compared.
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
            // A ride deleted here: nothing more is said of it there.
            if let EntityLink::Ride(id) = state.entity
                && is_annotating(&state)
                && writer.find(id)?.is_none()
            {
                state.pending = None;
                writer.set_sync_state(state)?;
                return Ok(None);
            }
            let Some(pending) = &mut state.pending else {
                return Ok(None);
            };
            let is_first = pending.attempts == 0;
            let operation = pending.operation;
            pending.attempts += 1;
            pending.not_before = None;
            let task = self.task(writer, &state, operation)?;
            if let Task::Ride { note, .. } = &task {
                // If the answer is lost, this tells that what is there is from here.
                describing(&mut state, note.as_deref());
            }
            if let Task::Session { session } = &task
                && let Ok(text) = self.target.text_of(session)
            {
                // If the answer is lost, this tells what is there from what was made of it.
                if state.remote_id.is_some() {
                    let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
                    if let Some(agreed) = agreed {
                        state.content_hash = Some(agreed.sending(session, &text).to_string());
                    }
                } else if is_first {
                    state.content_hash = Some(Agreed::to_be_sent(session, &text).to_string());
                }
            }
            let state = writer.set_sync_state(state)?.data;
            Ok(Some(Job { state, task }))
        })
    }

    fn task(
        &self,
        reader: &Reader<'_>,
        state: &SyncState,
        operation: SyncOperation,
    ) -> Result<Task, coach_store::Error> {
        Ok(match (state.entity, operation) {
            (EntityLink::Session(_), SyncOperation::Remove) => Task::Delete,
            (EntityLink::Session(id), SyncOperation::Push) => match reader.find(id)? {
                Some(record) => Task::Session {
                    session: as_told(reader, record.data)?,
                },
                None => Task::Nothing,
            },
            (EntityLink::Ride(id), SyncOperation::Annotate) => {
                match (reader.find(id)?, &state.remote_id) {
                    (Some(ride), Some(remote_id)) => Task::Annotate {
                        remote_id: remote_id.clone(),
                        said: said_of(state, &ride.data.annotations),
                    },
                    _ => Task::Nothing,
                }
            }
            (EntityLink::Ride(id), SyncOperation::Push) => match reader.find(id)? {
                Some(ride) if state.upload.is_some() => Task::Underway {
                    upload: state.upload.clone().unwrap_or_default(),
                    dir: self.store.ride_dir(&ride.data),
                },
                Some(ride) => {
                    let session = reader.session_of_ride(id)?;
                    let dir = self.store.ride_dir(&ride.data);
                    // A ride that was a session goes by its name, here as wherever it is
                    // read.
                    let name = match &session {
                        Some(session) => {
                            name_in_session(&dir, &ride.data, &session.data).to_owned()
                        }
                        None => ride.data.title().to_owned(),
                    };
                    let session = match session {
                        Some(session) => {
                            let link = EntityLink::Session(session.id);
                            reader.sync_state(self.key(), link)?
                        }
                        None => None,
                    };
                    Task::Ride {
                        date: ride.data.facts.date,
                        name,
                        note: description_of(&ride.data.annotations),
                        dir,
                        session: session.and_then(|state| state.data.remote_id),
                    }
                }
                None => Task::Nothing,
            },
            _ => Task::Nothing,
        })
    }

    /// What is there of a session, whether it is known by what it is called there or only
    /// by our own name for it.
    fn entry(
        &self,
        job: &Job,
        external_id: &str,
        entries: &mut Option<Vec<RemoteSession>>,
    ) -> Result<Option<RemoteSession>, PlatformError> {
        let Some(source) = self.target.session_source() else {
            return Ok(None);
        };
        if let Some(id) = &job.state.remote_id {
            return source.session(id);
        }
        let entries = match entries {
            Some(entries) => entries,
            None => entries.insert(source.sessions(ALWAYS.0, ALWAYS.1)?),
        };
        let is_it = |entry: &&RemoteSession| entry.external_id.as_deref() == Some(external_id);
        Ok(entries.iter().find(is_it).cloned())
    }

    /// What makes it needless to send a ride: it is there already, or it is not wanted any
    /// more by the time that is known.
    fn look_for_ride(&self, job: &Job, date: Date) -> Result<Option<Sent>, SendError> {
        let (EntityLink::Ride(id), Some(source)) =
            (job.state.entity, self.target.activity_source())
        else {
            return Ok(None);
        };
        // Its day may be another there.
        let (first, last) = (date.saturating_sub(1.day()), date.saturating_add(1.day()));
        let theirs = source.activities(first, last)?;
        let looked = self.store.read(|reader| {
            let state = self.state(reader, job.state.entity)?;
            if state.pending.is_none() {
                return Ok(Some(Sent::Unwanted));
            }
            let mut found = self.found_rides(reader, &theirs, (first, last))?;
            Ok(found.remove(&id).map(Sent::Found))
        });
        // What cannot be read here is no reason to send a ride a second time.
        Ok(looked?)
    }

    fn carry_out(
        &self,
        job: &Job,
        entries: &mut Option<Vec<RemoteSession>>,
    ) -> Result<Sent, SendError> {
        let external_id = external_id::of(job.state.entity);
        match &job.task {
            Task::Ride {
                name,
                note,
                dir,
                session,
                date,
            } => {
                // It may wait since before that was known of it.
                if self.is_from_there(dir) {
                    return Err(
                        PlatformError::Refused("the ride came from there".to_owned()).into(),
                    );
                }
                let composed = match (&self.composer, job.state.entity) {
                    (Some(composer), EntityLink::Ride(id)) => {
                        composer.compose(id).map_err(|error| match error {
                            ComposeError::Cannot(why) => SendError::Unsendable(why),
                            ComposeError::Local(cause) => SendError::Local(cause),
                        })?
                    }
                    _ => Composed {
                        external_id,
                        name: name.clone(),
                        description: note.clone().unwrap_or_default(),
                        file: ride_file(dir)?,
                        is_virtual: false,
                    },
                };
                let ride = RideUpload {
                    external_id: &composed.external_id,
                    name: &composed.name,
                    description: &composed.description,
                    file: &composed.file,
                    session: session.as_deref(),
                    is_virtual: composed.is_virtual,
                };
                if let Some(needless) = self.look_for_ride(job, *date)? {
                    return Ok(needless);
                }
                Ok(self.target.push_ride(&ride).map(Sent::from)?)
            }
            Task::Underway { upload, .. } => {
                Ok(self.target.ride_underway(upload).map(Sent::from)?)
            }
            Task::Session { session } => {
                let entry = self.entry(job, &external_id, entries)?;
                let id = entry.as_ref().map(|entry| entry.id.clone());
                if self.is_different_there(&job.state, Some(session), entry.clone()) {
                    return Ok(Sent::Held(id));
                }
                let agreed = job.state.content_hash.as_deref().and_then(Agreed::parse);
                if job.state.remote_id.is_none()
                    && let (Some(entry), Some(agreed)) = (&entry, &agreed)
                    && agreed.ours == hash_of(session)
                {
                    // It has arrived, and only the answer was lost.
                    return Ok(Sent::Session(Box::new(agreed.clone()), entry.clone()));
                }
                let remote = self.target.upsert_session(&SessionUpload {
                    external_id: &external_id,
                    id: id.as_deref().or(job.state.remote_id.as_deref()),
                    starts_at: entry.as_ref().map(|entry| entry.starts_at),
                    session,
                    keeps_category: agreed.as_ref().is_some_and(Agreed::keeps_kind),
                    clears_duration: session.workout.is_none()
                        && session.duration_s.is_none()
                        && entry
                            .as_ref()
                            .is_some_and(|entry| entry.duration_s.is_some()),
                })?;
                Ok(Sent::Session(
                    Box::new(Agreed::new(session, &remote)),
                    remote,
                ))
            }
            Task::Delete => {
                let entry = self.entry(job, &external_id, entries)?;
                let id = entry.as_ref().map(|entry| entry.id.clone());
                if self.is_different_there(&job.state, None, entry) {
                    return Ok(Sent::Held(id));
                }
                if id.is_none() && self.target.session_source().is_some() {
                    return Ok(Sent::Deleted);
                }
                let session = SessionRef {
                    external_id: &external_id,
                    id: id.as_deref().or(job.state.remote_id.as_deref()),
                };
                self.target.delete_session(&session)?;
                Ok(Sent::Deleted)
            }
            Task::Annotate { remote_id, said } => self
                .annotate(&job.state, remote_id, said)
                .map(Sent::Annotated),
            Task::Nothing => Ok(Sent::Deleted),
        }
    }

    /// Notes what came of it. The thing may have changed, or been withdrawn, while it was
    /// under way: then something is still to be done.
    fn finish(
        &self,
        job: &Job,
        result: Result<Sent, SendError>,
        report: &mut RunReport,
    ) -> Result<Outcome, coach_store::Error> {
        if let (Ok(Sent::Ride(sent)), Task::Ride { dir, .. } | Task::Underway { dir, .. }) =
            (&result, &job.task)
        {
            // For the day the database is lost. The state in the store is what counts.
            let upload = Upload {
                at: self.store.write(|writer| Ok(writer.now()))?,
                remote_id: sent.id.clone(),
            };
            if let Err(error) = dir.mark_uploaded(self.key(), upload) {
                let at = dir.path().display();
                report.unnoted.push(format!("{at}: {error}"));
            }
        }
        self.store.write(|writer| {
            let Some(record) = writer.sync_state(self.key(), job.state.entity)? else {
                // Taken back while it was under way, and it has arrived all the same.
                if let Ok(Sent::Ride(sent)) = result {
                    let mut state = job.state.clone();
                    state.arrived(sent, writer.now());
                    writer.set_sync_state(state)?;
                }
                return Ok(Outcome::Done);
            };
            let mut state = record.data;
            let now = writer.now();
            let sent_operation = job.state.pending.as_ref().map(|pending| pending.operation);
            let is_changed_mind = state.pending.as_ref().map(|p| p.operation) != sent_operation;
            let outcome = match result {
                Ok(Sent::Held(id)) => {
                    state.remote_id = id.or(state.remote_id);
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
                Ok(Sent::Unwanted) => return Ok(Outcome::Done),
                Ok(Sent::Found(found)) => {
                    // He has said meanwhile that it is not to go there: that stays said.
                    if !is_changed_mind {
                        // This attempt is counted already.
                        let was_tried = job.state.pending.as_ref().is_some_and(|p| p.attempts > 1);
                        self.is_there(writer, &mut state, found, was_tried);
                        self.note_annotations(writer, &mut state)?;
                    }
                    Outcome::Done
                }
                Ok(Sent::Ride(sent)) => {
                    described(&mut state, sent.was_known);
                    state.arrived(sent, now);
                    self.note_annotations(writer, &mut state)?;
                    Outcome::Done
                }
                Ok(Sent::Underway(upload)) => {
                    // Taken back meanwhile: nothing waits, and nothing is kept of it.
                    if let Some(pending) = &mut state.pending {
                        // The first question follows at once; later ones ever later.
                        if matches!(job.task, Task::Underway { .. }) {
                            let worked = now.duration_since(pending.since);
                            if Duration::try_from(worked).is_ok_and(|w| w >= LONGEST_UNDERWAY) {
                                state.pending = None;
                                state.upload = Some(upload);
                                state.last_error = Some(SyncProblem::of(ProblemKind::Unfinished));
                                writer.set_sync_state(state)?;
                                return Ok(Outcome::Refused);
                            }
                            let wait = FIRST_WAIT
                                .saturating_mul(2_u32.saturating_pow(pending.attempts.min(16)))
                                .min(LONGEST_UNDERWAY_WAIT);
                            pending.not_before = now.checked_add(wait).ok();
                        } else {
                            pending.attempts = 0;
                            pending.since = now;
                        }
                        state.upload = Some(upload);
                        state.last_error = None;
                        writer.set_sync_state(state)?;
                    }
                    return Ok(Outcome::Underway);
                }
                Ok(Sent::Annotated(told)) => {
                    // Said otherwise while it was under way: still to be sent.
                    if let (EntityLink::Ride(id), Task::Annotate { said, .. }) =
                        (state.entity, &job.task)
                    {
                        let now_said = writer
                            .find(id)?
                            .map(|r| said_of(&state, &r.data.annotations));
                        if !now_said.is_some_and(|now| has_news_since(&told, said, &now)) {
                            state.pending = None;
                        }
                    }
                    state.told = Some(told).filter(|told| *told != ToldAnnotations::default());
                    Outcome::Done
                }
                Ok(Sent::Session(agreed, remote)) => {
                    let EntityLink::Session(id) = state.entity else {
                        return Ok(Outcome::Done);
                    };
                    let current = match writer.find(id)? {
                        Some(session) => Some(hash_of(&as_told(writer, session.data)?)),
                        None => None,
                    };
                    if !is_changed_mind && current.as_ref() == Some(&agreed.ours) {
                        state.pending = None;
                    }
                    state.remote_id = Some(remote.id);
                    state.content_hash = Some(agreed.to_string());
                    state.last_sync = Some(now);
                    Outcome::Done
                }
                Err(SendError::Local(cause)) => {
                    // The attempt was counted when it was noted, and is not one.
                    if let Some(pending) = &mut state.pending {
                        pending.attempts = pending.attempts.saturating_sub(1);
                        pending.not_before = now.checked_add(FIRST_WAIT).ok();
                    }
                    state.last_error = Some(SyncProblem::saying(ProblemKind::Local, cause));
                    writer.set_sync_state(state)?;
                    return Ok(Outcome::Failed);
                }
                Err(SendError::Unsendable(why)) => {
                    state.upload = None;
                    state.pending = None;
                    state.last_error = Some(SyncProblem::saying(ProblemKind::Unsendable, why));
                    writer.set_sync_state(state)?;
                    return Ok(Outcome::Refused);
                }
                Err(SendError::Platform(error)) if matches!(job.task, Task::Annotate { .. }) => {
                    let outcome = fail_annotating(&mut state, &error, now);
                    writer.set_sync_state(state)?;
                    return Ok(outcome);
                }
                Err(SendError::Platform(error)) => {
                    // The platform has given the file up: it may be sent anew.
                    if !is_passing(&error) {
                        state.upload = None;
                    }
                    let outcome = fail(&mut state, &error, now);
                    if let (Outcome::Refused, Task::Session { session, .. }) = (outcome, &job.task)
                    {
                        // See `send_calendar`. What is known of theirs stays known.
                        let ours = hash_of(session);
                        let agreed = state.content_hash.as_deref().and_then(Agreed::parse);
                        let replaced = self.target.text_of(session).ok();
                        let replaced = replaced.filter(|_| state.remote_id.is_some());
                        state.content_hash = Some(match (agreed, replaced) {
                            (Some(agreed), Some(text)) => agreed.refusing(ours, &text).to_string(),
                            (Some(agreed), None) => agreed.with_ours(ours).to_string(),
                            (None, _) => ours,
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

/// A session as a platform is told of it: with the workout of the test it asks for, by the
/// protocol that the rider has chosen.
fn as_told(
    reader: &Reader<'_>,
    session: PlannedSession,
) -> Result<PlannedSession, coach_store::Error> {
    if session.test.is_none() {
        return Ok(session);
    }
    let protocol = FtpProtocol::from_setting(&reader.setting(&FTP_TEST)?);
    Ok(session.with_test_as_workout(protocol))
}

fn told_sessions(
    reader: &Reader<'_>,
    first: Date,
    last: Date,
) -> Result<Vec<Record<PlannedSession>>, coach_store::Error> {
    let mut sessions = reader.sessions_between(first, last)?;
    for session in &mut sessions {
        session.data = as_told(reader, session.data.clone())?;
    }
    Ok(sessions)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Done,
    Held,
    Refused,
    Failed,
    /// The platform is at work on it.
    Underway,
}

/// Whether a session is as it was sent last. One that was refused counts as sent: it is
/// not tried again until it changes, and its hash is kept for that.
fn is_as_sent(state: &SyncState, session: &PlannedSession) -> bool {
    let Some(hash) = state.content_hash.as_deref() else {
        return false;
    };
    let ours = hash_of(session);
    match Agreed::parse(hash) {
        Some(agreed) => agreed.is_current(&ours),
        // What was refused of one that had never been there: our hash alone.
        None => hash == ours,
    }
}

/// Whether trying again later makes sense.
fn is_passing(error: &PlatformError) -> bool {
    match error {
        PlatformError::Offline(_)
        | PlatformError::NoAnswer(_)
        | PlatformError::Unauthorised
        | PlatformError::RateLimited { .. }
        | PlatformError::ServerFault(_)
        | PlatformError::Suspended
        | PlatformError::NotUnderstood(_) => true,
        PlatformError::NotFound
        | PlatformError::Refused(_)
        | PlatformError::NotSupported(_)
        | PlatformError::UnwritableWorkout(_) => false,
    }
}

fn fail(state: &mut SyncState, error: &PlatformError, now: Timestamp) -> Outcome {
    state.last_error = Some(error.into());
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
            // A wait of nothing would be asked again without end.
            retry_after
                .unwrap_or(RATE_LIMIT_WAIT)
                .clamp(FIRST_WAIT, LONGEST_WAIT)
        }
        PlatformError::Suspended => {
            pending.attempts = pending.attempts.saturating_sub(1);
            SUSPENDED_WAIT
        }
        _ if pending.attempts >= MOST_ATTEMPTS => {
            state.last_error = Some(SyncProblem {
                attempts: Some(MOST_ATTEMPTS),
                ..error.into()
            });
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

/// As [`fail`], for what is said of a ride. A ride that is not found is tried once more,
/// a minute later: one that has just been uploaded may not be there to be read yet. What
/// is given up is noted with what was told, not as a failure of the ride.
fn fail_annotating(state: &mut SyncState, error: &PlatformError, now: Timestamp) -> Outcome {
    if let Some(pending) = &mut state.pending
        && *error == PlatformError::NotFound
        && pending.attempts < 2
    {
        state.last_error = Some(error.into());
        pending.not_before = now.checked_add(FIRST_WAIT).ok();
        return Outcome::Failed;
    }
    let outcome = fail(state, error, now);
    if outcome == Outcome::Refused {
        let told = state.told.get_or_insert_default();
        told.refused = state.last_error.take();
    }
    outcome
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

/// Whether a session that is to be deleted there is in the calendar again: the deletion, or
/// the stopping of its plan, was taken back before it got there.
fn is_back(reader: &Reader<'_>, state: &SyncState) -> Result<bool, coach_store::Error> {
    let is_removal = state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.operation == SyncOperation::Remove);
    Ok(is_removal
        && matches!(state.entity, EntityLink::Session(_))
        && reader.exists(&state.entity)?)
}

/// Nothing is deleted there after all. What is different there by now the next comparison
/// finds, and what is different here is sent again by the next look at the calendar.
fn drop_removal(writer: &mut Writer<'_>, mut state: SyncState) -> Result<(), coach_store::Error> {
    state.pending = None;
    state.last_error = None;
    writer.set_sync_state(state)?;
    Ok(())
}

impl From<Pushed> for Sent {
    fn from(pushed: Pushed) -> Self {
        match pushed {
            Pushed::Arrived(sent) => Self::Ride(sent),
            Pushed::Underway(upload) => Self::Underway(upload),
        }
    }
}

trait Arrival {
    /// Notes that a ride is there.
    fn arrived(&mut self, sent: SentRide, at: Timestamp);
}

impl Arrival for SyncState {
    fn arrived(&mut self, sent: SentRide, at: Timestamp) {
        self.remote_id = sent.id;
        self.last_sync = Some(at);
        self.pending = None;
        self.upload = None;
        self.last_error = None;
    }
}

/// The file to send: of an imported ride what was imported. One that is there and cannot be
/// read may be read later; a ride that has none is given up.
fn ride_file(dir: &RideDir) -> Result<Vec<u8>, SendError> {
    for path in [dir.path().join(ORIGINAL_FILE), dir.fit_path()] {
        match fs::read(&path) {
            Ok(file) => return Ok(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(SendError::Local(format!("{}: {error}", path.display()))),
        }
    }
    Err(SendError::Unsendable("the ride has no FIT file".to_owned()))
}
