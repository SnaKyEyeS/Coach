//! The queue and the rules for both sides, against a platform that does as told.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_core::model::settings::{FTP_TEST, SettingValue};
use coach_core::model::{
    Change, Draft, EntityLink, Id, PlannedSession, PlannedTest, Proposal, Record, Ride,
    SessionStatus, Source, SyncOperation, SyncState,
};
use coach_core::units::Instant;
use coach_core::workout::{Step, Target, Workout};
use coach_record::journal::{Athlete, Body, Entry, FinishCause, Header};
use coach_record::recover::finalise;
use coach_store::{DataDir, Store};
use coach_sync::platform::{
    PlatformError, RemoteSession, RideUpload, SentRide, SessionRef, SessionSource, SessionUpload,
    SyncTarget,
};
use coach_sync::queue::{Difference, Halt, RunReport, SyncQueue, SyncStatus};
use coach_sync::strava::Strava;
use jiff::Timestamp;
use jiff::civil::{Date, date};
use tempfile::TempDir;

/// What goes wrong with a request.
#[derive(Clone)]
enum Fault {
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
    /// The names of the workouts of the sessions it was sent.
    workouts: Mutex<Vec<Option<String>>>,
    /// Requests, in order.
    log: Mutex<Vec<String>>,
    /// Done while the next request is under way.
    meanwhile: Mutex<Option<Hook>>,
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
            None => act(),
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

    fn text_of(&self, session: &PlannedSession) -> Result<String, PlatformError> {
        Ok(format!("<p>{}</p>", session.notes))
    }

    fn push_ride(&self, ride: &RideUpload<'_>) -> Result<SentRide, PlatformError> {
        self.serve(format!("ride {}", ride.name), || {
            let mut rides = self.rides.lock().unwrap();
            let was_known = rides.iter().any(|known| known.file == ride.file);
            if !was_known {
                rides.push(KeptRide {
                    external_id: ride.external_id.to_owned(),
                    file: ride.file.to_vec(),
                    session: ride.session.map(str::to_owned),
                });
            }
            Ok(SentRide {
                id: Some("r1".to_owned()),
                was_known,
            })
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
        let queue = SyncQueue::new(store.clone(), fake.clone());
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
        self.queue = SyncQueue::new(self.store.clone(), self.fake.clone());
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
        let athlete = Athlete {
            ftp_w: 200,
            weight_kg: None,
        };
        let header = Header::new("test", "2026-12-24T09:00:00Z".parse().unwrap(), athlete);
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
            if problem == "no connection: no network"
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
            reason: "bad title".to_owned()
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
        matches!(bench.status(id), SyncStatus::Refused { reason } if reason.starts_with("given up after 12 attempts"))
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
        bench.fake.fail(&vec![Fault::Before(error); count]);
        let report = bench.run();
        assert_eq!((report.failed, report.halt), (count, Some(halt)));
        assert_eq!(
            report.next,
            next.map(|s| bench.now() + Duration::from_secs(s))
        );
        bench.wait(90);
        assert_eq!(bench.run().done, 5);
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
    let queue = bench.queue.clone();
    *bench.fake.meanwhile.lock().unwrap() = Some(Box::new(move || {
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
            reason: "the ride has no FIT file".to_owned()
        }
    );
}

#[test]
fn strava_says_what_to_do_instead() {
    let bench = Bench::new();
    let ride = bench.ride();
    let strava = SyncQueue::new(bench.store.clone(), Arc::new(Strava));
    strava.send_ride(ride.id).unwrap();
    strava.run().unwrap();
    assert!(matches!(
        strava.status(EntityLink::Ride(ride.id)).unwrap(),
        SyncStatus::Refused { reason } if reason.contains("strava.com")
    ));
    // Each platform has states of its own.
    assert_eq!(
        bench.queue.status(EntityLink::Ride(ride.id)).unwrap(),
        SyncStatus::NotSent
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
    let deleted = [Difference::DeletedThere { session: id }];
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
