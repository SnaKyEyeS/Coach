//! What cannot be read here must never be taken for deleted here: it would be deleted
//! there, too.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use coach_core::model::{EntityLink, PlannedSession, Source, SyncState};
use coach_store::{DataDir, Store};
use coach_sync::platform::{
    PlatformError, Pushed, RemoteSession, RideUpload, SessionRef, SessionSource, SessionUpload,
    SyncTarget,
};
use coach_sync::queue::{SyncQueue, SyncStatus};
use jiff::civil::{Date, date};

const DAY: Date = date(2026, 12, 26);

/// A platform that has one session and takes nothing but what is called "Easy hour".
struct Fake;

fn theirs() -> RemoteSession {
    RemoteSession {
        id: "e1".to_owned(),
        external_id: None,
        date: DAY,
        starts_at: jiff::civil::Time::midnight(),
        title: "Long ride".to_owned(),
        description: String::new(),
        category: None,
        has_steps: false,
        duration_s: None,
        is_kind_kept: false,
        is_replacement_refused: false,
    }
}

impl SessionSource for Fake {
    fn sessions(&self, _: Date, _: Date) -> Result<Vec<RemoteSession>, PlatformError> {
        Ok(vec![theirs()])
    }

    fn session(&self, _: &str) -> Result<Option<RemoteSession>, PlatformError> {
        Ok(Some(theirs()))
    }
}

impl SyncTarget for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn push_ride(&self, _: &RideUpload<'_>) -> Result<Pushed, PlatformError> {
        panic!("nothing is sent here")
    }

    fn upsert_session(&self, upload: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError> {
        assert_eq!(upload.session.title, "Easy hour");
        Ok(RemoteSession {
            id: "e2".to_owned(),
            title: upload.session.title.clone(),
            ..theirs()
        })
    }

    fn delete_session(&self, _: &SessionRef<'_>) -> Result<(), PlatformError> {
        panic!("nothing is deleted here")
    }
}

#[test]
fn a_session_that_cannot_be_read_is_not_a_deleted_one() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    let queue = SyncQueue::new(store.clone(), Arc::new(Fake));
    let session = store
        .write(|writer| {
            let session = writer.insert(Source::User, PlannedSession::new(DAY, "Long ride"))?;
            writer.set_sync_state(SyncState {
                target: "fake".to_owned(),
                entity: EntityLink::Session(session.id),
                remote_id: Some("e1".to_owned()),
                content_hash: None,
                last_sync: Some(writer.now()),
                told: None,
                pending: None,
                upload: None,
                last_error: None,
            })?;
            Ok(session)
        })
        .unwrap();
    let database = rusqlite::Connection::open(root.path().join("coach.db")).unwrap();
    let damage = "UPDATE planned_session SET data = json_set(data, '$.status', 'lost')";
    assert_eq!(database.execute(damage, []).unwrap(), 1);
    let sessions = store.read(|reader| reader.all::<PlannedSession>()).unwrap();
    assert_eq!(sessions, []);

    let differences = queue.compare(&Fake, DAY, DAY).unwrap();
    assert_eq!(differences, []);
    let waiting = store.read(|reader| reader.sync_waiting("fake")).unwrap();
    assert_eq!(waiting, []);

    // One that really is deleted is put to the rider.
    let id = session.id.to_string();
    let delete = "DELETE FROM planned_session WHERE id = ?1";
    database.execute(delete, [id]).unwrap();
    assert_eq!(queue.compare(&Fake, DAY, DAY).unwrap().len(), 1);
}

#[test]
fn one_that_cannot_be_read_does_not_hold_up_the_others() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    let queue = SyncQueue::new(store.clone(), Arc::new(Fake));
    let plan = |title: &str| {
        let session = PlannedSession::new(DAY, title);
        store.write(|w| w.insert(Source::User, session)).unwrap().id
    };
    let (damaged, sound) = (plan("Long ride"), plan("Easy hour"));
    queue.send_session(damaged).unwrap();
    queue.send_session(sound).unwrap();
    let database = rusqlite::Connection::open(root.path().join("coach.db")).unwrap();
    let damage =
        "UPDATE planned_session SET data = json_set(data, '$.status', 'lost') WHERE id = ?1";
    assert_eq!(database.execute(damage, [damaged.to_string()]).unwrap(), 1);

    let report = queue.run().unwrap();
    assert_eq!((report.done, report.failed, report.halt), (1, 1, None));
    let status = |id| queue.status(EntityLink::Session(id)).unwrap();
    assert!(matches!(status(sound), SyncStatus::Done { .. }));
    // It is held, says why, and is not tried again at once.
    let SyncStatus::Waiting {
        problem,
        next_attempt,
        ..
    } = status(damaged)
    else {
        panic!("{:?}", status(damaged));
    };
    let problem = problem.unwrap();
    assert!(
        problem.contains("cannot be read on this computer"),
        "{problem}"
    );
    assert!(next_attempt.is_some() && report.next == next_attempt);
    assert_eq!(queue.run().unwrap().failed, 0);
}

/// Those before the days compared are looked at as well, for what was moved there.
#[test]
fn one_of_the_past_that_cannot_be_read_does_not_hold_up_the_comparison() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    let queue = SyncQueue::new(store.clone(), Arc::new(Fake));
    let plan = |day: Date, title: &str| {
        let session = PlannedSession::new(day, title);
        store.write(|w| w.insert(Source::User, session)).unwrap().id
    };
    let sound = plan(DAY, "Easy hour");
    let damaged = plan(DAY.yesterday().unwrap(), "Long ride");
    let state = SyncState {
        target: "fake".to_owned(),
        entity: EntityLink::Session(damaged),
        remote_id: Some("e1".to_owned()),
        content_hash: Some("a.b.c".to_owned()),
        last_sync: None,
        told: None,
        pending: None,
        upload: None,
        last_error: None,
    };
    store.write(|w| w.set_sync_state(state)).unwrap();
    let database = rusqlite::Connection::open(root.path().join("coach.db")).unwrap();
    let damage =
        "UPDATE planned_session SET data = json_set(data, '$.status', 'lost') WHERE id = ?1";
    assert_eq!(database.execute(damage, [damaged.to_string()]).unwrap(), 1);

    assert_eq!(queue.reconcile(&Fake, DAY, DAY).unwrap(), []);
    assert_eq!(queue.run().unwrap().done, 1);
    let status = queue.status(EntityLink::Session(sound)).unwrap();
    assert!(matches!(status, SyncStatus::Done { .. }));
}
