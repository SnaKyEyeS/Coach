//! What a database made before migration 15 has in every state a thing can be in on a
//! platform: after it each stands as it stood, and what goes is what would have gone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::sync::{Arc, Mutex};

use coach_core::model::{EntityLink, Id, PlannedSession, ProblemKind};
use coach_store::{DataDir, Store};
use coach_sync::platform::{
    PlatformError, Pushed, RemoteSession, RideUpload, SessionRef, SessionUpload, SyncTarget,
};
use coach_sync::queue::{SyncQueue, SyncStatus};
use jiff::Timestamp;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

const VERSION_14: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../coach-store/fixtures/v14.db"
);
/// A session of that database.
const SESSION: &str = "01a2a935-b900-728c-9f1f-dbd01509c7c7";

/// A platform that takes every session and says how many it was sent.
#[derive(Default)]
struct Fake(Mutex<Vec<String>>);

impl SyncTarget for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn push_ride(&self, _: &RideUpload<'_>) -> Result<Pushed, PlatformError> {
        panic!("no ride waits")
    }

    fn upsert_session(&self, upload: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError> {
        self.0.lock().unwrap().push("sent".to_owned());
        Ok(RemoteSession {
            id: "e1".to_owned(),
            external_id: None,
            date: upload.session.date,
            starts_at: Time::midnight(),
            title: upload.session.title.clone(),
            description: String::new(),
            category: None,
            has_steps: false,
            duration_s: None,
            is_kind_kept: false,
            is_replacement_refused: false,
        })
    }

    fn delete_session(&self, _: &SessionRef<'_>) -> Result<(), PlatformError> {
        self.0.lock().unwrap().push("deleted".to_owned());
        Ok(())
    }
}

/// What the queue of version 14 wrote of a session: `problem` in the words of its errors.
fn state(waits: Option<(&str, u32, Option<&str>)>, problem: Option<&str>) -> Value {
    let mut state = json!({"target": "fake", "entity": {"session": SESSION}});
    if let Some((operation, attempts, not_before)) = waits {
        state["pending"] = json!({"operation": operation, "since": "2026-12-30T10:00:00Z",
            "attempts": attempts});
        if let Some(time) = not_before {
            state["pending"]["not_before"] = time.into();
        }
    }
    if let Some(problem) = problem {
        state["last_error"] = problem.into();
    }
    state
}

#[test]
fn every_state_of_version_14_stands_as_it_stood() {
    use ProblemKind as K;
    let later = Some("2026-12-31T18:00:00Z");
    let push = |attempts, time| Some(("push", attempts, time));
    let cases = [
        (state(push(0, None), None), None, 1),
        (
            state(push(0, None), Some("no connection: no route")),
            Some(K::Offline),
            1,
        ),
        (
            state(push(0, None), Some("the credentials were refused")),
            Some(K::Unauthorised),
            1,
        ),
        (
            state(push(0, later), Some("too many requests")),
            Some(K::RateLimited),
            0,
        ),
        (
            state(
                push(0, later),
                Some("nothing is taken from this account for now"),
            ),
            Some(K::Suspended),
            0,
        ),
        (
            state(push(3, later), Some("no answer: it took too long")),
            Some(K::NoAnswer),
            0,
        ),
        (
            state(push(3, None), Some("the server has a fault (status 502)")),
            Some(K::Earlier),
            1,
        ),
        (
            state(push(3, None), Some("the answer was not understood: no id")),
            Some(K::Earlier),
            1,
        ),
        (
            state(
                push(1, later),
                Some("this session cannot be read on this computer, so it is held back"),
            ),
            Some(K::Earlier),
            0,
        ),
        // Given up: none of these goes again by itself.
        (
            state(
                None,
                Some("given up after 12 attempts: no answer: it took too long"),
            ),
            Some(K::Earlier),
            0,
        ),
        (
            state(None, Some("the platform has not finished it")),
            Some(K::Unfinished),
            0,
        ),
        // A reason of the service, with what could be taken for a value or a pattern.
        (
            state(None, Some("no \"such\" 100 % {day}\nnull")),
            Some(K::Earlier),
            0,
        ),
        (state(None, Some("")), Some(K::Earlier), 0),
        (state(Some(("remove", 1, None)), None), None, 0),
    ];
    for (before, kind, sent) in cases {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("coach.db");
        fs::copy(VERSION_14, &path).unwrap();
        let database = rusqlite::Connection::open(&path).unwrap();
        database.execute("DELETE FROM sync_state", []).unwrap();
        let insert =
            "INSERT INTO sync_state (id, key, source, revision, created_ms, updated_ms, data)
            VALUES ('01a2a935-b900-713c-a5e3-1d3f806834e7', ?1, 'app', 1, 0, 0, ?2)";
        let key = format!("planned_session {SESSION} on fake");
        database.execute(insert, [key, before.to_string()]).unwrap();
        drop(database);

        let now = || "2026-12-31T12:00:00Z".parse::<Timestamp>().unwrap();
        let store = Store::open_in(DataDir::at(root.path()), Arc::new(now), TimeZone::UTC).unwrap();
        let fake = Arc::new(Fake::default());
        let queue = SyncQueue::new(store.clone(), Arc::clone(&fake) as _);
        let session: Id<PlannedSession> = serde_json::from_value(json!(SESSION)).unwrap();
        let link = EntityLink::Session(session);

        let after = store.read(|r| r.sync_states_for("fake")).unwrap();
        assert_eq!(after.len(), 1, "{before}");
        let mut after = serde_json::to_value(&after[0].data).unwrap();
        let kept = after["last_error"]["kind"].take();
        assert_eq!(kept, json!(kind), "{before}");
        let mut rest = before.clone();
        for state in [&mut rest, &mut after] {
            state.as_object_mut().unwrap().remove("last_error");
        }
        assert_eq!(after, rest, "nothing else changed");
        let is_given_up = kind.is_some() && before.get("pending").is_none();
        let status = queue.status(link).unwrap();
        assert_eq!(
            matches!(status, SyncStatus::Refused { .. }),
            is_given_up,
            "{status:?}"
        );
        queue.run().unwrap();
        assert_eq!(fake.0.lock().unwrap().len(), sent, "{before}");
    }
}
