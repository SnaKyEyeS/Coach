//! The queue and the rules for both sides, against a platform that does as told.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_core::model::settings::{FTP_TEST, SettingValue};
use coach_core::model::{
    Change, Draft, EntityLink, Id, Plan, PlanFile, PlannedSession, PlannedTest, ProblemKind,
    Proposal, Record, Ride, RideAnnotations, SessionStatus, Source, SyncOperation, SyncProblem,
    SyncState,
};
use coach_core::units::Instant;
use coach_core::workout::{Step, Target, Workout};
use coach_record::journal::{Athlete, Body, Entry, FinishCause, Header};
use coach_record::recover::finalise;
use coach_store::imports::ORIGINAL_FILE;
use coach_store::{DataDir, Store};
use coach_sync::platform::{
    ActivityContent, ActivitySource, AnnotationTarget, Annotations, PlatformError, Pushed,
    RemoteActivity, RemoteSession, RideUpload, SentRide, SessionRef, SessionSource, SessionUpload,
    SyncTarget,
};
use coach_sync::queue::{AnnotationStatus, Difference, Halt, RunReport, SyncQueue, SyncStatus};
use coach_sync::secret::Secret;
use coach_sync::strava::{Application, Setup, Strava, TokenKeeper, Tokens};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use tempfile::TempDir;

/// What goes wrong with a request.
#[derive(Clone)]
enum Fault {
    /// Nothing: this one is well, the next is not.
    Nothing,
    /// It does not get there.
    Before(PlatformError),
    /// It is done, and the answer is lost.
    After(PlatformError),
}

type Hook = Box<dyn FnOnce() + Send>;

#[derive(Clone)]
struct KeptRide {
    external_id: String,
    file: Vec<u8>,
    session: Option<String>,
}

/// A platform in memory. Like a real one it writes texts in its own way.
#[derive(Default)]
struct Fake {
    account: Option<&'static str>,
    faults: Mutex<VecDeque<Fault>>,
    sessions: Mutex<BTreeMap<String, RemoteSession>>,
    rides: Mutex<Vec<KeptRide>>,
    /// The rides it lists; none: they cannot be read there.
    listed: Mutex<Option<Vec<RemoteActivity>>>,
    /// The names of the workouts of the sessions it was sent.
    workouts: Mutex<Vec<Option<String>>>,
    /// Requests, in order.
    log: Mutex<Vec<String>>,
    /// Done while the next request is under way.
    meanwhile: Mutex<Option<Hook>>,
    /// What it has of what is said of its rides.
    felt: Mutex<BTreeMap<String, Annotations>>,
    /// Every time it was told, with what it was told.
    told: Mutex<Vec<(String, Annotations)>>,
}

impl Fake {
    fn fail(&self, faults: &[Fault]) {
        self.faults.lock().unwrap().extend(faults.iter().cloned());
    }

    fn log(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.lock().unwrap())
    }

    fn serve<T>(
        &self,
        what: String,
        act: impl FnOnce() -> Result<T, PlatformError>,
    ) -> Result<T, PlatformError> {
        self.log.lock().unwrap().push(what);
        if let Some(hook) = self.meanwhile.lock().unwrap().take() {
            hook();
        }
        let fault = self.faults.lock().unwrap().pop_front();
        match fault {
            Some(Fault::Before(error)) => Err(error),
            Some(Fault::After(error)) => act().and(Err(error)),
            Some(Fault::Nothing) | None => act(),
        }
    }

    fn only(&self) -> RemoteSession {
        let sessions = self.sessions.lock().unwrap();
        assert_eq!(sessions.len(), 1);
        sessions.values().next().unwrap().clone()
    }

    fn edit(&self, change: impl FnOnce(&mut RemoteSession)) {
        change(self.sessions.lock().unwrap().values_mut().next().unwrap());
    }
}

impl SyncTarget for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn account(&self) -> Option<&str> {
        self.account
    }

    fn session_source(&self) -> Option<&dyn SessionSource> {
        Some(self)
    }

    fn annotation_target(&self) -> Option<&dyn AnnotationTarget> {
        Some(self)
    }

    fn activity_source(&self) -> Option<&dyn ActivitySource> {
        let can_be_read = self.listed.lock().unwrap().is_some();
        can_be_read.then_some(self as &dyn ActivitySource)
    }

    fn text_of(&self, session: &PlannedSession) -> Result<String, PlatformError> {
        Ok(format!("<p>{}</p>", session.notes))
    }

    fn push_ride(&self, ride: &RideUpload<'_>) -> Result<Pushed, PlatformError> {
        self.serve(format!("ride {}", ride.name), || {
            let mut rides = self.rides.lock().unwrap();
            let was_known = rides.iter().any(|known| known.file == ride.file);
            if !was_known {
                if !ride.description.is_empty() {
                    let mut felt = self.felt.lock().unwrap();
                    let there = felt.entry("r1".to_owned()).or_default();
                    there.description = Some(ride.description.to_owned());
                }
                rides.push(KeptRide {
                    external_id: ride.external_id.to_owned(),
                    file: ride.file.to_vec(),
                    session: ride.session.map(str::to_owned),
                });
            }
            Ok(Pushed::Arrived(SentRide {
                id: Some("r1".to_owned()),
                was_known,
            }))
        })
    }

    fn upsert_session(&self, upload: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError> {
        let title = &upload.session.title;
        let workout = upload.session.workout.as_ref();
        let workout = workout.map(|planned| planned.workout.name.clone());
        self.workouts.lock().unwrap().push(workout);
        self.serve(format!("session {title}"), || {
            if title == "Refused" {
                return Err(PlatformError::Refused("bad title".to_owned()));
            }
            let mut sessions = self.sessions.lock().unwrap();
            let found = upload
                .id
                .map(str::to_owned)
                .filter(|id| sessions.contains_key(id));
            let id = found.unwrap_or_else(|| format!("e{}", sessions.len() + 1));
            let session = RemoteSession {
                id: id.clone(),
                external_id: Some(upload.external_id.to_owned()),
                date: upload.session.date,
                starts_at: upload.starts_at.unwrap_or_default(),
                title: title.clone(),
                description: format!("<p>{}</p>", upload.session.notes),
                category: None,
                has_steps: false,
                duration_s: None,
                is_kind_kept: false,
                is_replacement_refused: false,
            };
            sessions.insert(id, session.clone());
            Ok(session)
        })
    }

    fn delete_session(&self, session: &SessionRef<'_>) -> Result<(), PlatformError> {
        self.serve("delete".to_owned(), || {
            self.sessions.lock().unwrap().retain(|id, known| {
                session.id != Some(id) && known.external_id.as_deref() != Some(session.external_id)
            });
            Ok(())
        })
    }
}

impl SessionSource for Fake {
    fn sessions(&self, first: Date, last: Date) -> Result<Vec<RemoteSession>, PlatformError> {
        let sessions = self.sessions.lock().unwrap();
        Ok(sessions
            .values()
            .filter(|s| (first..=last).contains(&s.date))
            .cloned()
            .collect())
    }

    fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError> {
        Ok(self.sessions.lock().unwrap().get(id).cloned())
    }
}

impl ActivitySource for Fake {
    fn activities(&self, first: Date, last: Date) -> Result<Vec<RemoteActivity>, PlatformError> {
        self.serve("look".to_owned(), || {
            let mut listed = self.listed.lock().unwrap().clone().unwrap();
            listed.retain(|ride| (first..=last).contains(&ride.started_at.date()));
            Ok(listed)
        })
    }

    fn original_file(&self, _: &str) -> Result<Vec<u8>, PlatformError> {
        Err(PlatformError::NotFound)
    }
}

impl AnnotationTarget for Fake {
    fn annotations(&self, id: &str) -> Result<Annotations, PlatformError> {
        self.serve(format!("felt {id}"), || {
            Ok(self
                .felt
                .lock()
                .unwrap()
                .get(id)
                .cloned()
                .unwrap_or_default())
        })
    }

    fn annotate(&self, id: &str, said: &Annotations) -> Result<(), PlatformError> {
        self.serve(format!("say {id}"), || {
            self.told
                .lock()
                .unwrap()
                .push((id.to_owned(), said.clone()));
            // A partial update.
            let mut felt = self.felt.lock().unwrap();
            let there = felt.entry(id.to_owned()).or_default();
            there.feel = said.feel.or(there.feel);
            there.exertion = said.exertion.or(there.exertion);
            if said.description.is_some() {
                there.description.clone_from(&said.description);
            }
            Ok(())
        })
    }
}

struct Bench {
    store: Store,
    fake: Arc<Fake>,
    queue: SyncQueue,
    clock: Arc<AtomicI64>,
    root: TempDir,
}

const FIRST: Date = date(2026, 12, 24);
const LAST: Date = date(2027, 4, 10);
const DAY: Date = date(2026, 12, 26);

impl Bench {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let start: Timestamp = "2026-12-24T18:00:00Z".parse().unwrap();
        let clock = Arc::new(AtomicI64::new(start.as_millisecond()));
        let store = open(&root, &clock);
        let fake = Arc::new(Fake::default());
        let queue = SyncQueue::new(store.clone(), fake.clone()).in_zone(TimeZone::UTC);
        Self {
            store,
            fake,
            queue,
            clock,
            root,
        }
    }

    /// The app is started again: only what is on the disk is left.
    fn restart(&mut self) {
        self.store = open(&self.root, &self.clock);
        let queue = SyncQueue::new(self.store.clone(), self.fake.clone());
        self.queue = queue.in_zone(TimeZone::UTC);
    }

    fn wait(&self, seconds: i64) {
        self.clock.fetch_add(seconds * 1000, Ordering::Relaxed);
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.load(Ordering::Relaxed)).unwrap()
    }

    fn plan(&self, title: &str, day: Date) -> Id<PlannedSession> {
        let session = PlannedSession::new(day, title);
        self.store
            .write(|w| w.insert(Source::User, session))
            .unwrap()
            .id
    }

    fn edit(&self, id: Id<PlannedSession>, change: impl FnOnce(&mut PlannedSession)) {
        self.store.write(|w| w.edit(id, change)).unwrap();
    }

    fn session(&self, id: Id<PlannedSession>) -> PlannedSession {
        self.store.read(|r| r.get(id)).unwrap().data
    }

    fn status(&self, id: Id<PlannedSession>) -> SyncStatus {
        self.queue.status(EntityLink::Session(id)).unwrap()
    }

    fn run(&self) -> RunReport {
        self.queue.run().unwrap()
    }

    fn differences(&self) -> Vec<Difference> {
        self.queue
            .reconcile(self.fake.as_ref(), FIRST, LAST)
            .unwrap()
    }

    /// A planned session that is the same on both sides.
    fn synced(&self) -> Id<PlannedSession> {
        let id = self.plan("Long ride", DAY);
        self.queue.send_session(id).unwrap();
        assert_eq!(self.run().done, 1);
        self.fake.log();
        id
    }

    /// Deletes a session in a way that can be undone.
    fn propose_away(&self, id: Id<PlannedSession>) -> Id<Proposal> {
        let draft = Draft {
            changes: vec![Change::RemoveSession { id, revision: None }],
            reason: "Rest.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        };
        let made = self.store.write(|w| {
            let made = w.propose(Source::Coach, draft)?;
            w.accept(made.id, "")
        });
        made.unwrap().id
    }

    fn ride(&self) -> Record<Ride> {
        self.ride_at("2026-12-24T09:00:00Z")
    }

    /// One of a minute.
    fn ride_at(&self, start: &str) -> Record<Ride> {
        let athlete = Athlete {
            ftp_w: 200,
            weight_kg: None,
        };
        let header = Header::new("test", start.parse().unwrap(), athlete);
        let (dir, mut writer) = self.store.ride_store().create(&header).unwrap();
        let mut put = |at, body| writer.append(&Entry::new(Instant(at), body)).unwrap();
        put(0, Body::Start);
        for second in 0..60 {
            put(second * 1000 + 500, Body::Power { src: 1, w: 150 });
        }
        put(
            60_000,
            Body::Finished {
                reason: FinishCause::Completed,
            },
        );
        drop(writer);
        finalise(&dir).unwrap();
        self.store.index_ride(&dir).unwrap()
    }
}

fn open(root: &TempDir, clock: &Arc<AtomicI64>) -> Store {
    let clock = Arc::clone(clock);
    let clock = move || Timestamp::from_millisecond(clock.load(Ordering::Relaxed)).unwrap();
    Store::open_with_clock(DataDir::at(root.path()), Arc::new(clock)).unwrap()
}

fn offline() -> Fault {
    Fault::Before(PlatformError::Offline("no network".to_owned()))
}

fn no_answer() -> PlatformError {
    PlatformError::NoAnswer("it took too long".to_owned())
}

#[test]
fn what_is_done_offline_is_sent_later_and_once() {
    let mut bench = Bench::new();
    let (first, second) = (bench.plan("First", DAY), bench.plan("Second", DAY));
    assert_eq!(bench.status(first), SyncStatus::NotSent);
    bench.queue.send_session(first).unwrap();
    bench.wait(1);
    bench.queue.send_session(second).unwrap();
    // Asked for twice, it waits once, and keeps its place.
    bench.wait(1);
    bench.queue.send_session(first).unwrap();

    bench.fake.fail(&[offline()]);
    let report = bench.run();
    assert_eq!(
        (report.done, report.failed, report.halt),
        (0, 1, Some(Halt::Offline))
    );
    // The others were not even tried.
    assert_eq!(bench.fake.log(), ["session First"]);
    assert!(matches!(
        bench.status(first),
        SyncStatus::Waiting { operation: SyncOperation::Push, next_attempt: None, problem: Some(problem), .. }
            if problem == SyncProblem::saying(ProblemKind::Offline, "no network")
    ));

    bench.restart();
    bench.edit(first, |session| session.title = "First, renamed".to_owned());
    assert_eq!(
        bench.run(),
        RunReport {
            done: 2,
            ..RunReport::default()
        }
    );
    assert_eq!(
        bench.fake.log(),
        ["session First, renamed", "session Second"]
    );
    assert_eq!(bench.status(first), SyncStatus::Done { at: bench.now() });
    assert_eq!(bench.run(), RunReport::default());
    assert!(bench.fake.log().is_empty());
}

#[test]
fn a_lost_answer_does_not_make_a_second_session() {
    let bench = Bench::new();
    let id = bench.plan("Long ride", DAY);
    bench.queue.send_session(id).unwrap();
    bench.fake.fail(&[Fault::After(no_answer())]);
    let report = bench.run();
    assert_eq!((report.failed, report.halt), (1, None));
    assert_eq!(report.next, Some(bench.now() + Duration::from_secs(60)));
    // Not before its time.
    assert_eq!(bench.run().failed + bench.run().done, 0);
    bench.wait(60);
    assert_eq!(bench.run().done, 1);
    bench.fake.only();
}

#[test]
fn a_crash_in_the_middle_does_not_make_a_second_session() {
    let mut bench = Bench::new();
    let id = bench.plan("Long ride", DAY);
    bench.queue.send_session(id).unwrap();
    // The state as it is on the disk while the request is under way.
    let kept = Arc::new(Mutex::new(None));
    let (store, copy) = (bench.store.clone(), kept.clone());
    *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
        let state = store
            .read(|r| r.sync_state("fake", EntityLink::Session(id)))
            .unwrap();
        *copy.lock().unwrap() = state;
    }));
    assert_eq!(bench.run().done, 1);
    let state: SyncState = kept.lock().unwrap().take().unwrap().data;
    bench.store.write(|w| w.set_sync_state(state)).unwrap();
    bench.restart();
    assert_eq!(bench.run().done, 1);
    bench.fake.only();
}

#[test]
fn a_refusal_does_not_hold_up_the_rest() {
    let bench = Bench::new();
    let (bad, good) = (bench.plan("Refused", DAY), bench.plan("Good", DAY));
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 2);
    let report = bench.run();
    assert_eq!((report.done, report.refused, report.halt), (1, 1, None));
    assert_eq!(
        bench.status(bad),
        SyncStatus::Refused {
            reason: SyncProblem::saying(ProblemKind::Refused, "bad title")
        }
    );
    assert!(matches!(bench.status(good), SyncStatus::Done { .. }));
    // It is not tried again until it is another.
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 0);
    bench.edit(bad, |session| session.title = "Better".to_owned());
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
    assert_eq!(bench.run().done, 1);
}

#[test]
fn waiting_grows_and_ends() {
    let bench = Bench::new();
    let id = bench.plan("Long ride", DAY);
    bench.queue.send_session(id).unwrap();
    bench
        .fake
        .fail(&vec![Fault::Before(PlatformError::ServerFault(500)); 12]);
    let mut waits = Vec::new();
    while let Some(next) = bench.run().next {
        let wait = next.duration_since(bench.now()).as_secs();
        waits.push(wait);
        bench.wait(wait);
    }
    assert_eq!(
        waits,
        [
            60, 120, 240, 480, 960, 1920, 3840, 7680, 15360, 21600, 21600
        ]
    );
    assert!(
        matches!(bench.status(id), SyncStatus::Refused { reason } if reason.attempts == Some(12))
    );
    // The rider asks again.
    bench.queue.send_session(id).unwrap();
    assert_eq!(bench.run().done, 1);
}

#[test]
fn a_run_ends_when_going_on_is_no_use() {
    let limited = PlatformError::RateLimited {
        retry_after: Some(Duration::from_secs(90)),
    };
    for (error, count, halt, next) in [
        (PlatformError::Unauthorised, 1, Halt::Unauthorised, None),
        (limited, 1, Halt::RateLimited, Some(90)),
        (
            PlatformError::ServerFault(502),
            3,
            Halt::ServerDown,
            Some(60),
        ),
    ] {
        let bench = Bench::new();
        for number in 0..5 {
            bench.plan(&format!("S{number}"), DAY);
        }
        bench.queue.send_calendar(FIRST, LAST).unwrap();
        bench.fake.fail(&vec![Fault::Before(error.clone()); count]);
        let report = bench.run();
        assert_eq!((report.failed, report.halt), (count, Some(halt)));
        let hindrance = Some(SyncProblem::from(&error));
        assert_eq!(bench.queue.hindrance(), hindrance);
        // A run that asks nothing learns nothing.
        bench.queue.run_only(|_| false).unwrap();
        assert_eq!(bench.queue.hindrance(), hindrance);
        assert_eq!(
            report.next,
            next.map(|s| bench.now() + Duration::from_secs(s))
        );
        bench.wait(90);
        assert_eq!(bench.run().done, 5);
        assert_eq!(bench.queue.hindrance(), None);
    }
}

#[test]
fn what_changes_under_way_is_sent_again() {
    let bench = Bench::new();
    let id = bench.plan("Long ride", DAY);
    bench.queue.send_session(id).unwrap();
    let store = bench.store.clone();
    *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
        store
            .write(|w| w.edit(id, |s| s.title = "Longer ride".to_owned()))
            .unwrap();
    }));
    assert_eq!(bench.run().done, 1);
    assert!(matches!(
        bench.status(id),
        SyncStatus::Waiting { problem: None, .. }
    ));
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.only().title, "Longer ride");

    // Withdrawn while it is being sent: it is deleted again.
    bench.edit(id, |s| s.title = "Shorter ride".to_owned());
    bench.queue.send_session(id).unwrap();
    let (queue, store) = (bench.queue.clone(), bench.store.clone());
    *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
        store.write(|w| w.delete(id)).unwrap();
        queue.withdraw(EntityLink::Session(id)).unwrap();
    }));
    bench.run();
    assert!(matches!(
        bench.status(id),
        SyncStatus::Waiting {
            operation: SyncOperation::Remove,
            ..
        }
    ));
    bench.run();
    assert!(bench.fake.sessions.lock().unwrap().is_empty());
    assert_eq!(bench.status(id), SyncStatus::NotSent);
}

#[test]
fn the_calendar_follows_what_is_planned_here() {
    let bench = Bench::new();
    let (kept, gone) = (bench.plan("Kept", DAY), bench.plan("Gone", DAY));
    let done = bench.plan("Done", DAY);
    bench.edit(done, |s| s.status = SessionStatus::Done);
    bench.plan("Past", date(2026, 12, 1));
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 2);
    bench.run();
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 0);
    // What the platform is not told of makes no difference.
    bench.edit(kept, |s| s.status = SessionStatus::Skipped);
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 0);
    // Deleted here, it is deleted there; the one that was skipped stays.
    bench.store.write(|w| w.delete(gone)).unwrap();
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.only().title, "Kept");
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 0);
}

#[test]
fn what_was_deleted_here_is_deleted_there_if_it_is_as_it_was() {
    let bench = Bench::new();
    let id = bench.synced();
    let gone = |bench: &Bench| {
        bench
            .store
            .read(|reader| bench.queue.count_deleted(reader))
            .unwrap()
    };
    assert_eq!(gone(&bench), 0);
    bench.store.write(|w| w.delete(id)).unwrap();
    assert_eq!(gone(&bench), 1);
    // Comparing alone does nothing.
    assert_eq!(
        bench
            .queue
            .compare(bench.fake.as_ref(), FIRST, LAST)
            .unwrap(),
        []
    );
    assert_eq!(bench.run(), RunReport::default());
    // It is looked at once more right before.
    assert_eq!(bench.differences(), []);
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    assert_eq!(bench.run().held, 1);
    assert_eq!(bench.fake.only().title, "Theirs");
    let differences = bench.differences();
    assert!(matches!(
        differences[..],
        [Difference::DeletedHere {
            is_changed_there: true,
            ..
        }]
    ));
    bench.fake.edit(|s| s.title = "Long ride".to_owned());
    assert_eq!(bench.differences(), []);

    // One that the platform does not let go is told, and not tried for ever.
    let refused = PlatformError::Refused("it is locked".to_owned());
    bench.fake.log();
    bench.fake.fail(&[Fault::Before(refused)]);
    assert_eq!(bench.run().refused, 1);
    for _ in 0..2 {
        let differences = bench.differences();
        assert!(matches!(
            differences[..],
            [Difference::DeletedHere {
                is_changed_there: false,
                ..
            }]
        ));
        assert_eq!(bench.run(), RunReport::default());
    }
    assert_eq!(bench.fake.log(), ["delete"]);
    // As he says.
    bench.queue.keep_ours(&bench.differences()[0]).unwrap();
    assert_eq!(bench.run().done, 1);
    assert!(bench.fake.sessions.lock().unwrap().is_empty());
}

#[test]
fn a_text_left_to_the_rider_is_not_deleted_unasked() {
    let bench = Bench::new();
    let id = bench.synced();
    bench
        .fake
        .edit(|s| s.description = "his own steps".to_owned());
    bench.queue.take_theirs(&bench.differences()[0]).unwrap();
    assert_eq!(bench.differences(), []);
    bench.store.write(|w| w.delete(id)).unwrap();
    assert!(matches!(
        bench.differences()[..],
        [Difference::DeletedHere { .. }]
    ));
    assert_eq!(bench.run(), RunReport::default());
    assert_eq!(bench.fake.only().description, "his own steps");
}

#[test]
fn what_was_deleted_here_and_changed_there_waits_for_the_rider() {
    for (take_theirs, left) in [(true, 1), (false, 0)] {
        let bench = Bench::new();
        let id = bench.synced();
        // Also if a change of it was on its way.
        bench.edit(id, |s| s.title = "Longer ride".to_owned());
        bench.queue.send_session(id).unwrap();
        bench.store.write(|w| w.delete(id)).unwrap();
        bench.fake.edit(|s| s.title = "Theirs".to_owned());
        assert_eq!(bench.run(), RunReport::default());
        let differences = bench.differences();
        assert!(
            matches!(&differences[..], [Difference::DeletedHere { session, theirs, is_changed_there: true }] if *session == id && theirs.title == "Theirs")
        );
        assert_eq!(bench.differences(), differences);
        bench.run();
        assert!(bench.fake.log().is_empty());

        if take_theirs {
            bench.queue.take_theirs(&differences[0]).unwrap();
        } else {
            bench.queue.keep_ours(&differences[0]).unwrap();
        }
        assert_eq!(bench.differences(), []);
        bench.run();
        assert_eq!(bench.fake.sessions.lock().unwrap().len(), left);
        assert!(
            bench
                .store
                .read(|r| r.all::<SyncState>())
                .unwrap()
                .is_empty()
        );
    }
    // One that is over, or gone there as well, is nobody's business.
    let bench = Bench::new();
    let id = bench.synced();
    bench.store.write(|w| w.delete(id)).unwrap();
    bench.fake.edit(|s| s.date = date(2026, 12, 1));
    assert_eq!(bench.differences(), []);
    assert!(
        bench
            .store
            .read(|r| r.all::<SyncState>())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn what_is_queued_for_one_account_never_reaches_another() {
    let bench = Bench::new();
    let of = |account| {
        let fake = Arc::new(Fake {
            account: Some(account),
            ..Fake::default()
        });
        (fake.clone(), SyncQueue::new(bench.store.clone(), fake))
    };
    let ((first, for_first), (second, for_second)) = (of("a"), of("b"));
    let ride = bench.ride().id;
    let (sent, waiting) = (bench.plan("Sent", DAY), bench.plan("Waiting", DAY));
    for_first.send_session(sent).unwrap();
    for_first.send_ride(ride).unwrap();
    assert_eq!(for_first.run().unwrap().done, 2);
    for_first.send_session(waiting).unwrap();
    first.log();

    for link in [
        EntityLink::Session(sent),
        EntityLink::Session(waiting),
        EntityLink::Ride(ride),
    ] {
        assert_eq!(for_second.status(link).unwrap(), SyncStatus::NotSent);
    }
    assert_eq!(for_second.run().unwrap(), RunReport::default());
    assert_eq!(
        for_second.compare(second.as_ref(), FIRST, LAST).unwrap(),
        []
    );
    assert!(second.log().is_empty());
    // Not even the ride's own files say that it is there.
    for_second.send_ride(ride).unwrap();
    assert_eq!(for_second.run().unwrap().done, 1);
    assert_eq!(second.rides.lock().unwrap().len(), 1);
    // The first one's is as it was.
    assert!(matches!(
        for_first.status(EntityLink::Session(sent)).unwrap(),
        SyncStatus::Done { .. }
    ));
    assert_eq!(for_first.run().unwrap().done, 1);
    assert_eq!(first.log(), ["session Waiting"]);
}

#[test]
fn what_never_left_is_simply_forgotten() {
    let bench = Bench::new();
    let id = bench.plan("Long ride", DAY);
    bench.queue.send_session(id).unwrap();
    bench.queue.withdraw(EntityLink::Session(id)).unwrap();
    assert_eq!(bench.status(id), SyncStatus::NotSent);
    assert_eq!(bench.run(), RunReport::default());
    // One whose answer was lost may be there: it is deleted.
    bench.queue.send_session(id).unwrap();
    bench.fake.fail(&[Fault::After(no_answer())]);
    bench.run();
    bench.store.write(|w| w.delete(id)).unwrap();
    bench.queue.withdraw(EntityLink::Session(id)).unwrap();
    bench.run();
    assert!(bench.fake.sessions.lock().unwrap().is_empty());
}

#[test]
fn a_ride_goes_with_its_session_and_goes_once() {
    let bench = Bench::new();
    let session = bench.synced();
    let ride = bench.ride();
    bench
        .store
        .write(|w| w.fulfil_session(session, ride.id))
        .unwrap();
    let link = EntityLink::Ride(ride.id);
    bench.queue.send_ride(ride.id).unwrap();
    // The answer is lost: the platform knows the file again.
    bench.fake.fail(&[Fault::After(no_answer())]);
    bench.run();
    bench.wait(60);
    assert_eq!(bench.run().done, 1);
    assert!(matches!(
        bench.queue.status(link).unwrap(),
        SyncStatus::Done { .. }
    ));
    let rides = bench.fake.rides.lock().unwrap().clone();
    assert_eq!(rides.len(), 1);
    assert_eq!(rides[0].external_id, format!("coach-ride-{}", ride.id));
    assert_eq!(rides[0].session.as_deref(), Some("e1"));
    let dir = bench.store.ride_dir(&ride.data);
    assert_eq!(rides[0].file, fs::read(dir.fit_path()).unwrap());

    bench.fake.log();
    bench.queue.send_ride(ride.id).unwrap();
    bench.run();
    // Also if the database is lost: the ride's own files know.
    let state = bench
        .store
        .read(|r| r.sync_state("fake", link))
        .unwrap()
        .unwrap();
    bench.store.write(|w| w.delete(state.id)).unwrap();
    bench.queue.send_ride(ride.id).unwrap();
    bench.run();
    assert!(bench.fake.log().is_empty());
    assert!(matches!(
        bench.queue.status(link).unwrap(),
        SyncStatus::Done { .. }
    ));
}

#[test]
fn a_sent_ride_that_cannot_be_noted_in_its_own_files_is_reported() {
    let bench = Bench::new();
    let ride = bench.ride();
    let dir = bench.store.ride_dir(&ride.data);
    let state = dir.path().join("state.json");
    let _ = fs::remove_file(&state);
    fs::create_dir(&state).unwrap();
    bench.queue.send_ride(ride.id).unwrap();
    let report = bench.run();
    assert_eq!(report.done, 1);
    let [said] = &report.unnoted[..] else {
        panic!("{:?}", report.unnoted);
    };
    assert!(
        said.starts_with(&dir.path().display().to_string()),
        "{said}"
    );
}

#[test]
fn a_ride_the_app_recorded_for_a_session_goes_by_the_sessions_name() {
    let bench = Bench::new();
    let session = bench.synced();
    let ride = bench.ride();
    bench
        .store
        .write(|w| w.fulfil_session(session, ride.id))
        .unwrap();
    bench.queue.send_ride(ride.id).unwrap();
    bench.run();
    let log = bench.fake.log();
    assert!(log.iter().any(|line| line == "ride Long ride"), "{log:?}");
}

/// The owner's history came from files of his intervals.icu account.
#[test]
fn a_ride_never_goes_back_to_where_it_came_from() {
    use coach_store::imports::{ImportNote, NOTE_FILE};
    let bench = Bench::new();
    let link = |ride: &Record<Ride>| EntityLink::Ride(ride.id);
    let ride = bench.ride();
    let note = |recorder: &str, came_from: Option<&str>| {
        let note = ImportNote {
            recorder: Some(recorder.to_owned()),
            came_from: came_from.map(str::to_owned),
            ..ImportNote::default()
        };
        let path = bench.store.ride_dir(&ride.data).path().join(NOTE_FILE);
        fs::write(path, serde_json::to_vec(&note).unwrap()).unwrap();
    };
    // Written by it, or fetched from it, whoever recorded it.
    for (recorder, came_from) in [("Fake", None), ("Bryton", Some("fake"))] {
        note(recorder, came_from);
        assert!(!bench.queue.send_ride(ride.id).unwrap());
        assert_eq!(
            bench.queue.status(link(&ride)).unwrap(),
            SyncStatus::NotSent
        );
        assert_eq!(bench.run(), RunReport::default());
    }
    // One that waited already, from before that was known, does not go either.
    note("Bryton", None);
    assert!(bench.queue.send_ride(ride.id).unwrap());
    note("Fake", None);
    assert_eq!(bench.run().refused, 1);
    assert!(bench.fake.log().is_empty() && bench.fake.rides.lock().unwrap().is_empty());
    // A head unit's file may go up.
    note("Bryton", Some("another"));
    assert!(bench.queue.send_ride(ride.id).unwrap());
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.rides.lock().unwrap().len(), 1);
}

#[test]
fn a_ride_without_a_file_is_refused() {
    let bench = Bench::new();
    let ride = bench.ride();
    fs::remove_file(bench.store.ride_dir(&ride.data).fit_path()).unwrap();
    bench.queue.send_ride(ride.id).unwrap();
    assert_eq!(bench.run().refused, 1);
    assert_eq!(
        bench.queue.status(EntityLink::Ride(ride.id)).unwrap(),
        SyncStatus::Refused {
            reason: SyncProblem::saying(ProblemKind::Unsendable, "the ride has no FIT file")
        }
    );
}

#[test]
fn the_same_on_both_sides_is_no_difference() {
    let bench = Bench::new();
    bench.synced();
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.run(), RunReport::default());
}

#[test]
fn a_change_here_is_sent() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.edit(id, |s| s.move_to(date(2026, 12, 27)));
    assert_eq!(bench.differences(), []);
    bench.run();
    assert_eq!(bench.fake.only().date, date(2026, 12, 27));
}

#[test]
fn a_change_there_waits_for_the_rider() {
    let bench = Bench::new();
    let id = bench.synced();
    let there = date(2026, 12, 28);
    bench
        .fake
        .edit(|s| (s.date, s.title) = (there, "Ride with Jan".to_owned()));
    let differences = bench.differences();
    assert!(
        matches!(&differences[..], [Difference::ChangedThere { session, is_text_changed: false, .. }] if *session == id)
    );
    // Nothing happens by itself, however often it is looked at.
    assert_eq!(bench.differences(), differences);
    bench.run();
    assert_eq!(
        (bench.session(id).date, bench.fake.only().date),
        (DAY, there)
    );

    bench.queue.take_theirs(&differences[0]).unwrap();
    let session = bench.session(id);
    assert_eq!(
        (session.date, session.title.as_str()),
        (there, "Ride with Jan")
    );
    assert_eq!(session.moved_from, Some(DAY));
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.run(), RunReport::default());

    // Or ours is put back.
    bench.fake.edit(|s| s.date = date(2027, 6, 1));
    let differences = bench.differences();
    assert_eq!(differences.len(), 1, "also when it was moved far away");
    bench.queue.keep_ours(&differences[0]).unwrap();
    bench.run();
    assert_eq!(bench.fake.only().date, there);
    assert_eq!(bench.differences(), []);
}

#[test]
fn steps_rewritten_there_are_only_replaced_if_the_rider_says_so() {
    // Moved and rewritten there; moved to the same day here, by hand or by taking it over.
    for by_hand in [true, false] {
        let bench = Bench::new();
        let id = bench.synced();
        let day = date(2026, 12, 28);
        let steps = "- 10m 50%";
        bench
            .fake
            .edit(|s| (s.date, s.description) = (day, steps.to_owned()));
        if by_hand {
            bench.edit(id, |s| s.move_to(day));
        } else {
            let differences = bench.differences();
            assert!(matches!(
                differences[0],
                Difference::ChangedThere {
                    is_text_changed: true,
                    ..
                }
            ));
            bench.queue.take_theirs(&differences[0]).unwrap();
            assert_eq!(bench.session(id).date, day);
        }
        for _ in 0..3 {
            let differences = bench.differences();
            assert!(
                matches!(
                    differences[..],
                    [Difference::ChangedThere {
                        is_text_changed: true,
                        ..
                    } | Difference::ChangedBoth {
                        is_text_changed: true,
                        ..
                    }]
                ),
                "{differences:?}"
            );
            bench.run();
            assert_eq!(bench.fake.only().description, steps);
        }
        // Also if it is asked to be sent without having been compared.
        bench.queue.send_session(id).unwrap();
        assert_eq!(bench.run().held, 1);
        assert_eq!(bench.fake.only().description, steps);

        bench.queue.keep_ours(&bench.differences()[0]).unwrap();
        bench.run();
        assert_eq!(bench.fake.only().description, "<p></p>");
        assert_eq!(bench.differences(), []);
    }
}

#[test]
fn after_a_lost_answer_nothing_is_replaced_blind() {
    // What is there is what was sent: nothing is sent again.
    let bench = Bench::new();
    let id = bench.plan("Long ride", DAY);
    bench.queue.send_session(id).unwrap();
    bench.fake.fail(&[Fault::After(no_answer())]);
    bench.run();
    bench.fake.log();
    bench.wait(60);
    assert_eq!(bench.run().done, 1);
    assert!(bench.fake.log().is_empty());
    assert_eq!(bench.differences(), []);

    // It was changed there in between: the rider says what becomes of it.
    let bench = Bench::new();
    let id = bench.plan("Long ride", DAY);
    bench.queue.send_session(id).unwrap();
    bench.fake.fail(&[Fault::After(no_answer())]);
    bench.run();
    bench.fake.edit(|s| s.description = "- 10m 50%".to_owned());
    bench.edit(id, |s| s.title = "Longer ride".to_owned());
    bench.wait(60);
    assert_eq!(bench.run().held, 1);
    assert_eq!(bench.fake.only().description, "- 10m 50%");
    let differences = bench.differences();
    assert!(
        matches!(&differences[..], [Difference::ChangedBoth { session, is_text_changed: true, .. }] if *session == id),
        "{differences:?}"
    );
    bench.run();
    assert_eq!(bench.fake.only().title, "Long ride");
    bench.queue.keep_ours(&differences[0]).unwrap();
    bench.run();
    assert_eq!(bench.fake.only().title, "Longer ride");
    assert_eq!(bench.fake.sessions.lock().unwrap().len(), 1);
}

#[test]
fn an_entry_of_ours_that_nobody_remembers_is_not_replaced_blind() {
    // Left there by the rider, changed there, and wanted here again.
    let bench = Bench::new();
    let id = bench.synced();
    let removal = bench.propose_away(id);
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    bench.queue.take_theirs(&bench.differences()[0]).unwrap();
    bench.store.write(|w| w.undo(removal)).unwrap();
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.run().held, 1);
    assert_eq!(bench.fake.only().title, "Theirs");
    // Ours is what it always was, so it was changed there.
    assert!(matches!(
        bench.differences()[..],
        [Difference::ChangedThere { .. }]
    ));
}

#[test]
fn of_two_changes_the_rider_chooses() {
    for is_queued in [false, true] {
        for take_theirs in [false, true] {
            let bench = Bench::new();
            let id = bench.synced();
            bench.edit(id, |s| s.title = "Ours".to_owned());
            if is_queued {
                // Noted before theirs was changed: held back all the same.
                assert_eq!(bench.differences(), []);
            }
            bench.fake.edit(|s| s.title = "Theirs".to_owned());
            let differences = bench.differences();
            assert!(
                matches!(&differences[..], [Difference::ChangedBoth { theirs, .. }] if theirs.title == "Theirs")
            );
            // Nothing is replaced, however often it is looked at.
            assert_eq!(bench.run(), RunReport::default());
            assert_eq!(bench.differences(), differences);
            assert_eq!(bench.run(), RunReport::default());
            assert_eq!(bench.fake.only().title, "Theirs");

            let title = if take_theirs {
                bench.queue.take_theirs(&differences[0]).unwrap();
                "Theirs"
            } else {
                bench.queue.keep_ours(&differences[0]).unwrap();
                "Ours"
            };
            assert_eq!(bench.differences(), []);
            bench.run();
            let titles = (bench.session(id).title, bench.fake.only().title);
            assert_eq!(titles, (title.to_owned(), title.to_owned()));
            assert_eq!(bench.differences(), []);
        }
    }
}

#[test]
fn only_what_the_rider_was_told_of_is_replaced() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    bench.queue.keep_ours(&bench.differences()[0]).unwrap();
    // Changed once more before ours is sent.
    bench.fake.edit(|s| s.title = "Theirs again".to_owned());
    assert!(matches!(
        bench.differences()[..],
        [Difference::ChangedBoth { .. }]
    ));
    bench.run();
    assert_eq!(bench.fake.only().title, "Theirs again");
    assert_eq!(bench.session(id).title, "Long ride");
}

#[test]
fn what_was_deleted_there() {
    let bench = Bench::new();
    let id = bench.synced();
    let remote_id = Some(bench.fake.only().id);
    let deleted = [Difference::DeletedThere {
        session: id,
        remote_id,
    }];
    bench.fake.sessions.lock().unwrap().clear();
    assert_eq!(bench.differences(), deleted);
    // Also when it is changed here: it does not come back by itself.
    bench.edit(id, |s| s.title = "Still on".to_owned());
    assert_eq!(bench.differences(), deleted);
    assert_eq!(bench.run(), RunReport::default());
    bench.queue.keep_ours(&deleted[0]).unwrap();
    assert_eq!(bench.differences(), []);
    bench.run();
    assert_eq!(bench.fake.only().title, "Still on");
    // Or it goes here too.
    bench.fake.sessions.lock().unwrap().clear();
    bench.queue.take_theirs(&bench.differences()[0]).unwrap();
    assert!(bench.store.read(|r| r.find(id)).unwrap().is_none());
    assert_eq!(bench.differences(), []);
}

#[test]
fn a_change_of_the_workout_is_a_change() {
    let bench = Bench::new();
    let id = bench.synced();
    let workout =
        Workout::new("W").step(Step::new(Duration::from_secs(600), Target::percent(60.0)));
    bench.edit(id, |s| s.workout = Some(workout.into()));
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
}

#[test]
fn what_is_not_wanted_waits_and_a_comparison_notes_nothing() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.edit(id, |s| s.title = "Ours".to_owned());
    let compared = bench.queue.compare(bench.fake.as_ref(), FIRST, LAST);
    assert_eq!(compared.unwrap(), []);
    let status = || bench.queue.status(EntityLink::Session(id)).unwrap();
    assert!(matches!(status(), SyncStatus::Done { .. }));
    bench.queue.send_session(id).unwrap();
    let report = bench
        .queue
        .run_only(|entity| !matches!(entity, EntityLink::Session(_)));
    assert_eq!(report.unwrap(), RunReport::default());
    assert!(matches!(status(), SyncStatus::Waiting { .. }));
    bench.run();
    assert_eq!(bench.fake.only().title, "Ours");
}

#[test]
fn day_and_name_given_by_hand_as_they_are_there_are_no_conflict() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    bench.edit(id, |s| s.title = "Theirs".to_owned());
    assert_eq!(bench.differences(), []);
}

#[test]
fn what_changes_there_after_the_comparison_is_not_overwritten() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.edit(id, |s| s.title = "Ours".to_owned());
    assert_eq!(bench.differences(), []);
    // It waits to be sent when it is changed there.
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    let held = RunReport {
        held: 1,
        ..RunReport::default()
    };
    assert_eq!(bench.run(), held);
    assert_eq!(bench.fake.only().title, "Theirs");
    let differences = bench.differences();
    assert!(matches!(differences[..], [Difference::ChangedBoth { .. }]));
    assert_eq!(bench.run(), RunReport::default());
    bench.queue.keep_ours(&differences[0]).unwrap();
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.only().title, "Ours");

    // The same before it is deleted.
    bench.store.write(|w| w.delete(id)).unwrap();
    assert_eq!(bench.differences(), []);
    bench.fake.edit(|s| s.title = "Theirs again".to_owned());
    assert_eq!(bench.run(), held);
    let differences = bench.differences();
    assert!(matches!(differences[..], [Difference::DeletedHere { .. }]));
    bench.queue.keep_ours(&differences[0]).unwrap();
    assert_eq!(bench.run().done, 1);
    assert!(bench.fake.sessions.lock().unwrap().is_empty());
}

#[test]
fn a_test_session_goes_there_as_the_test_the_rider_has_chosen() {
    let bench = Bench::new();
    let session = PlannedSession {
        test: Some(PlannedTest::Ftp),
        notes: "After an easy day.".to_owned(),
        ..PlannedSession::new(DAY, "FTP test")
    };
    let insert = |w: &mut coach_store::Writer<'_>| w.insert(Source::User, session.clone());
    bench.store.write(insert).unwrap();
    let choose = |protocol: &str| {
        let value = SettingValue::Text(protocol.to_owned());
        let set = |w: &mut coach_store::Writer<'_>| {
            w.set_setting(Source::User, FTP_TEST.spec.key, &value)
        };
        bench.store.write(set).unwrap();
    };
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
    assert_eq!(bench.run().done, 1);
    let told = |bench: &Bench| bench.fake.workouts.lock().unwrap().pop().unwrap();
    assert_eq!(told(&bench).as_deref(), Some("Ramp test"));
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.run(), RunReport::default());
    // Another choice is a change of the session, and the same choice again is none.
    choose("ramp");
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 0);
    choose("twenty_minutes");
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.run().done, 1);
    assert_eq!(told(&bench).as_deref(), Some("20-minute test"));
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.fake.sessions.lock().unwrap().len(), 1);
}

#[test]
fn a_change_goes_there_with_the_time_of_day_that_is_there() {
    let bench = Bench::new();
    let id = bench.synced();
    let evening = jiff::civil::time(18, 30, 0, 0);
    bench.fake.edit(|entry| entry.starts_at = evening);
    bench.edit(id, |session| session.title = "Easy ride".to_owned());
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
    assert_eq!(bench.run().done, 1);
    let there = bench.fake.only();
    assert_eq!((&*there.title, there.starts_at), ("Easy ride", evening));
}

// ---- Rides that are there another way ------------------------------------------------

/// A ride of a minute that the platform lists.
fn listed(id: &str, start: &str, external_id: Option<&str>) -> RemoteActivity {
    RemoteActivity {
        id: id.to_owned(),
        started_at: start.parse().unwrap(),
        content: ActivityContent::Open {
            name: "Ride".to_owned(),
            is_ride: true,
            external_id: external_id.map(str::to_owned),
            elapsed_s: Some(60),
        },
    }
}

/// One that came through Strava: its start is all there is.
fn withheld(id: &str, start: &str) -> RemoteActivity {
    RemoteActivity {
        content: ActivityContent::Withheld,
        ..listed(id, start, None)
    }
}

impl Bench {
    fn lists(&self, rides: &[RemoteActivity]) {
        *self.fake.listed.lock().unwrap() = Some(rides.to_vec());
    }

    /// Looks as the app does now and then.
    fn look(&self) -> usize {
        let days = (date(2026, 11, 24), FIRST);
        let theirs = self.fake.activities(days.0, days.1).unwrap();
        self.fake.log();
        self.queue.note_rides(&theirs, days.0, days.1).unwrap()
    }

    fn ride_state(&self, ride: &Record<Ride>) -> Option<SyncState> {
        let entity = EntityLink::Ride(ride.id);
        let state = self
            .store
            .read(|r| r.sync_state(self.queue.key(), entity))
            .unwrap();
        state.map(|state| state.data)
    }

    fn ride_status(&self, ride: &Record<Ride>) -> SyncStatus {
        self.queue.status(EntityLink::Ride(ride.id)).unwrap()
    }

    /// What it is called there.
    fn name_there(&self, ride: &Record<Ride>) -> Option<String> {
        self.ride_state(ride)?.remote_id
    }

    /// The rider says that it is not to go there, as the app notes it.
    fn decline(&self, ride: &Record<Ride>) {
        let state = SyncState {
            target: self.queue.key().to_owned(),
            entity: EntityLink::Ride(ride.id),
            remote_id: None,
            content_hash: None,
            last_sync: None,
            told: None,
            pending: None,
            upload: None,
            last_error: None,
        };
        self.store.write(|w| w.set_sync_state(state)).unwrap();
    }

    fn sent(&self) -> usize {
        self.fake.rides.lock().unwrap().len()
    }
}

#[test]
fn a_ride_that_is_there_already_is_known_and_never_sent() {
    for there in [
        listed("i1", "2026-12-24T09:00:03", None),
        withheld("77", "2026-12-24T08:58:00"),
    ] {
        let mut bench = Bench::new();
        let ride = bench.ride();
        bench.lists(&[]);
        assert_eq!((bench.look(), bench.ride_state(&ride)), (0, None));
        bench.lists(std::slice::from_ref(&there));
        assert_eq!(bench.look(), 1);
        assert_eq!(bench.ride_status(&ride), SyncStatus::Found);
        assert_eq!(bench.name_there(&ride), Some(there.id));
        // Known, also after a restart: nothing goes there, whoever asks for it.
        bench.restart();
        assert!(bench.queue.send_ride(ride.id).unwrap());
        assert_eq!((bench.look(), bench.run().done), (0, 0));
        assert_eq!(bench.ride_status(&ride), SyncStatus::Found);
        assert_eq!(bench.sent(), 0);
        // Nor once whatever waits for the account is taken back.
        bench.queue.take_back_all().unwrap();
        bench.queue.withdraw(EntityLink::Ride(ride.id)).unwrap();
        assert_eq!(bench.ride_status(&ride), SyncStatus::Found);
    }
}

#[test]
fn a_ride_that_waits_is_looked_for_before_it_is_sent() {
    let bench = Bench::new();
    let ride = bench.ride();
    // Saved without a connection, and meanwhile uploaded by hand.
    bench.queue.send_ride(ride.id).unwrap();
    bench.lists(&[listed("i1", "2026-12-24T09:00:00", None)]);
    bench.fake.fail(&[offline()]);
    assert_eq!(bench.run().halt, Some(Halt::Offline));
    assert!(matches!(
        bench.ride_status(&ride),
        SyncStatus::Waiting { problem: Some(problem), .. } if problem.said == "no network"
    ));
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.log(), ["look", "look"]);
    let at = bench.now();
    assert_eq!(bench.ride_status(&ride), SyncStatus::Found);
    assert_eq!(bench.name_there(&ride).as_deref(), Some("i1"));

    // And one that is not there goes, after the same look.
    let other = bench.ride_at("2026-12-24T11:00:00Z");
    bench.queue.send_ride(other.id).unwrap();
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.log(), ["look", "ride Free ride"]);
    assert_eq!(bench.ride_status(&other), SyncStatus::Done { at });
}

#[test]
fn a_ride_whose_answer_was_lost_is_not_there_twice() {
    let bench = Bench::new();
    let ride = bench.ride();
    bench.lists(&[]);
    bench.queue.send_ride(ride.id).unwrap();
    // The look goes well, and the answer to the ride gets lost.
    let lost = [Fault::Nothing, Fault::After(no_answer())];
    bench.fake.fail(&lost);
    assert_eq!((bench.run().failed, bench.sent()), (1, 1));
    // It is not listed yet: sent again, and the platform knows the file.
    bench.wait(120);
    bench.fake.fail(&lost);
    assert_eq!((bench.run().failed, bench.sent()), (1, 1));
    assert_eq!(bench.fake.log(), ["look", "ride Free ride"].repeat(2));
    // Then it is, under our name: so it was the app that sent it.
    let name = format!("coach-ride-{}", ride.id);
    bench.lists(&[listed("i9", "2026-12-24T09:00:00", Some(&name))]);
    bench.wait(600);
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.log(), ["look"]);
    let at = bench.now();
    assert_eq!(bench.ride_status(&ride), SyncStatus::Done { at });
    assert_eq!(bench.name_there(&ride).as_deref(), Some("i9"));
    assert_eq!(bench.sent(), 1);

    // One that was sent a moment ago and is not listed yet stays sent.
    let next = bench.ride_at("2026-12-24T11:00:00Z");
    bench.queue.send_ride(next.id).unwrap();
    assert_eq!(bench.run().done, 1);
    let sent = bench.ride_state(&next);
    assert_eq!(bench.look(), 0);
    bench.queue.send_ride(next.id).unwrap();
    assert_eq!((bench.run().done, bench.ride_state(&next)), (0, sent));
}

#[test]
fn what_was_sent_keeps_its_name_when_a_copy_turns_up() {
    let bench = Bench::new();
    let ride = bench.ride();
    // Another right after it: the copy is not taken for that one.
    let next = bench.ride_at("2026-12-24T09:02:00Z");
    bench.lists(&[]);
    bench.queue.send_ride(ride.id).unwrap();
    bench.run();
    let sent = bench.ride_state(&ride).unwrap();
    assert_eq!(sent.remote_id.as_deref(), Some("r1"));
    let copy = withheld("77", "2026-12-24T09:00:01");
    let name = format!("coach-ride-{}", ride.id);
    for theirs in [
        vec![copy.clone()],
        vec![copy, listed("r1", "2026-12-24T09:00:00", Some(&name))],
    ] {
        bench.lists(&theirs);
        assert_eq!(bench.look(), 0);
        assert_eq!(bench.ride_state(&ride), Some(sent.clone()));
        assert_eq!(bench.ride_state(&next), None);
    }
    // Not even if the rider has the copy's file taken in, which turns out to be this ride.
    bench.queue.came_from_there(ride.id, "77").unwrap();
    assert_eq!(bench.ride_state(&ride), Some(sent));
}

#[test]
fn one_ride_there_is_not_two_here() {
    let bench = Bench::new();
    let (first, second) = (bench.ride(), bench.ride_at("2026-12-24T09:03:00Z"));
    for ride in [&first, &second] {
        bench.queue.send_ride(ride.id).unwrap();
    }
    bench.lists(&[withheld("77", "2026-12-24T09:02:50")]);
    assert_eq!(bench.run().done, 2);
    // It is the nearer one's; the other goes there.
    assert_eq!(bench.name_there(&second).as_deref(), Some("77"));
    assert_eq!(bench.name_there(&first).as_deref(), Some("r1"));
    assert_eq!((bench.look(), bench.sent()), (0, 1));
}

#[test]
fn a_no_stays_a_no() {
    let bench = Bench::new();
    let (ride, next) = (bench.ride(), bench.ride_at("2026-12-24T09:02:00Z"));
    bench.decline(&ride);
    let declined = bench.ride_state(&ride);
    bench.lists(&[listed("i1", "2026-12-24T09:00:00", None)]);
    assert_eq!(bench.look(), 0);
    assert_eq!(bench.ride_state(&ride), declined);
    assert_eq!(bench.ride_status(&ride), SyncStatus::NotSent);
    // It is that ride all the same, and not the one after it.
    assert_eq!(bench.ride_state(&next), None);

    // Said while it is looked: neither sent nor noted.
    let other = bench.ride_at("2026-12-24T11:00:00Z");
    bench.queue.send_ride(other.id).unwrap();
    for theirs in [vec![listed("i2", "2026-12-24T11:00:00", None)], Vec::new()] {
        bench.lists(&theirs);
        bench.queue.send_ride(other.id).unwrap();
        let (store, mut state) = (bench.store.clone(), bench.ride_state(&other).unwrap());
        state.pending = None;
        *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
            store.write(|w| w.set_sync_state(state)).unwrap();
        }));
        bench.run();
        assert_eq!(bench.ride_status(&other), SyncStatus::NotSent);
        assert_eq!((bench.name_there(&other), bench.sent()), (None, 0));
    }
}

#[test]
fn a_ride_that_was_refused_and_is_there_is_there() {
    let bench = Bench::new();
    let ride = bench.ride();
    bench.lists(&[]);
    bench.queue.send_ride(ride.id).unwrap();
    let refused = Fault::Before(PlatformError::Refused("no".to_owned()));
    bench.fake.fail(&[Fault::Nothing, refused]);
    assert_eq!(bench.run().refused, 1);
    bench.lists(&[listed("i1", "2026-12-24T09:00:00", None)]);
    assert_eq!(bench.look(), 1);
    assert_eq!(bench.ride_status(&ride), SyncStatus::Found);
}

#[test]
fn a_ride_that_is_gone_there_can_be_sent_again() {
    let bench = Bench::new();
    let (ride, sent) = (bench.ride(), bench.ride_at("2026-12-24T11:00:00Z"));
    bench.lists(&[]);
    bench.queue.send_ride(sent.id).unwrap();
    bench.run();
    // Strava's copy, which he deletes there.
    bench.lists(&[withheld("77", "2026-12-24T09:00:00")]);
    assert_eq!(bench.look(), 1);
    // Other days say nothing of it.
    let before = date(2026, 12, 23);
    let looked = bench.queue.note_rides(&[], date(2026, 11, 24), before);
    assert_eq!(looked.unwrap(), 0);
    assert_eq!(bench.name_there(&ride).as_deref(), Some("77"));
    bench.lists(&[]);
    assert_eq!(bench.look(), 0);
    assert_eq!(bench.ride_state(&ride), None);
    // What the app has sent is not sent again because it is not listed.
    assert!(matches!(bench.ride_status(&sent), SyncStatus::Done { .. }));
    // In the place of one there may come another.
    bench.lists(&[withheld("78", "2026-12-24T09:00:00")]);
    assert_eq!(bench.look(), 1);
    bench.lists(&[listed("i1", "2026-12-24T09:00:00", None)]);
    assert_eq!(bench.look(), 1);
    assert_eq!(bench.name_there(&ride).as_deref(), Some("i1"));
}

#[test]
fn a_ride_that_was_deleted_here_is_not_noted() {
    let bench = Bench::new();
    let gone = Id::<Ride>::derived(bench.now(), "gone");
    // Neither as itself nor as another that was ridden then.
    let ride = bench.ride();
    let name = format!("coach-ride-{gone}");
    bench.lists(&[listed("i1", "2026-12-24T09:00:00", Some(&name))]);
    assert_eq!(bench.look(), 0);
    assert_eq!(bench.ride_state(&ride), None);
}

fn felt(feel: impl Into<Option<u8>>, exertion: impl Into<Option<u8>>) -> Annotations {
    Annotations {
        feel: feel.into(),
        exertion: exertion.into(),
        description: None,
    }
}

fn noted(note: &str) -> Annotations {
    Annotations {
        description: Some(note.to_owned()),
        ..Annotations::default()
    }
}

impl Bench {
    /// The rider says how a ride felt, as the app notes it.
    fn rate(&self, ride: &Record<Ride>, said: Annotations) -> bool {
        let mut annotations = self.said(ride);
        annotations.feel = said.feel;
        annotations.rpe = said.exertion;
        self.store
            .write(|w| w.annotate_ride(ride.id, annotations))
            .unwrap();
        self.queue.send_annotations(ride.id).unwrap()
    }

    /// The rider writes a note on a ride.
    fn write(&self, ride: &Record<Ride>, note: &str) -> bool {
        let mut annotations = self.said(ride);
        note.clone_into(&mut annotations.note);
        self.store
            .write(|w| w.annotate_ride(ride.id, annotations))
            .unwrap();
        self.queue.send_annotations(ride.id).unwrap()
    }

    fn said(&self, ride: &Record<Ride>) -> RideAnnotations {
        self.store
            .read(|r| r.get(ride.id))
            .unwrap()
            .data
            .annotations
    }

    fn annotation_status(&self, ride: &Record<Ride>) -> AnnotationStatus {
        let state = self.ride_state(ride);
        AnnotationStatus::of(state.as_ref(), &self.said(ride))
    }

    /// A ride that has gone there, nothing said of it.
    fn sent_ride(&self) -> Record<Ride> {
        let ride = self.ride();
        self.queue.send_ride(ride.id).unwrap();
        assert_eq!(self.run().done, 1);
        self.fake.log();
        ride
    }

    fn told(&self) -> Vec<Annotations> {
        let told = std::mem::take(&mut *self.fake.told.lock().unwrap());
        told.into_iter()
            .inspect(|(id, _)| assert_eq!(id, "r1"))
            .map(|(_, said)| said)
            .collect()
    }

    fn there(&self) -> Annotations {
        self.fake.felt.lock().unwrap()["r1"].clone()
    }

    fn put_there(&self, said: Annotations) {
        self.fake.felt.lock().unwrap().insert("r1".to_owned(), said);
    }
}

#[test]
fn how_it_felt_goes_with_the_ride_when_it_is_known_by_then() {
    let bench = Bench::new();
    let ride = bench.ride();
    // Nothing is noted of a ride that is not there.
    assert!(!bench.rate(&ride, felt(2, 6)));
    assert_eq!(bench.annotation_status(&ride), AnnotationStatus::Nothing);
    bench.queue.send_ride(ride.id).unwrap();
    assert_eq!(bench.run().done, 2);
    assert_eq!(bench.fake.log(), ["ride Free ride", "felt r1", "say r1"]);
    assert_eq!(bench.told(), [felt(2, 6)]);
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
}

#[test]
fn how_it_felt_is_sent_when_it_is_said_later_and_again_when_it_changes() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    assert!(bench.rate(&ride, felt(2, None)));
    assert_eq!(
        bench.annotation_status(&ride),
        AnnotationStatus::Waiting { problem: None }
    );
    // The ride itself is there all along.
    assert!(matches!(bench.ride_status(&ride), SyncStatus::Done { .. }));
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.told(), [felt(2, None)]);
    // The exertion later: only what is new is set.
    assert!(bench.rate(&ride, felt(2, 7)));
    bench.run();
    assert_eq!(bench.told(), [felt(None, 7)]);
    // Changed: what the app set itself is replaced.
    assert!(bench.rate(&ride, felt(4, 7)));
    bench.run();
    assert_eq!(bench.told(), [felt(4, None)]);
    assert_eq!(bench.there(), felt(4, 7));
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
    assert_eq!(bench.sent(), 1);
}

#[test]
fn what_was_told_is_not_told_twice() {
    let mut bench = Bench::new();
    let ride = bench.sent_ride();
    bench.rate(&ride, felt(2, 6));
    bench.run();
    bench.fake.log();
    bench.restart();
    assert!(!bench.rate(&ride, felt(2, 6)));
    bench.queue.send_ride(ride.id).unwrap();
    assert_eq!(bench.run().done, 0);
    assert!(bench.fake.log().is_empty());
}

#[test]
fn another_answer_there_is_kept_and_told_of() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.put_there(felt(4, None));
    bench.rate(&ride, felt(2, 6));
    bench.run();
    // Only the one of which there was nothing there.
    assert_eq!(bench.told(), [felt(None, 6)]);
    assert_eq!(bench.there(), felt(4, 6));
    assert_eq!(
        bench.annotation_status(&ride),
        AnnotationStatus::Kept(felt(4, None))
    );
    assert!(matches!(bench.ride_status(&ride), SyncStatus::Done { .. }));
    // Changed there after the app set it: that is his, too.
    bench.put_there(felt(4, 9));
    bench.rate(&ride, felt(2, 5));
    bench.run();
    assert_eq!(bench.told(), []);
    assert_eq!(bench.there(), felt(4, 9));
    assert_eq!(
        bench.annotation_status(&ride),
        AnnotationStatus::Kept(felt(4, 9))
    );
    // Until he says the same here.
    bench.rate(&ride, felt(4, 9));
    bench.run();
    assert_eq!(bench.told(), []);
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
}

#[test]
fn the_same_answer_there_already_sends_nothing() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.put_there(felt(2, 6));
    bench.rate(&ride, felt(2, 6));
    bench.run();
    assert_eq!(bench.fake.log(), ["felt r1"]);
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
    // It was not the app that set it, so another one does not replace it.
    bench.rate(&ride, felt(3, 6));
    bench.run();
    assert_eq!(bench.told(), []);
}

#[test]
fn what_is_cleared_here_is_not_cleared_there() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.rate(&ride, felt(2, 6));
    bench.run();
    bench.fake.log();
    bench.told();
    assert!(!bench.rate(&ride, felt(None, None)));
    assert_eq!(bench.run().done, 0);
    assert!(bench.fake.log().is_empty());
    assert_eq!(bench.there(), felt(2, 6));
    assert_eq!(bench.annotation_status(&ride), AnnotationStatus::Nothing);
    // Said anew, it replaces what the app had set.
    assert!(bench.rate(&ride, felt(5, None)));
    bench.run();
    assert_eq!(bench.told(), [felt(5, None)]);
}

#[test]
fn a_ride_that_was_there_already_is_told_how_it_felt() {
    // Found before he has said anything, and after.
    for is_said_first in [false, true] {
        let bench = Bench::new();
        let ride = bench.ride();
        if is_said_first {
            bench.rate(&ride, felt(2, 6));
        }
        bench.lists(&[listed("r1", "2026-12-24T09:00:03", None)]);
        assert_eq!(bench.look(), 1);
        if !is_said_first {
            assert!(bench.rate(&ride, felt(2, 6)));
        }
        assert_eq!(bench.run().done, 1);
        assert_eq!(bench.told(), [felt(2, 6)]);
        assert_eq!(bench.ride_status(&ride), SyncStatus::Found);
        assert_eq!(bench.sent(), 0);
    }
    // And one that is found by the look right before it is sent.
    let bench = Bench::new();
    let ride = bench.ride();
    bench.rate(&ride, felt(1, None));
    bench.lists(&[listed("r1", "2026-12-24T09:00:03", None)]);
    bench.queue.send_ride(ride.id).unwrap();
    assert_eq!(bench.run().done, 2);
    assert_eq!(bench.told(), [felt(1, None)]);
    assert_eq!(bench.sent(), 0);
}

#[test]
fn how_it_felt_waits_offline_and_is_sent_after_a_restart() {
    let mut bench = Bench::new();
    let ride = bench.sent_ride();
    bench.rate(&ride, felt(2, 6));
    bench.fake.fail(&[offline()]);
    assert_eq!(bench.run().halt, Some(Halt::Offline));
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Waiting { problem: Some(_) }
    ));
    bench.restart();
    // A fault of the server: it waits for its time.
    bench.fake.fail(&[
        Fault::Nothing,
        Fault::Before(PlatformError::ServerFault(500)),
    ]);
    assert_eq!(bench.run().failed, 1);
    assert_eq!(bench.run().done, 0);
    bench.wait(61);
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.told(), [felt(2, 6)]);
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
}

#[test]
fn after_a_lost_answer_the_apps_own_value_is_still_its_own() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.rate(&ride, felt(2, None));
    bench
        .fake
        .fail(&[Fault::Nothing, Fault::After(no_answer())]);
    assert_eq!(bench.run().failed, 1);
    bench.told();
    // He says otherwise before it is tried again.
    bench.rate(&ride, felt(3, None));
    bench.run();
    assert_eq!(bench.told(), [felt(3, None)]);
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
}

#[test]
fn what_is_said_while_it_is_under_way_is_sent_after_it() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.rate(&ride, felt(2, None));
    let (store, queue, id) = (bench.store.clone(), bench.queue.clone(), ride.id);
    *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
        let annotations = RideAnnotations {
            feel: Some(3),
            ..RideAnnotations::default()
        };
        store.write(|w| w.annotate_ride(id, annotations)).unwrap();
        queue.send_annotations(id).unwrap();
    }));
    bench.run();
    bench.run();
    assert_eq!(bench.there(), felt(3, None));
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
}

#[test]
fn a_refusal_is_of_how_it_felt_and_not_of_the_ride() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.rate(&ride, felt(2, None));
    let refused = PlatformError::Refused("no".to_owned());
    bench.fake.fail(&[Fault::Before(refused)]);
    assert_eq!(bench.run().refused, 1);
    assert_eq!(
        bench.annotation_status(&ride),
        AnnotationStatus::Refused {
            reason: SyncProblem::saying(ProblemKind::Refused, "no")
        }
    );
    assert!(matches!(bench.ride_status(&ride), SyncStatus::Done { .. }));
    // Said again, it is tried again.
    assert!(bench.rate(&ride, felt(2, None)));
    bench.run();
    assert!(matches!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(_)
    ));
}

struct NoKeeper;

impl TokenKeeper for NoKeeper {
    fn keep(&self, _: &Tokens) -> std::io::Result<()> {
        Ok(())
    }

    fn refused(&self) {}
}

/// A link that is asked nothing.
fn linked_strava() -> Strava {
    let application = Application::new("1", &Secret::new("s")).unwrap();
    let tokens = Tokens {
        access: Secret::new("a"),
        expires_at: 0,
        refresh: Secret::new("r"),
    };
    Strava::new(
        Setup::default(),
        application,
        tokens,
        false,
        Arc::new(NoKeeper),
        Arc::new(|| 0),
    )
}

#[test]
fn strava_is_told_nothing_of_how_it_felt() {
    let bench = Bench::new();
    let ride = bench.ride();
    let strava = Arc::new(linked_strava());
    assert!(strava.annotation_target().is_none());
    let queue = SyncQueue::new(bench.store.clone(), strava);
    // Also of a ride that is there.
    queue.came_from_there(ride.id, "1").unwrap();
    assert!(!bench.rate(&ride, felt(2, 6)));
    assert!(!bench.write(&ride, "Legs fine"));
    assert!(!queue.send_annotations(ride.id).unwrap());
    assert_eq!(queue.run().unwrap(), RunReport::default());
}

#[test]
fn a_note_written_after_the_ride_has_gone_is_sent_and_again_when_it_changes() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    assert!(bench.write(&ride, "Legs fine\n"));
    bench.run();
    assert_eq!(bench.told(), [noted("Legs fine")]);
    assert_eq!(
        bench.annotation_status(&ride),
        AnnotationStatus::Told(noted("Legs fine"))
    );
    assert!(bench.write(&ride, "Legs heavy"));
    // In the same pass as how it felt, in one change.
    bench.rate(&ride, felt(4, None));
    bench.run();
    let both = Annotations {
        feel: Some(4),
        ..noted("Legs heavy")
    };
    assert_eq!(bench.told(), std::slice::from_ref(&both));
    assert_eq!(bench.there(), both);
}

#[test]
fn the_note_that_went_with_the_upload_is_the_apps_own() {
    for is_lost in [false, true] {
        let bench = Bench::new();
        let ride = bench.ride();
        bench.write(&ride, "Before");
        bench.queue.send_ride(ride.id).unwrap();
        if is_lost {
            bench.fake.fail(&[Fault::After(no_answer())]);
            assert_eq!(bench.run().failed, 1);
            bench.wait(61);
            bench.lists(&[listed(
                "r1",
                "2026-12-24T09:00:00",
                Some(&format!("coach-ride-{}", ride.id)),
            )]);
        }
        bench.run();
        // Nothing to say again.
        assert_eq!(bench.told(), []);
        assert!(bench.write(&ride, "After"));
        bench.run();
        assert_eq!(bench.told(), [noted("After")], "lost: {is_lost}");
    }
}

#[test]
fn a_description_changed_there_is_kept_and_told_of() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.write(&ride, "Legs fine");
    bench.run();
    bench.told();
    bench.put_there(noted("Written there"));
    bench.write(&ride, "Legs heavy");
    bench.run();
    assert_eq!(bench.told(), []);
    assert_eq!(bench.there(), noted("Written there"));
    assert_eq!(
        bench.annotation_status(&ride),
        AnnotationStatus::Kept(noted("Written there"))
    );
    assert!(matches!(bench.ride_status(&ride), SyncStatus::Done { .. }));
}

#[test]
fn a_note_cleared_here_clears_nothing_there() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.write(&ride, "Legs fine");
    bench.run();
    bench.told();
    bench.fake.log();
    assert!(!bench.write(&ride, "  "));
    assert_eq!(bench.run().done, 0);
    assert!(bench.fake.log().is_empty());
    assert_eq!(bench.there(), noted("Legs fine"));
}

#[test]
fn a_note_never_goes_to_a_ride_that_was_only_found_there() {
    let bench = Bench::new();
    let ride = bench.ride();
    bench.write(&ride, "Legs fine");
    bench.lists(&[listed("r1", "2026-12-24T09:00:03", None)]);
    assert_eq!(bench.look(), 1);
    assert!(!bench.write(&ride, "Legs heavy"));
    assert_eq!(bench.run().done, 0);
    assert_eq!(bench.annotation_status(&ride), AnnotationStatus::Nothing);
    // How it felt does go, without the note.
    assert!(bench.rate(&ride, felt(2, None)));
    bench.run();
    assert_eq!(bench.told(), [felt(2, None)]);
}

/// A plan of one week with a session on Saturday, imported and so not followed.
fn one_week(bench: &Bench) -> Id<Plan> {
    let file = PlanFile::from_json(
        r#"{"format": "coach-plan", "version": 2, "name": "P", "weeks": 1,
            "sessions": [{"week": 1, "day": "saturday", "title": "Long ride", "duration_s": 3600}]}"#,
    )
    .unwrap();
    let imported = bench.store.write(|w| w.import_plan(Source::User, &file));
    imported.unwrap().plan
}

/// The Monday of the week of the first day.
const MONDAY: Date = date(2026, 12, 21);

#[test]
fn only_a_followed_plan_is_mirrored_and_stopping_takes_it_away() {
    let bench = Bench::new();
    let plan = one_week(&bench);
    // Written, and not on the calendar: there is nothing to send.
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 0);
    bench.store.write(|w| w.follow(plan, MONDAY, 1)).unwrap();
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.only().title, "Long ride");

    bench.store.write(|w| w.stop(plan)).unwrap();
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.run().done, 1);
    assert!(bench.fake.sessions.lock().unwrap().is_empty());
}

/// Follows a plan, sends it, stops it by a proposal and takes that back while the removal
/// still waits. `looks_first`: the calendar is gone through again before it is run.
fn a_stop_taken_back(looks_first: bool) {
    let bench = Bench::new();
    let plan = one_week(&bench);
    bench.store.write(|w| w.follow(plan, MONDAY, 1)).unwrap();
    bench.queue.send_calendar(FIRST, LAST).unwrap();
    bench.run();
    bench.fake.log();

    let draft = Draft {
        changes: vec![Change::StopPlan {
            id: plan,
            revision: None,
        }],
        reason: "Rest.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let stop = bench.store.write(|w| {
        let made = w.propose(Source::Coach, draft)?;
        w.accept(made.id, "")
    });
    // Noted, and not carried out yet.
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 1);
    bench.store.write(|w| w.undo(stop.unwrap().id)).unwrap();
    if looks_first {
        bench.queue.send_calendar(FIRST, LAST).unwrap();
    }
    bench.run();
    assert_eq!(bench.fake.log(), Vec::<String>::new());
    assert_eq!(bench.fake.only().title, "Long ride");
    assert_eq!(bench.queue.send_calendar(FIRST, LAST).unwrap(), 0);
}

#[test]
fn a_stop_taken_back_leaves_what_is_there() {
    a_stop_taken_back(true);
}

#[test]
fn a_stop_taken_back_leaves_what_is_there_also_before_the_calendar_is_looked_at() {
    a_stop_taken_back(false);
}

// ---- A word of the rider's while the two sides are compared ---------------------------

impl Bench {
    /// The first half of a comparison: both sides are read. What the rider does before
    /// [`Bench::noted`] falls while it is under way.
    fn compared(&self) -> Vec<Difference> {
        self.queue.compare(self.fake.as_ref(), FIRST, LAST).unwrap()
    }

    /// The second half: what is to be sent is noted by what was found.
    fn noted(&self, found: &[Difference]) {
        self.queue.send_calendar_but(FIRST, LAST, found).unwrap();
    }

    fn is_waiting(&self, id: Id<PlannedSession>) -> bool {
        matches!(self.status(id), SyncStatus::Waiting { .. })
    }
}

#[test]
fn what_the_rider_keeps_while_the_sides_are_compared_is_sent() {
    let changed_there: fn(&Bench, Id<PlannedSession>) =
        |bench, _| bench.fake.edit(|s| s.title = "Theirs".to_owned());
    let changed_on_both: fn(&Bench, Id<PlannedSession>) = |bench, id| {
        bench.edit(id, |s| s.title = "Ours".to_owned());
        bench.fake.edit(|s| s.title = "Theirs".to_owned());
    };
    let deleted_there: fn(&Bench, Id<PlannedSession>) =
        |bench, _| bench.fake.sessions.lock().unwrap().clear();
    for differ in [changed_there, changed_on_both, deleted_there] {
        let bench = Bench::new();
        let id = bench.synced();
        differ(&bench, id);
        let shown = bench.differences();
        assert_eq!(shown.len(), 1);
        // The next comparison is under way when he says to keep his.
        let found = bench.compared();
        bench.queue.keep_ours(&shown[0]).unwrap();
        bench.noted(&found);
        assert!(bench.is_waiting(id), "{shown:?}: {:?}", bench.status(id));
        assert_eq!(bench.run().done, 1);
        assert_eq!(bench.fake.only().title, bench.session(id).title);
        assert_eq!(bench.differences(), []);
    }
}

#[test]
fn what_the_rider_keeps_is_asked_again_if_theirs_has_changed_once_more() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    let shown = bench.differences();
    bench.fake.edit(|s| s.title = "Theirs again".to_owned());
    // This comparison has seen what he was not told of.
    let found = bench.compared();
    bench.queue.keep_ours(&shown[0]).unwrap();
    bench.noted(&found);
    assert!(!bench.is_waiting(id));
    assert_eq!(bench.run(), RunReport::default());
    assert_eq!(bench.fake.only().title, "Theirs again");
}

#[test]
fn a_word_that_leaves_theirs_there_stands_through_a_comparison() {
    // The steps there are left alone.
    let bench = Bench::new();
    let id = bench.synced();
    bench.fake.edit(|s| s.description = "his steps".to_owned());
    let shown = bench.differences();
    let found = bench.compared();
    bench.queue.take_theirs(&shown[0]).unwrap();
    bench.noted(&found);
    assert!(!bench.is_waiting(id));
    assert_eq!(bench.run(), RunReport::default());
    assert_eq!(bench.fake.only().description, "his steps");

    // What was deleted here: left there, or deleted there too.
    for (take_theirs, left) in [(true, 1), (false, 0)] {
        let bench = Bench::new();
        let id = bench.synced();
        bench.store.write(|w| w.delete(id)).unwrap();
        bench.fake.edit(|s| s.title = "Theirs".to_owned());
        let shown = bench.differences();
        let found = bench.compared();
        if take_theirs {
            bench.queue.take_theirs(&shown[0]).unwrap();
        } else {
            bench.queue.keep_ours(&shown[0]).unwrap();
        }
        bench.noted(&found);
        assert_eq!(bench.is_waiting(id), !take_theirs);
        bench.run();
        assert_eq!(bench.fake.sessions.lock().unwrap().len(), left);
    }
}

#[test]
fn what_is_changed_here_while_the_sides_are_compared_is_noted_as_it_is_then() {
    // Moved.
    let bench = Bench::new();
    let id = bench.synced();
    let found = bench.compared();
    let day = date(2026, 12, 29);
    bench.edit(id, |s| s.move_to(day));
    bench.noted(&found);
    assert!(bench.is_waiting(id));
    bench.run();
    assert_eq!(bench.fake.only().date, day);

    // Deleted.
    let bench = Bench::new();
    let id = bench.synced();
    let found = bench.compared();
    bench.store.write(|w| w.delete(id)).unwrap();
    bench.noted(&found);
    assert!(bench.is_waiting(id));
    bench.run();
    assert!(bench.fake.sessions.lock().unwrap().is_empty());

    // A deletion that waits is taken back.
    let bench = Bench::new();
    let id = bench.synced();
    let removal = bench.propose_away(id);
    bench.noted(&[]);
    let found = bench.compared();
    bench.store.write(|w| w.undo(removal)).unwrap();
    bench.noted(&found);
    assert!(!bench.is_waiting(id));
    bench.run();
    assert_eq!(bench.fake.sessions.lock().unwrap().len(), 1);

    // Moved where theirs is not: it is still to be asked about.
    let bench = Bench::new();
    let id = bench.synced();
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    let found = bench.compared();
    bench.edit(id, |s| s.move_to(date(2026, 12, 29)));
    bench.noted(&found);
    assert!(!bench.is_waiting(id));
    assert_eq!(bench.run(), RunReport::default());
}

#[test]
fn what_is_said_of_a_ride_while_the_sides_are_compared_waits_to_be_sent() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    bench.synced();
    let found = bench.compared();
    assert!(bench.rate(&ride, felt(2, None)));
    bench.noted(&found);
    assert!(matches!(bench.ride_status(&ride), SyncStatus::Done { .. }));
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.felt.lock().unwrap()["r1"].feel, Some(2));
}

#[test]
fn a_word_on_what_is_answered_changes_nothing() {
    let renamed: fn(&Bench) = |bench| bench.fake.edit(|s| s.title = "Theirs".to_owned());
    let rewritten: fn(&Bench) = |bench| bench.fake.edit(|s| s.description = "his".to_owned());
    let deleted: fn(&Bench) = |bench| bench.fake.sessions.lock().unwrap().clear();
    for (differ, first_takes, then_takes) in [
        (renamed, false, false),
        (rewritten, false, true),
        (rewritten, true, false),
        (deleted, false, false),
        (deleted, false, true),
    ] {
        let bench = Bench::new();
        let id = bench.synced();
        differ(&bench);
        let shown = bench.differences();
        let answer = |takes: bool| {
            if takes {
                bench.queue.take_theirs(&shown[0]).unwrap();
            } else {
                bench.queue.keep_ours(&shown[0]).unwrap();
            }
        };
        answer(first_takes);
        let noted = bench.store.read(|r| r.all::<SyncState>()).unwrap();
        answer(then_takes);
        let after = bench.store.read(|r| r.all::<SyncState>()).unwrap();
        assert_eq!(after, noted, "{shown:?}");
        assert_eq!(bench.session(id).title, "Long ride");
    }
}

// ---- Second reading: what the queue does with an answer that is old --------------------

/// Once the first answer has been sent, the queue takes the same answer again: whoever
/// keeps the differences has to refuse it. This holds down what it costs if that fails:
/// nothing there that the rider has not seen is replaced, nothing is there twice, and
/// nothing is deleted.
#[test]
fn an_old_word_to_keep_ours_harms_nothing_there() {
    let renamed: fn(&Bench) = |bench| bench.fake.edit(|s| s.title = "Theirs".to_owned());
    let rewritten: fn(&Bench) = |bench| bench.fake.edit(|s| s.description = "his".to_owned());
    let deleted: fn(&Bench) = |bench| bench.fake.sessions.lock().unwrap().clear();
    for differ in [renamed, rewritten, deleted] {
        for changes_again in [false, true] {
            let bench = Bench::new();
            let id = bench.synced();
            differ(&bench);
            let shown = bench.differences();
            assert!(bench.queue.keep_ours(&shown[0]).unwrap());
            assert_eq!(bench.run().done, 1);
            if changes_again {
                bench.fake.edit(|s| s.title = "Unseen".to_owned());
            }
            let there = bench.fake.only();
            // Not refused here.
            assert!(bench.queue.keep_ours(&shown[0]).unwrap());
            // As the app does: compared first, then sent; and once more without comparing.
            let found = bench.compared();
            bench.noted(&found);
            bench.run();
            bench.queue.keep_ours(&shown[0]).unwrap();
            bench.run();
            assert_eq!(bench.fake.only(), there, "{shown:?}, {changes_again}");
            assert_eq!(bench.session(id).title, "Long ride");
        }
    }
}

/// An answer to what was deleted here is known to be old by itself.
#[test]
fn an_old_word_on_what_was_deleted_here_is_refused() {
    for (first_keeps, left) in [(true, 0), (false, 1)] {
        let bench = Bench::new();
        let id = bench.synced();
        bench.store.write(|w| w.delete(id)).unwrap();
        bench.fake.edit(|s| s.title = "Theirs".to_owned());
        let shown = bench.differences();
        let answer = |keeps| {
            if keeps {
                bench.queue.keep_ours(&shown[0]).unwrap()
            } else {
                bench.queue.take_theirs(&shown[0]).unwrap()
            }
        };
        assert!(answer(first_keeps));
        bench.run();
        assert!(!answer(true) && !answer(false));
        assert_eq!(bench.differences(), []);
        bench.run();
        assert_eq!(bench.fake.sessions.lock().unwrap().len(), left);
    }
}

/// Lists what the fake has, and has something done before it says that one is gone.
struct Meanwhile<'a> {
    fake: &'a Fake,
    act: Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
}

impl SessionSource for Meanwhile<'_> {
    fn sessions(&self, first: Date, last: Date) -> Result<Vec<RemoteSession>, PlatformError> {
        self.fake.sessions(first, last)
    }

    fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError> {
        if let Some(act) = self.act.lock().unwrap().take() {
            act();
        }
        self.fake.session(id)
    }
}

/// Deleted here, changed there and shown; then gone there, too, and the rider says to
/// leave it there while that is being found out.
#[test]
fn a_word_on_what_is_gone_there_does_not_stop_the_comparison() {
    let bench = Bench::new();
    let id = bench.synced();
    let other = bench.plan("Other", DAY);
    bench.store.write(|w| w.delete(id)).unwrap();
    bench.fake.edit(|s| s.title = "Theirs".to_owned());
    let shown = bench.differences();
    bench.fake.sessions.lock().unwrap().clear();
    let act = || {
        bench.queue.take_theirs(&shown[0]).unwrap();
    };
    let source = Meanwhile {
        fake: &bench.fake,
        act: Mutex::new(Some(Box::new(act))),
    };
    let found = bench.queue.compare(&source, FIRST, LAST);
    bench.noted(&found.expect("compared all the same"));
    assert!(bench.is_waiting(other));
}

/// Deleted here and gone there as it was looked; the deletion here is undone while the
/// platform is still answering. It was deleted there, and that is asked: it is not
/// forgotten and sent as new.
#[test]
fn what_is_taken_back_here_while_it_is_found_gone_there_is_asked_about() {
    let bench = Bench::new();
    let id = bench.synced();
    let removal = bench.propose_away(id);
    let remote_id = Some(bench.fake.only().id);
    bench.fake.sessions.lock().unwrap().clear();
    let act = || {
        bench.store.write(|w| w.undo(removal)).unwrap();
    };
    let source = Meanwhile {
        fake: &bench.fake,
        act: Mutex::new(Some(Box::new(act))),
    };
    let found = bench.queue.compare(&source, FIRST, LAST).unwrap();
    let mut asked = Vec::new();
    bench
        .queue
        .send_calendar_telling(FIRST, LAST, &found, |still| asked = still)
        .unwrap();
    let gone = Difference::DeletedThere {
        session: id,
        remote_id,
    };
    assert_eq!(asked, [gone]);
    assert!(!bench.is_waiting(id));
}

// ---- Reading of issue 136's cure: what is gone or over ---------------------------------

const BEFORE: Date = date(2026, 12, 20);

impl Bench {
    /// Both halves of a comparison, with something done while the platform is answering;
    /// returns what was found and what is asked of it.
    fn compared_while<'a>(
        &'a self,
        act: impl FnOnce() + Send + 'a,
    ) -> (Vec<Difference>, Vec<Difference>) {
        let source = Meanwhile {
            fake: &self.fake,
            act: Mutex::new(Some(Box::new(act))),
        };
        let found = self.queue.compare(&source, FIRST, LAST).unwrap();
        let mut asked = Vec::new();
        self.queue
            .send_calendar_telling(FIRST, LAST, &found, |still| asked = still)
            .unwrap();
        (found, asked)
    }

    fn states(&self) -> Vec<Record<SyncState>> {
        self.store.read(|r| r.all::<SyncState>()).unwrap()
    }
}

/// Deleted here, and moved there to a day that is over.
#[test]
fn what_is_over_is_neither_asked_nor_deleted_there() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.store.write(|w| w.delete(id)).unwrap();
    bench.fake.edit(|s| s.date = BEFORE);
    let over = Difference::Over { session: id };
    // The comparison alone forgets nothing.
    let known = bench.states();
    assert_eq!(bench.compared(), std::slice::from_ref(&over));
    assert_eq!(bench.states(), known);
    // It is no question, so there is no answer to it.
    assert!(!bench.queue.keep_ours(&over).unwrap());
    assert!(!bench.queue.take_theirs(&over).unwrap());
    assert_eq!(bench.states(), known);
    assert_eq!(bench.differences(), []);
    assert_eq!(bench.states(), []);
    assert_eq!(bench.run(), RunReport::default());
    assert_eq!(bench.fake.only().date, BEFORE);
}

/// The same, taken back here before that is noted: it is not forgotten, and what is there
/// is asked about and not replaced.
#[test]
fn what_is_over_there_and_taken_back_here_is_asked_about() {
    let bench = Bench::new();
    let id = bench.synced();
    let removal = bench.propose_away(id);
    bench.fake.edit(|s| s.date = BEFORE);
    let (found, asked) = bench.compared_while(|| {
        bench.store.write(|w| w.undo(removal)).unwrap();
    });
    assert_eq!(found, [Difference::Over { session: id }]);
    assert_eq!(asked, []);
    assert_eq!(bench.states().len(), 1);
    bench.run();
    assert_eq!(bench.fake.only().date, BEFORE);
    let differences = bench.differences();
    assert!(
        matches!(&differences[..], [Difference::ChangedThere { theirs, .. }] if theirs.date == BEFORE)
    );
    bench.run();
    assert_eq!(bench.fake.only().date, BEFORE);
}

/// Taken back here and changed here as well, while it is found gone or over there.
#[test]
fn what_is_taken_back_and_changed_here_replaces_nothing_there() {
    for is_gone in [true, false] {
        let bench = Bench::new();
        let id = bench.synced();
        let removal = bench.propose_away(id);
        if is_gone {
            bench.fake.sessions.lock().unwrap().clear();
        } else {
            bench.fake.edit(|s| s.date = BEFORE);
        }
        let there = bench.fake.sessions.lock().unwrap().clone();
        bench.compared_while(|| {
            bench.store.write(|w| w.undo(removal)).unwrap();
            bench.edit(id, |s| s.title = "Ours by now".to_owned());
        });
        bench.run();
        assert_eq!(*bench.fake.sessions.lock().unwrap(), there);
        let differences = bench.differences();
        assert_eq!(differences.len(), 1, "{is_gone}: {differences:?}");
        bench.run();
        assert_eq!(*bench.fake.sessions.lock().unwrap(), there);
    }
}

/// A comparison that fails half-way forgets nothing of what it had found gone.
#[test]
fn a_comparison_that_fails_forgets_nothing() {
    struct Failing<'a>(&'a Fake, AtomicI64);
    impl SessionSource for Failing<'_> {
        fn sessions(&self, _: Date, _: Date) -> Result<Vec<RemoteSession>, PlatformError> {
            Ok(Vec::new())
        }

        fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError> {
            match self.1.fetch_add(1, Ordering::Relaxed) {
                0 => self.0.session(id).map(|_| None),
                _ => Err(PlatformError::Offline("cut".to_owned())),
            }
        }
    }
    let bench = Bench::new();
    let ids = ["One", "Two"].map(|title| bench.plan(title, DAY));
    for id in ids {
        bench.queue.send_session(id).unwrap();
    }
    assert_eq!(bench.run().done, 2);
    for id in ids {
        bench.store.write(|w| w.delete(id)).unwrap();
    }
    let known = bench.states();
    let source = Failing(&bench.fake, AtomicI64::new(0));
    assert!(bench.queue.reconcile(&source, FIRST, LAST).is_err());
    assert_eq!(bench.states(), known);
    assert_eq!(bench.fake.sessions.lock().unwrap().len(), 2);
}

/// He says to delete it there too, while the comparison finds it on a day that is over by
/// then: it was today's when it was shown, and midnight has passed.
#[test]
fn a_word_to_delete_what_is_over_by_then_is_not_lost() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.store.write(|w| w.delete(id)).unwrap();
    bench.fake.edit(|s| {
        s.title = "Theirs".to_owned();
        s.date = FIRST;
    });
    let shown = bench.differences();
    assert_eq!(shown.len(), 1);
    let source = Meanwhile {
        fake: &bench.fake,
        act: Mutex::new(Some(Box::new(|| {
            assert!(bench.queue.keep_ours(&shown[0]).unwrap());
        }))),
    };
    let next_day = FIRST.tomorrow().unwrap();
    let found = bench.queue.compare(&source, next_day, LAST).unwrap();
    bench
        .queue
        .send_calendar_but(next_day, LAST, &found)
        .unwrap();
    bench.run();
    assert!(
        bench.fake.sessions.lock().unwrap().is_empty(),
        "he was told that it is done, and it is still there"
    );
}

/// What is gone there is not asked about, and forgotten, also if he answers meanwhile what
/// was asked of it before.
#[test]
fn a_word_on_what_is_gone_there_leaves_nothing_to_ask() {
    for keeps in [None, Some(true), Some(false)] {
        let bench = Bench::new();
        let id = bench.synced();
        bench.store.write(|w| w.delete(id)).unwrap();
        bench.fake.edit(|s| s.title = "Theirs".to_owned());
        let shown = bench.differences();
        let remote_id = Some(bench.fake.only().id);
        bench.fake.sessions.lock().unwrap().clear();
        let (found, asked) = bench.compared_while(|| match keeps {
            Some(true) => assert!(bench.queue.keep_ours(&shown[0]).unwrap()),
            Some(false) => assert!(bench.queue.take_theirs(&shown[0]).unwrap()),
            None => {}
        });
        let gone = Difference::DeletedThere {
            session: id,
            remote_id,
        };
        assert_eq!(found, [gone]);
        assert_eq!(asked, [], "{keeps:?}");
        assert_eq!(bench.states(), [], "{keeps:?}");
        assert_eq!(bench.run(), RunReport::default());
    }
}

// ---- A session moved to a day that is over (issue 109) --------------------------------

/// The first day compared once [`DAY`] is over.
const LATER: Date = date(2026, 12, 28);
/// Days to come, and days that are over, as seen from [`LATER`].
const COMING: Date = date(2026, 12, 30);
const GONE: Date = date(2026, 12, 20);

impl Bench {
    /// A comparison from `first` on, and what it has noted sent; returns what is asked
    /// and what was written there.
    fn looked(&self, first: Date) -> (Vec<Difference>, Vec<String>) {
        self.fake.log();
        let asked = self
            .queue
            .reconcile(self.fake.as_ref(), first, LAST)
            .unwrap();
        self.run();
        (asked, self.fake.log())
    }

    /// Synced on `day`.
    fn synced_on(&self, day: Date) -> Id<PlannedSession> {
        let id = self.synced();
        if day != DAY {
            self.edit(id, |s| s.move_to(day));
            assert_eq!(self.looked(FIRST).1, ["session Long ride"]);
        }
        id
    }
}

fn nothing() -> (Vec<Difference>, Vec<String>) {
    (Vec::new(), Vec::new())
}

fn sent() -> (Vec<Difference>, Vec<String>) {
    (Vec::new(), vec!["session Long ride".to_owned()])
}

#[test]
fn a_session_moved_to_a_day_that_is_over_is_moved_there_too() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.fake.only().date, GONE);
    // Once.
    assert_eq!(bench.looked(LATER), nothing());
    assert!(matches!(bench.status(id), SyncStatus::Done { .. }));
}

#[test]
fn a_session_moved_from_a_day_that_is_over_to_one_to_come_is_moved_there() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.edit(id, |s| s.move_to(COMING));
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.fake.only().date, COMING);
}

#[test]
fn a_session_moved_to_today_is_moved_there() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(LATER));
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.fake.only().date, LATER);
}

/// What is there of the past stays as it is.
#[test]
fn a_session_moved_within_the_days_that_are_over_is_not_sent() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.edit(id, |s| s.move_to(GONE));
    assert_eq!(bench.looked(LATER), nothing());
    assert_eq!(bench.fake.only().date, DAY);
}

#[test]
fn a_session_of_a_day_that_is_over_deleted_here_stays_there() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.store.write(|w| w.delete(id)).unwrap();
    assert_eq!(bench.looked(LATER), nothing());
    assert_eq!(bench.fake.only().date, DAY);
}

/// Ridden or skipped, it stays there as it is, wherever it is put.
#[test]
fn a_session_that_was_ridden_or_skipped_stays_there() {
    for status in [SessionStatus::Done, SessionStatus::Skipped] {
        let bench = Bench::new();
        let id = bench.synced_on(COMING);
        bench.edit(id, |s| {
            s.status = status;
            s.move_to(GONE);
        });
        assert_eq!(bench.looked(LATER), nothing(), "{status:?}");
        assert_eq!(bench.fake.only().date, COMING);
    }
}

/// One that is changed there as well is the rider's to settle, and nothing is replaced
/// meanwhile.
#[test]
fn a_session_moved_into_the_past_and_changed_there_is_asked_about() {
    for keeps in [true, false] {
        let bench = Bench::new();
        let id = bench.synced_on(COMING);
        bench.edit(id, |s| s.move_to(GONE));
        bench.fake.edit(|s| s.title = "Theirs".to_owned());
        let (asked, written) = bench.looked(LATER);
        assert_eq!(written, [""; 0]);
        assert!(
            matches!(&asked[..], [Difference::ChangedBoth { theirs, .. }] if theirs.date == COMING),
            "{asked:?}"
        );
        assert_eq!(bench.fake.only().title, "Theirs");
        if keeps {
            assert!(bench.queue.keep_ours(&asked[0]).unwrap());
        } else {
            assert!(bench.queue.take_theirs(&asked[0]).unwrap());
        }
        // Theirs, once taken over, is sent back with what else changed here: as it is.
        let written = if keeps {
            "session Long ride"
        } else {
            "session Theirs"
        };
        assert_eq!(bench.looked(LATER).1, [written]);
        assert_eq!(bench.fake.only().date, if keeps { GONE } else { COMING });
        assert_eq!(bench.session(id).date, bench.fake.only().date);
    }
}

/// What is not there any more, or there in the past already, is not looked after: nothing
/// is made anew and nothing asked.
#[test]
fn a_session_moved_into_the_past_and_gone_or_past_there_is_left() {
    for is_gone in [true, false] {
        let bench = Bench::new();
        let id = bench.synced_on(COMING);
        bench.edit(id, |s| s.move_to(GONE));
        if is_gone {
            bench.fake.sessions.lock().unwrap().clear();
        } else {
            bench.fake.edit(|s| s.date = DAY);
        }
        assert_eq!(bench.looked(LATER), nothing(), "{is_gone}");
    }
}

/// The move cannot be sent at once, and the day it is there passes meanwhile.
#[test]
fn a_move_into_the_past_that_waits_is_sent_once() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    bench.fake.fail(&[offline()]);
    assert_eq!(bench.looked(LATER).1, ["session Long ride"]);
    assert_eq!(bench.fake.only().date, COMING);
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.fake.only().date, GONE);
    assert_eq!(bench.looked(LATER), nothing());
}

/// The rider speaks between the comparison and what it notes.
#[test]
fn a_session_taken_back_from_the_past_while_compared_is_not_sent_there() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    let found = bench
        .queue
        .compare(bench.fake.as_ref(), LATER, LAST)
        .unwrap();
    bench.edit(id, |s| s.move_to(COMING));
    bench.fake.log();
    let mut asked = vec![];
    bench
        .queue
        .send_calendar_telling(LATER, LAST, &found, |still| asked = still)
        .unwrap();
    bench.run();
    assert_eq!((asked, bench.fake.log()), nothing());
    assert_eq!(bench.fake.only().date, COMING);
}

// ---- Reading of issue 109's cure: what may and what may not go there -------------------

/// Does something once the platform has listed what it has.
struct Listed<'a> {
    fake: &'a Fake,
    act: Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
}

impl SessionSource for Listed<'_> {
    fn sessions(&self, first: Date, last: Date) -> Result<Vec<RemoteSession>, PlatformError> {
        let listed = self.fake.sessions(first, last);
        if let Some(act) = self.act.lock().unwrap().take() {
            act();
        }
        listed
    }

    fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError> {
        self.fake.session(id)
    }
}

impl Bench {
    /// As [`looked`](Bench::looked) from [`LATER`] on, with something done after the
    /// platform has listed what it has and before anything is noted.
    fn looked_while<'a>(
        &'a self,
        act: impl FnOnce() + Send + 'a,
    ) -> (Vec<Difference>, Vec<String>) {
        self.fake.log();
        let source = Listed {
            fake: &self.fake,
            act: Mutex::new(Some(Box::new(act))),
        };
        let asked = self.queue.reconcile(&source, LATER, LAST).unwrap();
        self.run();
        (asked, self.fake.log())
    }

    /// Everything that is there.
    fn entries(&self) -> BTreeMap<String, RemoteSession> {
        self.fake.sessions.lock().unwrap().clone()
    }

    fn choose_test(&self, protocol: &str) {
        let value = SettingValue::Text(protocol.to_owned());
        let set = |w: &mut coach_store::Writer<'_>| {
            w.set_setting(Source::User, FTP_TEST.spec.key, &value)
        };
        self.store.write(set).unwrap();
    }
}

/// Past on both sides and other than it was agreed; deleted here, and taken back while the
/// comparison has found it over there. Without that comparison it is left as it is.
#[test]
fn what_is_past_on_both_sides_and_taken_back_while_compared_is_left() {
    let bench = Bench::new();
    let id = bench.synced();
    bench.edit(id, |s| s.move_to(GONE));
    assert_eq!(bench.looked(LATER), nothing());
    let removal = bench.propose_away(id);
    let there = bench.entries();
    let (asked, written) = bench.looked_while(|| {
        bench.store.write(|w| w.undo(removal)).unwrap();
    });
    assert_eq!((asked, written), nothing());
    assert_eq!(bench.entries(), there);
}

/// An entry that begins the evening before the first day may be listed with that day.
#[test]
fn an_entry_of_the_day_before_that_is_listed_all_the_same_is_left() {
    struct Wide<'a>(&'a Fake);
    impl SessionSource for Wide<'_> {
        fn sessions(&self, first: Date, last: Date) -> Result<Vec<RemoteSession>, PlatformError> {
            self.0.sessions(first.yesterday().unwrap(), last)
        }

        fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError> {
            self.0.session(id)
        }
    }
    let bench = Bench::new();
    let id = bench.synced_on(LATER.yesterday().unwrap());
    bench.edit(id, |s| s.move_to(GONE));
    let there = bench.entries();
    let asked = bench.queue.reconcile(&Wide(&bench.fake), LATER, LAST);
    assert_eq!(asked.unwrap(), []);
    bench.run();
    assert_eq!(bench.entries(), there);
}

/// Past on both sides and as it was, and deleted here while the two are compared: what was
/// deleted here a moment earlier or later stays there.
#[test]
fn a_session_of_the_past_deleted_here_while_compared_stays_there() {
    let bench = Bench::new();
    let id = bench.synced();
    let other = bench.plan("Other", COMING);
    bench.queue.send_session(other).unwrap();
    bench.run();
    let there = bench.entries();
    let (asked, written) = bench.looked_while(|| {
        bench.store.write(|w| w.delete(id)).unwrap();
    });
    assert_eq!((asked, written), nothing());
    assert_eq!(bench.entries(), there);
}

/// A move got there and its answer was lost; he then takes the move back here. What is
/// there is what the app itself has sent.
#[test]
fn a_move_whose_answer_was_lost_is_not_put_to_him_as_a_change_of_his_there() {
    for day in [DAY, GONE] {
        let bench = Bench::new();
        let id = bench.synced_on(COMING);
        let first = if day == GONE { LATER } else { FIRST };
        bench.edit(id, |s| s.move_to(day));
        bench.fake.fail(&[Fault::After(no_answer())]);
        bench.looked(first);
        assert_eq!(bench.fake.only().date, day);
        bench.edit(id, |s| s.move_to(COMING));
        bench.wait(3600);
        assert_eq!(bench.looked(first).0, [], "{day}");
    }
}

/// How many are sent when the calendar is mirrored again is said to him before he says yes.
#[test]
fn a_move_into_the_past_is_counted_among_what_would_be_sent() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    let count = |reader: &coach_store::Reader<'_>| bench.queue.count_calendar(reader, LATER, LAST);
    let told = bench.store.read(count).unwrap();
    assert_eq!(told, bench.looked(LATER).1.len());
}

/// Sessions of the past that were never there, whatever is changed of them.
#[test]
fn nothing_of_the_past_is_sent_when_the_calendar_is_first_mirrored() {
    let bench = Bench::new();
    let moved = bench.plan("Moved", COMING);
    bench.edit(moved, |s| s.move_to(GONE));
    let test = PlannedSession {
        test: Some(PlannedTest::Ftp),
        ..PlannedSession::new(DAY, "FTP test")
    };
    bench.store.write(|w| w.insert(Source::User, test)).unwrap();
    bench.choose_test("twenty_minutes");
    bench.plan("Coming", COMING);
    let sent = vec!["session Coming".to_owned()];
    assert_eq!(bench.looked(LATER), (Vec::new(), sent));
    assert_eq!(bench.looked(LATER), nothing());
    assert_eq!(bench.entries().len(), 1);
    assert_eq!(bench.states().len(), 1);
}

/// Another protocol changes every test session, those of the past as well.
#[test]
fn a_session_of_the_past_changed_by_a_setting_is_not_sent() {
    let bench = Bench::new();
    let test = PlannedSession {
        test: Some(PlannedTest::Ftp),
        ..PlannedSession::new(DAY, "FTP test")
    };
    bench.store.write(|w| w.insert(Source::User, test)).unwrap();
    assert_eq!(bench.looked(FIRST).1, ["session FTP test"]);
    bench.choose_test("twenty_minutes");
    assert_eq!(bench.looked(LATER), nothing());
    // While its day is not over it is.
    assert_eq!(bench.looked(DAY).1, ["session FTP test"]);
}

/// One that never got there: refused, or taken back before it was tried.
#[test]
fn a_session_that_never_got_there_is_not_made_there_on_a_day_that_is_over() {
    let bench = Bench::new();
    let refused = bench.plan("Refused", COMING);
    assert_eq!(bench.looked(LATER).1, ["session Refused"]);
    let left = bench.plan("Left", COMING);
    bench.queue.send_session(left).unwrap();
    bench.queue.take_back_all().unwrap();
    for id in [refused, left] {
        bench.edit(id, |s| s.title = "Long ride".to_owned());
        bench.edit(id, |s| s.move_to(GONE));
    }
    assert_eq!(bench.looked(LATER), nothing());
    assert_eq!(bench.entries().len(), 0);
}

/// What is known of one account says nothing of another.
#[test]
fn a_move_into_the_past_goes_to_the_account_it_was_sent_to() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    let other = Arc::new(Fake {
        account: Some("other"),
        ..Fake::default()
    });
    *other.sessions.lock().unwrap() = bench.entries();
    let there = bench.entries();
    let queue = SyncQueue::new(bench.store.clone(), other.clone());
    assert_eq!(queue.reconcile(other.as_ref(), LATER, LAST).unwrap(), []);
    assert_eq!(queue.run().unwrap(), RunReport::default());
    assert_eq!(*other.sessions.lock().unwrap(), there);
    // Left before it was sent and taken up again.
    bench.fake.fail(&[offline()]);
    bench.looked(LATER);
    bench.queue.take_back_all().unwrap();
    assert_eq!(bench.run(), RunReport::default());
    assert_eq!(bench.looked(LATER), sent());
}

/// Changed there after it was listed: nothing is replaced, and then it is asked about.
#[test]
fn a_change_there_between_the_listing_and_the_sending_is_not_replaced() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    let (asked, written) = bench.looked_while(|| {
        bench.fake.edit(|s| s.description = "Theirs".to_owned());
    });
    assert_eq!((asked, written), nothing());
    assert_eq!(bench.fake.only().description, "Theirs");
    let (asked, written) = bench.looked(LATER);
    assert_eq!(written, [""; 0]);
    assert!(
        matches!(
            &asked[..],
            [Difference::ChangedBoth {
                is_text_changed: true,
                ..
            }]
        ),
        "{asked:?}"
    );
}

/// Gone there, or put on a day that is over, after it was listed: neither made anew nor
/// moved, and the queue comes to rest.
#[test]
fn what_goes_there_between_the_listing_and_the_sending_is_left() {
    for is_gone in [true, false] {
        let bench = Bench::new();
        let id = bench.synced_on(COMING);
        bench.edit(id, |s| s.move_to(GONE));
        let found = bench.looked_while(|| {
            if is_gone {
                bench.fake.sessions.lock().unwrap().clear();
            } else {
                bench.fake.edit(|s| s.date = DAY);
            }
        });
        assert_eq!(found, nothing(), "{is_gone}");
        let there = bench.entries();
        assert_eq!(bench.looked(LATER), nothing(), "{is_gone}");
        assert!(!bench.is_waiting(id));
        assert_eq!(bench.entries(), there);
        // Back on a day to come it is asked about, and not sent.
        bench.edit(id, |s| s.move_to(COMING.tomorrow().unwrap()));
        let (asked, written) = bench.looked(LATER);
        assert_eq!((asked.len(), written), (1, vec![]), "{is_gone}");
    }
}

/// Steps he has left there as they are, by his word.
#[test]
fn steps_left_there_are_asked_about_before_a_move_into_the_past_replaces_them() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.fake.edit(|s| s.description = "Theirs".to_owned());
    let (asked, _) = bench.looked(LATER);
    assert!(bench.queue.take_theirs(&asked[0]).unwrap());
    assert_eq!(bench.looked(LATER), nothing());
    bench.edit(id, |s| s.move_to(GONE));
    let (asked, written) = bench.looked(LATER);
    assert_eq!(written, [""; 0]);
    assert!(matches!(&asked[..], [Difference::ChangedBoth { .. }]));
    assert_eq!(bench.fake.only().description, "Theirs");
    assert!(bench.queue.keep_ours(&asked[0]).unwrap());
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.fake.only().date, GONE);
}

/// Deleted here while the move is found: it goes from where it is there, unless it was
/// changed there meanwhile.
#[test]
fn a_session_moved_into_the_past_and_deleted_while_compared() {
    for is_changed in [false, true] {
        let bench = Bench::new();
        let id = bench.synced_on(COMING);
        bench.edit(id, |s| s.move_to(GONE));
        let (asked, written) = bench.looked_while(|| {
            bench.store.write(|w| w.delete(id)).unwrap();
            if is_changed {
                bench.fake.edit(|s| s.title = "Theirs".to_owned());
            }
        });
        assert_eq!(asked, []);
        let deleted = if is_changed { vec![] } else { vec!["delete"] };
        assert_eq!(written, deleted);
        let (asked, written) = bench.looked(LATER);
        assert_eq!(written, [""; 0]);
        assert_eq!(asked.len(), usize::from(is_changed), "{asked:?}");
        assert_eq!(bench.entries().len(), usize::from(is_changed));
    }
}

/// Sent, and deleted here afterwards or while it is under way: it stays on its past day.
#[test]
fn a_session_deleted_once_it_was_moved_into_the_past_there_stays_there() {
    for is_under_way in [true, false] {
        let bench = Bench::new();
        let id = bench.synced_on(COMING);
        bench.edit(id, |s| s.move_to(GONE));
        let store = bench.store.clone();
        let delete = move || store.write(|w| w.delete(id)).unwrap();
        if is_under_way {
            *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(delete));
            assert_eq!(bench.looked(LATER), sent());
        } else {
            assert_eq!(bench.looked(LATER), sent());
            delete();
        }
        assert_eq!(bench.looked(LATER), nothing());
        assert_eq!(bench.fake.only().date, GONE);
        assert_eq!(bench.states(), []);
    }
}

/// There and back, before and after it was sent, and once more while it is under way.
#[test]
fn a_move_into_the_past_and_back_ends_where_it_is_here() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    bench.edit(id, |s| s.move_to(COMING));
    assert_eq!(bench.looked(LATER), nothing());

    bench.edit(id, |s| s.move_to(GONE));
    assert_eq!(bench.looked(LATER), sent());
    bench.edit(id, |s| s.move_to(COMING));
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.fake.only().date, COMING);

    for day in [COMING, DAY] {
        bench.edit(id, |s| s.move_to(GONE));
        let store = bench.store.clone();
        *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
            store.write(|w| w.edit(id, |s| s.move_to(day))).unwrap();
        }));
        assert_eq!(bench.looked(LATER), sent());
        assert_eq!(bench.fake.only().date, GONE);
        assert_eq!(bench.looked(LATER), sent());
        assert_eq!(bench.fake.only().date, day);
        assert_eq!(bench.looked(LATER), nothing());
        bench.edit(id, |s| s.move_to(COMING));
        bench.looked(LATER);
    }
}

/// The day changes between the move and its sending. The day it is there decides.
#[test]
fn a_move_made_before_midnight_and_sent_after_it() {
    // Tomorrow's, put on today; and today's, put on yesterday.
    for (there, here, is_sent) in [
        (LATER, LATER.yesterday().unwrap(), true),
        (LATER.yesterday().unwrap(), DAY, false),
    ] {
        let bench = Bench::new();
        let id = bench.synced_on(there);
        bench.edit(id, |s| s.move_to(here));
        let expected = if is_sent { sent() } else { nothing() };
        assert_eq!(bench.looked(LATER), expected);
        assert_eq!(bench.fake.only().date, if is_sent { here } else { there });
        assert_eq!(bench.looked(LATER), nothing());
    }
}

/// The app is closed after the move, or after it was noted, and started on a later day.
#[test]
fn a_move_into_the_past_is_sent_once_after_a_restart() {
    for is_noted in [false, true] {
        let mut bench = Bench::new();
        let id = bench.synced_on(COMING);
        bench.edit(id, |s| s.move_to(GONE));
        if is_noted {
            bench.fake.fail(&[Fault::Before(no_answer())]);
            bench.looked(LATER);
            assert!(bench.is_waiting(id));
        }
        bench.restart();
        bench.wait(24 * 3600);
        assert_eq!(bench.looked(LATER.tomorrow().unwrap()), sent());
        assert_eq!(bench.fake.only().date, GONE);
        assert_eq!(bench.looked(LATER.tomorrow().unwrap()), nothing());
    }
}

/// It got there, and the answer was lost.
#[test]
fn a_move_into_the_past_whose_answer_was_lost_comes_to_rest() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    bench.fake.fail(&[Fault::After(no_answer())]);
    assert_eq!(bench.looked(LATER), sent());
    bench.wait(3600);
    // The same once more, for the same entry.
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.looked(LATER), nothing());
    assert_eq!(bench.fake.only().date, GONE);
}

/// Refused, it is not tried again by itself, and deleted here it is asked about.
#[test]
fn a_move_into_the_past_that_is_refused_is_tried_once() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    let refused = Fault::Before(PlatformError::Refused("no".to_owned()));
    bench.edit(id, |s| s.move_to(GONE));
    bench.fake.fail(&[refused]);
    assert_eq!(bench.looked(LATER), sent());
    assert!(matches!(bench.status(id), SyncStatus::Refused { .. }));
    assert_eq!(bench.looked(LATER), nothing());
    // Put on another such day it is another change.
    bench.edit(id, |s| s.move_to(DAY));
    assert_eq!(bench.looked(LATER), sent());
    assert_eq!(bench.fake.only().date, DAY);
}

/// Neither found by the comparison before, nor by an answer to what is only noted.
#[test]
fn a_move_into_the_past_is_no_question() {
    let bench = Bench::new();
    let id = bench.synced_on(COMING);
    bench.edit(id, |s| s.move_to(GONE));
    let known = bench.states();
    let found = bench
        .queue
        .compare(bench.fake.as_ref(), LATER, LAST)
        .unwrap();
    let back = Difference::MovedBack { session: id };
    assert_eq!(found, std::slice::from_ref(&back));
    assert!(!bench.queue.keep_ours(&back).unwrap());
    assert!(!bench.queue.take_theirs(&back).unwrap());
    assert_eq!(bench.states(), known);
}

// ---- What fails on this computer ----------------------------------------------------

/// The store cannot be read while a ride is looked for there, again and again. That is no
/// fault of the platform: the ride is not given up, and goes once the store can be read.
#[test]
fn a_store_that_cannot_be_read_does_not_use_up_the_attempts_of_a_ride() {
    let bench = Bench::new();
    let ride = bench.ride();
    let link = EntityLink::Ride(ride.id);
    bench.fake.listed.lock().unwrap().replace(Vec::new());
    bench.queue.send_ride(ride.id).unwrap();
    let database = bench.root.path().join("coach.db");
    for _ in 0..20 {
        // While the platform is asked for its rides, the table of ours goes away.
        let path = database.clone();
        *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
            let database = rusqlite::Connection::open(path).unwrap();
            database
                .execute_batch("ALTER TABLE ride RENAME TO ride_away")
                .unwrap();
        }));
        bench.run();
        let other = rusqlite::Connection::open(&database).unwrap();
        // Nothing to put back once it is not asked any more.
        let _ = other.execute_batch("ALTER TABLE ride_away RENAME TO ride");
        bench.wait(7 * 3600);
    }
    assert!(bench.fake.rides.lock().unwrap().is_empty());
    let status = bench.queue.status(link).unwrap();
    let SyncStatus::Waiting { problem, .. } = &status else {
        panic!("{status:?}");
    };
    assert_eq!(problem.as_ref().unwrap().kind, ProblemKind::Local);
    bench.fake.meanwhile.lock().unwrap().take();
    assert_eq!(bench.run().done, 1);
}

/// The same for what the rider says of a ride: the store cannot be written before it is
/// sent.
#[test]
fn a_store_that_cannot_be_written_does_not_use_up_the_attempts_of_a_note() {
    let bench = Bench::new();
    let ride = bench.sent_ride();
    assert!(bench.rate(&ride, felt(4, None)));
    let database = rusqlite::Connection::open(bench.root.path().join("coach.db")).unwrap();
    database
        .execute_batch(
            r#"CREATE TRIGGER full BEFORE UPDATE ON sync_state
               WHEN NEW.data LIKE '%"sending"%'
               BEGIN SELECT RAISE(ABORT, 'database or disk is full'); END"#,
        )
        .unwrap();
    for _ in 0..20 {
        bench.run();
        bench.wait(7 * 3600);
    }
    assert!(bench.fake.told.lock().unwrap().is_empty());
    let status = bench.annotation_status(&ride);
    let AnnotationStatus::Waiting { problem } = &status else {
        panic!("{status:?}");
    };
    assert_eq!(problem.as_ref().unwrap().kind, ProblemKind::Local);
    database.execute_batch("DROP TRIGGER full").unwrap();
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.told.lock().unwrap().len(), 1);
}

// ---- The read of `consolidation-faults` ---------------------------------------------

/// The file of a ride is there and cannot be read for now, as with a disk that answers with
/// an error: this computer's own fault, like the store's. It is tried again, not given up.
#[test]
fn a_ride_whose_file_cannot_be_read_for_now_is_not_given_up() {
    let bench = Bench::new();
    let ride = bench.ride();
    let fit = bench.store.ride_dir(&ride.data).fit_path();
    let away = fit.with_extension("away");
    fs::rename(&fit, &away).unwrap();
    // Something is there, and reading it fails.
    fs::create_dir(&fit).unwrap();
    bench.queue.send_ride(ride.id).unwrap();
    bench.run();
    let status = bench.ride_status(&ride);
    fs::remove_dir(&fit).unwrap();
    fs::rename(&away, &fit).unwrap();
    bench.wait(7 * 3600);
    assert!(matches!(status, SyncStatus::Waiting { .. }), "{status:?}");
    assert_eq!(bench.run().done, 1);
}

/// Of an imported ride what was imported is sent. If that cannot be read for now, no other
/// file goes in its place.
#[test]
fn an_import_that_cannot_be_read_for_now_is_not_replaced_by_another_file() {
    let bench = Bench::new();
    let ride = bench.ride();
    let original = bench.store.ride_dir(&ride.data).path().join(ORIGINAL_FILE);
    fs::create_dir(&original).unwrap();
    bench.queue.send_ride(ride.id).unwrap();
    assert_eq!((bench.run().failed, bench.sent()), (1, 0));
    let pending = bench.ride_state(&ride).unwrap().pending.unwrap();
    assert_eq!(pending.attempts, 0);
}

/// Makes the store fail while the platform is asked for its rides, once.
fn break_the_store_meanwhile(bench: &Bench) {
    let path = bench.root.path().join("coach.db");
    *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
        let database = rusqlite::Connection::open(path).unwrap();
        let away = "ALTER TABLE ride RENAME TO ride_away";
        database.execute_batch(away).unwrap();
    }));
}

fn mend_the_store(bench: &Bench) {
    let database = rusqlite::Connection::open(bench.root.path().join("coach.db")).unwrap();
    let back = "ALTER TABLE ride_away RENAME TO ride";
    database.execute_batch(back).unwrap();
}

/// A ride that waits after a fault of the store and is then not wanted there: it never goes.
#[test]
fn a_ride_withdrawn_after_a_fault_of_the_store_never_goes() {
    let bench = Bench::new();
    let ride = bench.ride();
    bench.lists(&[]);
    bench.queue.send_ride(ride.id).unwrap();
    break_the_store_meanwhile(&bench);
    assert_eq!(bench.run().failed, 1);
    mend_the_store(&bench);
    bench.queue.withdraw(EntityLink::Ride(ride.id)).unwrap();
    for _ in 0..5 {
        bench.wait(7 * 3600);
        assert_eq!(bench.run(), RunReport::default());
    }
    assert_eq!(
        (bench.sent(), bench.fake.log()),
        (0, vec!["look".to_owned()])
    );
}

/// The answer to a ride was lost, and at the next attempt the store fails. That the ride was
/// tried is not forgotten: it is found there as what the app sent, and does not go twice.
#[test]
fn a_fault_of_the_store_does_not_forget_that_a_ride_may_have_arrived() {
    let bench = Bench::new();
    let ride = bench.ride();
    bench.lists(&[]);
    bench.queue.send_ride(ride.id).unwrap();
    let lost = [Fault::Nothing, Fault::After(no_answer())];
    bench.fake.fail(&lost);
    assert_eq!((bench.run().failed, bench.sent()), (1, 1));
    for _ in 0..3 {
        bench.wait(7 * 3600);
        break_the_store_meanwhile(&bench);
        assert_eq!(bench.run().failed, 1);
        mend_the_store(&bench);
    }
    let pending = bench.ride_state(&ride).unwrap().pending.unwrap();
    assert_eq!(pending.attempts, 1);
    let name = format!("coach-ride-{}", ride.id);
    bench.lists(&[listed("r1", "2026-12-24T09:00:00", Some(&name))]);
    bench.wait(120);
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.sent(), 1);
    let at = bench.now();
    assert_eq!(bench.ride_status(&ride), SyncStatus::Done { at });
}

/// Names a ride, as the rider does.
fn name(bench: &Bench, ride: &Record<Ride>, title: &str) {
    let mut annotations = bench.said(ride);
    annotations.title = Some(title.to_owned());
    let named = bench.store.write(|w| w.annotate_ride(ride.id, annotations));
    named.unwrap();
}

/// A session's ride goes by the rider's own name for it if it has one; a second attempt goes
/// by the name it has then; and once it is there a new name is nothing to send.
#[test]
fn a_sessions_ride_goes_by_the_name_it_has_when_it_leaves() {
    let bench = Bench::new();
    let session = bench.synced();
    let ride = bench.ride();
    let done = bench.store.write(|w| w.fulfil_session(session, ride.id));
    done.unwrap();
    bench.queue.send_ride(ride.id).unwrap();
    let fault = PlatformError::ServerFault(502);
    bench.fake.fail(&[Fault::Before(fault)]);
    assert_eq!(bench.run().failed, 1);
    name(&bench, &ride, "With Anna");
    bench.wait(120);
    assert_eq!(bench.run().done, 1);
    assert_eq!(bench.fake.log(), ["ride Long ride", "ride With Anna"]);
    name(&bench, &ride, "Another name");
    bench.queue.send_ride(ride.id).unwrap();
    bench.queue.send_annotations(ride.id).unwrap();
    for _ in 0..3 {
        bench.wait(7 * 3600);
        bench.run();
    }
    assert_eq!(bench.fake.log(), [""; 0]);
    assert_eq!(bench.differences(), []);
}

/// A ride deleted here while it waits, in every way it can wait: nothing of it is sent or
/// deleted there, and nothing waits any more.
#[test]
fn nothing_goes_for_a_ride_that_was_deleted_here() {
    for how in ["new", "answer lost", "store failed", "there", "note waits"] {
        let bench = Bench::new();
        let ride = bench.ride();
        bench.lists(&[]);
        bench.queue.send_ride(ride.id).unwrap();
        match how {
            "answer lost" => {
                bench
                    .fake
                    .fail(&[Fault::Nothing, Fault::After(no_answer())]);
                assert_eq!(bench.run().failed, 1);
            }
            "store failed" => {
                break_the_store_meanwhile(&bench);
                assert_eq!(bench.run().failed, 1);
                mend_the_store(&bench);
            }
            "there" => assert_eq!(bench.run().done, 1),
            "note waits" => {
                assert_eq!(bench.run().done, 1);
                assert!(bench.rate(&ride, felt(2, 6)));
            }
            _ => {}
        }
        bench.fake.log();
        bench.store.delete_ride(ride.id).unwrap();
        for _ in 0..3 {
            bench.wait(7 * 3600);
            bench.run();
        }
        assert_eq!(bench.fake.log(), [""; 0], "{how}");
        let waiting = bench.store.read(|r| r.sync_waiting(bench.queue.key()));
        assert_eq!(waiting.unwrap(), [], "{how}");
    }
}

/// A ride is deleted while it is on its way there. It has arrived all the same: that stays
/// known, so that it is nobody else's, and nothing of it is left on the disk.
#[test]
fn a_ride_deleted_while_it_is_sent_is_known_to_be_there() {
    let bench = Bench::new();
    let ride = bench.ride();
    let dir = bench.store.ride_dir(&ride.data).path().to_owned();
    bench.queue.send_ride(ride.id).unwrap();
    let (store, id) = (bench.store.clone(), ride.id);
    *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || store.delete_ride(id).unwrap()));
    let report = bench.run();
    assert_eq!((report.done, report.failed), (1, 0));
    assert_eq!(bench.name_there(&ride).as_deref(), Some("r1"));
    assert!(!dir.exists());
    bench.wait(7 * 3600);
    assert_eq!(bench.run(), RunReport::default());
}
